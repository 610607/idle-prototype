"""用 Chromium 验证失守线索、城主搬家后的路线和开天绘制。先编译 dist/index.html。"""
import argparse
import shutil
from pathlib import Path

from playwright.sync_api import sync_playwright


def check(browser, html):
    # 只读测试探针：比较画面当前引用的路径和引擎预演，不依赖动画到哪一帧。
    marker = "window.__V = () => V;"
    assert html.count(marker) == 1
    html = html.replace(marker, marker + "window.readRoute = () => fcHover?.path;")
    page = browser.new_page(viewport={"width": 1280, "height": 800}, has_touch=True, reduced_motion="no-preference")
    errors = []
    page.on("pageerror", lambda error: errors.append(str(error)))
    page.on("console", lambda msg: errors.append(msg.text) if msg.type == "error" else None)
    url = "http://localhost/dungeon-forecast-check"
    page.route("https://fonts.googleapis.com/**", lambda route: route.fulfill(content_type="text/css", body=""))
    page.route(url, lambda route: route.fulfill(body=html, content_type="text/html; charset=utf-8"))
    page.goto(url)
    page.wait_for_function("window.__V && __V()")
    clue = page.locator("#fc details.raid-clue")
    assert page.evaluate("__V().forecast.raid.friendly") and clue.count() == 0
    page.evaluate("""() => {
        function act(o) { if (!__act(o)) throw Error(o.op); }
        act({op:'new',seed:7});
        act({op:'dig',room:__V().rooms.findIndex(r=>r.can_dig)});
        act({op:'dawn'});
        act({op:'step',n:2000});
        if (__V().day.phase !== 'night' || __V().forecast.raid.friendly)
            throw Error('expected the night before a hostile raid');
        if (__V().offer?.length !== 3) throw Error('expected the first-night boss offer');
        const face = document.querySelector('#offer .fc');
        face.dispatchEvent(new PointerEvent('pointerdown', {bubbles:true}));
    }""")
    assert str(page.evaluate("__V().day.last.earned")) in page.locator("#offer_p").inner_text()
    # 卡背上按下，自动翻完才松手，仍只翻牌。新的点击才领取。
    page.wait_for_selector("#offer .pick:last-child.shown")
    first = page.locator("#offer .fc").first
    first.dispatch_event("click", {"detail": 1})
    assert page.evaluate("__V().offer.length") == 3
    first.tap()
    assert page.evaluate("__V().offer.length") == 0
    page.emulate_media(reduced_motion="reduce")
    assert page.evaluate("__act({op:'lord',room:__V().rooms.findIndex(r=>r.no===2)})")
    raid = page.evaluate("__V().forecast.raid")
    assert raid["held"] is False and raid["by"] is not None
    summary = clue.locator("summary")
    assert summary.inner_text() == "观察线索" and not clue.evaluate("node => node.open")
    summary.click()
    assert clue.locator("p").is_visible() and clue.locator("p").inner_text().strip()
    party = page.locator("#fc details").filter(has=page.locator("summary.raid"))
    party.locator("summary").click()
    party.locator(".fi").first.hover()
    # 鼠标仍在成员上时更新一次预演。重建列表的当帧就应改用新路径。
    moved = page.evaluate("""() => {
        const before=readRoute(), room=__V().rooms.findIndex(r=>r.no===1);
        if (!__act({op:'lord',room})) throw Error('move lord');
        const expected=__V().forecast.list.find(e=>e.raid).path;
        return {before,shown:readRoute(),expected,room,target:__V().forecast.raid.target};
    }""")
    assert page.evaluate("__V().forecast.raid.held") is False
    assert clue.evaluate("node => node.open") and clue.locator("p").is_visible()
    assert moved["room"] == moved["target"]
    assert moved["before"] != moved["expected"] and moved["shown"] == moved["expected"], moved

    page.mouse.move(0, 0)
    member = party.locator(".fi").first
    member.tap()
    assert page.evaluate("readRoute()") == moved["expected"]
    member.tap()
    assert page.evaluate("readRoute()") is None

    # 悬停整队至少画两帧；开天后 Canvas 会改尺寸，必须能在新画布上继续绘制。
    party.locator("summary").hover()
    page.evaluate("new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve)))")
    page.locator("#dawn").click()
    page.wait_for_function("""() => {
        if (__V().day.phase !== 'day') return false;
        const thumb=document.createElement('canvas');
        thumb.width=48; thumb.height=32;
        const g=thumb.getContext('2d');
        g.drawImage(document.querySelector('#cv'),0,0,48,32);
        return new Set(new Uint32Array(g.getImageData(0,0,48,32).data.buffer)).size>8;
    }""")
    assert not clue.is_visible()

    # 同一份布局刷新后仍能跟踪第一位来客（ID 为零），快进到真实结算才报实收。
    assert page.evaluate("__act({op:'new',seed:1})")
    if page.evaluate("__mapLayer()") != "dungeon":
        page.locator('#layer-btn').tap()
        page.locator('#layer-menu [data-layer="dungeon"]').tap()
    page.locator('#hand .card[data-cid="spikes"]').first.tap()
    pos = page.evaluate("""() => {
        const r = __V().rooms.find(r => r.usable);
        return __mapPoint(r.x + 1.5, r.y + 1.5);
    }""")
    page.touchscreen.tap(*pos)
    expected = page.evaluate("""() => {
        const line = document.querySelector('[data-placement-kind="income"]');
        const trip = __V().forecast.list.find(e => e.id === Number(line.dataset.visitorId));
        return { label: line.textContent, total: trip.total, id: trip.id };
    }""")
    assert expected["id"] == 0 and "收成" in expected["label"] and "→" not in expected["label"]
    page.reload()
    line = page.locator('[data-placement-kind="income"]')
    assert line.inner_text() == expected["label"]
    page.locator("#dawn").click()
    result = page.locator("#layout-result")
    for _ in range(20):
        if "实收" in result.inner_text():
            break
        assert page.evaluate('__V().day.phase !== "night"')
        page.locator("#advance").click()
    assert f'实收 {expected["total"]} 魔力' in result.inner_text()
    assert not errors, errors
    page.close()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--html", type=Path, default=Path(__file__).resolve().parents[1] / "dist/index.html")
    parser.add_argument("--chromium", default=shutil.which("chromium"))
    args = parser.parse_args()
    with sync_playwright() as playwright:
        browser = playwright.chromium.launch(executable_path=args.chromium)
        try:
            check(browser, args.html.read_text(encoding="utf-8"))
            print("失守线索、讨伐路线、开天绘制及摆卡存读档与实收反馈均通过")
        finally:
            browser.close()
