"""地城发布版流畅度。装有 Playwright 和 Chromium 的机器上运行 python3 web/perf.py。"""
import argparse
import json
import math
import shutil
from pathlib import Path
from statistics import median
from time import monotonic

from playwright.sync_api import sync_playwright


def sample(page, name, action):
    page.evaluate("""() => {
        const frames = window.sampleFrames = [];
        let previous;
        function frame(t) {
            if (window.sampleFrames !== frames) return;
            if (previous !== undefined) frames.push(t - previous);
            previous = t;
            requestAnimationFrame(frame);
        }
        requestAnimationFrame(frame);
    }""")
    started = monotonic()
    action()
    elapsed = round(monotonic() - started, 2)
    frames = sorted(page.evaluate("() => { const f = sampleFrames; window.sampleFrames = null; return f; }"))
    return {"场景": name, "秒": elapsed, "帧数": len(frames), "中位ms": round(median(frames), 1),
            "P95ms": round(frames[math.ceil(len(frames) * 0.95) - 1], 1),
            "长帧数": sum(v > 50.1 for v in frames)}


# This hook only instruments the in-memory copy served by the benchmark.
PAN_HOOK = """
window.panProbe = {
    start() { this.trace = {draw: [], frames: [], cam: [], latency: []}; this.last = null; this.input = null; },
    end() { const t = this.trace; this.trace = null; return t; },
    ready() { const [x] = camBounds(); return Z === Zt && x[1] - x[0] > 200; },
    startPoint() {
        const b = cv.getBoundingClientRect();
        for (const yy of [.5, .4, .6, .3, .7]) for (const xx of [.5, .45, .55]) {
            const x = b.left + b.width * xx, y = b.top + b.height * yy;
            const t = mapTarget({clientX:x,clientY:y});
            if (!t || furnAt(t) >= 0 || t.r === V.lord || t.r >= 0 && V.rooms[t.r].rtype || t.way && edgeOf(...t.way)) continue;
            if ([-68,0,68].every(dx => document.elementFromPoint(x+dx,y) === cv)) return [x,y];
        }
        throw Error("No unobstructed map drag target");
    },
    held() { return !!pan || !!lp || document.body.classList.contains("panning"); },
    bounds() { return camBounds()[0]; },
    selection() { return [selRoom,selKey,digArm]; },
    roomPoint() {
        const r = V.rooms.find(r => r.usable);
        return window.__mapPoint(r.x + 1.5, r.y + 1.5);
    }
};
cv.addEventListener("pointermove", e => {
    if (e.buttons && panProbe.trace) panProbe.input = e.timeStamp;
});
const measuredDraw = draw;
draw = function(now) {
    const p = panProbe, t = p.trace, before = performance.now();
    measuredDraw(now);
    if (!t || !pan || !pan.moved) return;
    const end = performance.now();
    t.draw.push(end-before);
    t.cam.push(CX);
    if (p.last !== null) t.frames.push(now-p.last);
    p.last = now;
    if (p.input !== null) { t.latency.push(end-p.input); p.input = null; }
};
"""


def distribution(values):
    values = sorted(values)
    return {"n": len(values), "median": round(median(values), 1),
            "p95": round(values[math.ceil(len(values) * .95) - 1], 1),
            "over50": sum(t > 50 for t in values)}


