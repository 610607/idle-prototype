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


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--html", type=Path, default=Path(__file__).resolve().parents[1] / "dist/index.html")
    parser.add_argument("--chromium", default=shutil.which("chromium"))
    args = parser.parse_args()
    with sync_playwright() as playwright:
        browser = playwright.chromium.launch(executable_path=args.chromium)
        page = browser.new_page(viewport={"width": 390, "height": 844}, device_scale_factor=2)
        page.route("https://**/*", lambda route: route.abort())
        url = "http://127.0.0.1/dungeon-perf"
        page.route(url, lambda route: route.fulfill(path=args.html, content_type="text/html"))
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
        page.locator('[data-z="in"]').click()
        page.wait_for_timeout(600)
        rect = page.locator("#cv").bounding_box()
        x, y = rect["x"] + rect["width"] * 0.35, rect["y"] + rect["height"] * 0.5

        def pan():
            for offset in (60, -60, 60, -60):
                page.mouse.move(x, y)
                page.mouse.down()
                page.mouse.move(x + offset, y + 25, steps=10)
                page.mouse.up()

        samples.append(sample(page, "拖动地图", pan))
        page.locator('[data-z="fit"]').click()
        page.locator('#spd [data-s="16"]').click()
        page.locator("#dawn").click()
        samples.append(sample(page, "16倍直到第一夜", lambda: page.wait_for_function(
            '__V().day.phase === "night" || __V().offer.length > 0', timeout=90000)))
        print(json.dumps(samples, ensure_ascii=False, indent=2))
        browser.close()


if __name__ == "__main__":
    main()