def pan_trials(page, cdp, device, repeat):
    touch = device == "touch"

    def press(x, y):
        if touch:
            cdp.send("Input.dispatchTouchEvent", {"type": "touchStart", "touchPoints": [{"x": x, "y": y}]})
        else:
            page.mouse.move(x, y)
            page.mouse.down()

    def move(x, y):
        if touch:
            cdp.send("Input.dispatchTouchEvent", {"type": "touchMove", "touchPoints": [{"x": x, "y": y}]})
        else:
            page.mouse.move(x, y)

    def release():
        if touch:
            cdp.send("Input.dispatchTouchEvent", {"type": "touchEnd", "touchPoints": []})
        else:
            page.mouse.up()

    results = []
    for _ in range(repeat):
        fit_button = page.locator('[data-z="fit"]')
        if fit_button.is_visible():
            fit_button.click()
        for _ in range(3):
            page.locator('[data-z="in"]').click()
        page.wait_for_function("panProbe.ready()")
        x, y = page.evaluate("panProbe.startPoint()")
        layer = page.evaluate("__mapLayer()")
        lo, hi = page.evaluate("panProbe.bounds()")
        selection = page.evaluate("panProbe.selection()")
        game = page.evaluate("call({op:'save_json'}).r")
        page.evaluate("panProbe.start()")
        press(x, y)
        for i in range(1, 97):
            move(x + round(66 * math.sin(i * math.pi / 24)), y)
        release()
        trace = page.evaluate("panProbe.end()")
        assert page.evaluate("__mapLayer()") == layer, "Horizontal drag switched floor"
        assert game == page.evaluate("call({op:'save_json'}).r")
        assert selection == page.evaluate("panProbe.selection()")
        # Ignore elastic overscroll: both ends must be inside the engine view's pan range.
        cams = [cx for cx in trace["cam"] if lo <= cx <= hi]
        span = max(cams) - min(cams) if cams else 0
        if span < 90 or len(trace["frames"]) < 20 or page.evaluate("panProbe.held()"):
            raise AssertionError(f"Camera did not complete drag: span={span}, frames={len(trace['frames'])}")
        results.append(trace)
    return {"cameraSpan": [round(max(r["cam"]) - min(r["cam"])) for r in results],
            **{k: distribution([n for r in results for n in r[k]]) for k in ("frames", "draw", "latency")},
            "perRunFrames": [distribution(r["frames"]) for r in results]}


def check_input(page, cdp, device, opening):
    x, y = page.evaluate("panProbe.startPoint()")
    if device == "mouse":
        page.mouse.move(x, y)
        page.mouse.down()
        page.mouse.move(x + 32, y, steps=4)
        assert page.evaluate("panProbe.held()")
        page.evaluate("window.dispatchEvent(new Event('blur'))")
        camera = page.evaluate("__cam().CX")
        page.mouse.move(x + 60, y)
        assert abs(camera - page.evaluate("__cam().CX")) < 1
        page.mouse.up()
    else:
        def touch(kind, points):
            cdp.send("Input.dispatchTouchEvent", {"type": kind, "touchPoints": points})
        touch("touchStart", [{"x": x, "y": y}])
        touch("touchMove", [{"x": x + 32, "y": y}])
        assert page.evaluate("panProbe.held()")
        touch("touchCancel", [])
    assert not page.evaluate("panProbe.held()")
    if opening:
        page.locator('[data-z="fit"]').click()
        card = page.locator('#hand .card[data-cid="chest"]').first
        if device == "touch":
            card.tap()
        else:
            card.click()
        pos = page.evaluate("panProbe.roomPoint()")
        count = "__V().rooms.reduce((sum,r)=>sum+r.furn.length,0)"
        before = page.evaluate(count)
        if device == "touch":
            page.touchscreen.tap(*pos)
        else:
            page.mouse.click(*pos)
        assert page.evaluate(count) == before + 1


def instrumented_html(path):
    html = path.read_text()
    marker = "showSpd(); fit(); refresh(); barStatic(null); restart();"
    if html.count(marker) != 1:
        raise ValueError("Cannot instrument this build's render loop")
    return html.replace(marker, PAN_HOOK + marker)


def run_pan(browser, args):
    html = instrumented_html(args.html)
    for name, state in [("opening", None), ("midgame", args.state.read_text())]:
        for device in ("mouse", "touch"):
            page = browser.new_page(viewport={"width": 390, "height": 844}, device_scale_factor=2, has_touch=True)
            try:
                page.route("https://**/*", lambda route: route.abort())
                url = "http://127.0.0.1/dungeon-perf"
                page.route(url, lambda route: route.fulfill(body=html, content_type="text/html"))
                page.goto(url)
                page.wait_for_function("window.panProbe && window.__V()")
                assert page.evaluate("s => s ? __act({op:'load',state:s}) : __act({op:'new',seed:7})", state)
                if page.evaluate("__V().offer.length"):
                    assert page.evaluate("__act({op:'pick',k:0})")
                rooms = page.evaluate("__V().rooms.filter(r => r.usable).length")
                assert name != "midgame" or rooms >= 5
                cdp = page.context.new_cdp_session(page)
                cdp.send("Emulation.setCPUThrottlingRate", {"rate": 4})
                result = pan_trials(page, cdp, device, args.repeat)
                if args.check_input:
                    check_input(page, cdp, device, name == "opening")
                    result["releaseAndTap"] = "ok"
                print(json.dumps({"scene": name, "rooms": rooms, "input": device, **result}, ensure_ascii=False), flush=True)
            finally:
                page.close()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--html", type=Path, default=Path(__file__).resolve().parents[1] / "dist/index.html")
    parser.add_argument("--chromium", default=shutil.which("chromium"))
    parser.add_argument("--state", type=Path, help="用夜间多房间存档测真实鼠标与触摸拖图，例如 TUNE=/tmp/night DUMP=8 cargo run --release --example sim -- 30 7 qs 生成的 /tmp/night.state.json")
    parser.add_argument("--repeat", type=int, default=3, choices=range(1, 21))
    parser.add_argument("--check-input", action="store_true", help="附带验证窗口失焦、触摸取消和开局点击放置")
    args = parser.parse_args()
    if args.check_input and not args.state:
        parser.error("--check-input 需要 --state 的真实拖图场景")
    with sync_playwright() as playwright:
        browser = playwright.chromium.launch(executable_path=args.chromium)
        if args.state:
            try:
                run_pan(browser, args)
            finally:
                browser.close()
            return
        page = browser.new_page(viewport={"width": 390, "height": 844}, device_scale_factor=2)
        page.route("https://**/*", lambda route: route.abort())
        url = "http://127.0.0.1/dungeon-perf"
        html = instrumented_html(args.html)
        page.route(url, lambda route: route.fulfill(body=html, content_type="text/html"))
        page.goto(url)
        page.wait_for_function("window.__V && window.__V()")
        page.evaluate("window.__act({op:'new', seed:7})")
        cdp = page.context.new_cdp_session(page)
        cdp.send("Emulation.setCPUThrottlingRate", {"rate": 4})
        page.wait_for_timeout(500)

        def zoom():
            for _ in range(3):
                for direction in ("in", "out"):
                    page.locator(f'[data-z="{direction}"]').click()
                    page.wait_for_timeout(350)

        samples = [sample(page, "夜里静置", lambda: page.wait_for_timeout(1800)),
                   sample(page, "连续缩放", zoom)]
        started = monotonic()
        drag = pan_trials(page, cdp, "mouse", 1)
        frames = drag["frames"]
        samples.append({"场景": "拖动地图", "秒": round(monotonic() - started, 2), "帧数": frames["n"],
                        "中位ms": frames["median"], "P95ms": frames["p95"], "长帧数": frames["over50"],
                        "镜头位移px": drag["cameraSpan"][0]})
        if page.locator('[data-z="fit"]').is_visible():
            page.locator('[data-z="fit"]').click()
        page.locator('#spd [data-s="16"]').click()
        page.locator("#dawn").click()
        samples.append(sample(page, "16倍直到第一夜", lambda: page.wait_for_function(
            '__V().day.phase === "night" || __V().offer.length > 0', timeout=90000)))
        print(json.dumps(samples, ensure_ascii=False, indent=2))
        browser.close()


if __name__ == "__main__":
    main()
