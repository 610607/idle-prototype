"""用真实鼠标和触屏检查换牌、取消、满房确认和松手后的点击。先运行 web/build.py。"""
from pathlib import Path
import shutil

from playwright.sync_api import sync_playwright


def center(locator):
    box = locator.bounding_box()
    return (box["x"] + box["width"] / 2, box["y"] + box["height"] / 2)


def run(browser, html, mobile):
    page = browser.new_page(viewport={"width": 390 if mobile else 1280, "height": 844 if mobile else 800},
                            has_touch=mobile, is_mobile=mobile, reduced_motion="reduce")
    page.add_init_script("localStorage.setItem('dicheng-coach', 99)")
    page.route("http://game.test/", lambda route: route.fulfill(body=html, content_type="text/html"))
    page.route("https://**/*", lambda route: route.fulfill(body="", content_type="text/css"))
    page.goto("http://game.test/", wait_until="domcontentloaded")
    page.wait_for_function("window.__V?.()")
    cdp = page.context.new_cdp_session(page)

    def card(key):
        return page.locator(f'#hand [data-k="{key}"]')

    def choose(key):
        (card(key).tap if mobile else card(key).click)()

    def finger(event, point=None):
        cdp.send("Input.dispatchTouchEvent", {"type":event, "touchPoints":
                 [{"x":point[0], "y":point[1]}] if point else []})

    def move(point):
        if mobile:
            finger("touchMove", point)
        else:
            page.mouse.move(*point, steps=4)

    def start(point, dest):
        if mobile:
            finger("touchStart", point)
        else:
            page.mouse.move(*point)
            page.mouse.down()
        move(dest)
        page.wait_for_selector("#ghost")

    def release():
        if mobile:
            finger("touchEnd")
        else:
            page.mouse.up()

    def room(index, slot=None):
        return page.evaluate("""([i,s])=>{
          const r=__V().rooms[i], [x,y] = s===null ? [1.5,1.35] : __FP()[s];
          const p=__mapPoint(r.x+x,r.y+y); if(s!==null)p[1]-=__cs()*.42;
          return p;
        }""", [index, slot])

    def snapshot():
        return page.evaluate("call({op:'save_json'}).r")

    def model():
        return page.evaluate("__V().rooms.filter(r=>r.usable).map(r=>r.furn.map(f=>f.id))")

    try:
        # Two open rooms, using only the stock starting hand and the normal dig command.
        page.evaluate("__act({op:'new', seed:3})")
        entrance = page.evaluate("__V().rooms.findIndex(r=>r.usable)")
        other = entrance - 1
        assert page.evaluate("r=>__act({op:'dig', room:r})", other)
        aim = room(entrance)
        before = snapshot()
        for cancel in (["Escape", "touchCancel"] if mobile else ["Escape", "blur", "right"]):
            choose("chest:1")
            start(center(card("spikes:1")), aim)
            assert page.locator("#hand .sel").get_attribute("data-k") == "spikes:1"
            assert not page.locator("#sheet").is_visible()
            if cancel == "Escape":
                page.keyboard.press("Escape")
            elif cancel == "touchCancel":
                finger("touchCancel")
            elif cancel == "right":
                page.mouse.down(button="right")
                page.mouse.up(button="right")
            else:
                page.evaluate("window.dispatchEvent(new Event('blur'))")
            assert not page.locator("#ghost").count()
            if cancel != "touchCancel":
                page.wait_for_timeout(240)
                move(room(other))
                release()
            assert not page.locator("#hand .sel").count() and snapshot() == before, cancel

        # A successful drag to the other room must survive the previous cancellation and place once.
        start(center(card("chest:1")), room(other))
        release()
        assert model() == [["chest"], []]
        # Releasing on the same canvas after Escape must not re-open a room, even after a long hold.
        before = snapshot()
        start(room(other, 0), room(entrance))
        page.keyboard.press("Escape")
        page.wait_for_timeout(240)
        move(room(other, 0))
        release()
        assert snapshot() == before and not page.locator("#sheet").inner_text().strip()
        if not mobile:
            # On a mouse, dragging furniture takes over the hand selection. A touch swipe pans instead.
            choose("spikes:1")
            start(room(other, 0), room(entrance))
            assert not page.locator("#hand .sel").count()
            release()
            assert model() == [[], ["chest"]] and card("spikes:1").count() == 1
            start(room(entrance, 0), room(other))
            release()
            assert model() == [["chest"], []]

        # Fill the other slot with spikes; choose torch against the occupied chest.
        assert page.evaluate("r=>__act({op:'play',hand:__V().hand.findIndex(c=>c.id==='spikes'),room:r})", other)
        choose("torch:1")
        pos = room(other, 0)
        (page.touchscreen.tap if mobile else page.mouse.click)(*pos)
        assert page.locator("#sheet [data-confirm-slot]").is_visible()
        before = snapshot()
        start(center(card("torch:1")), room(entrance))
        assert not page.locator("#sheet").is_visible() and not page.locator("[data-confirm-slot]").count()
        release()
        assert model() == [["chest", "spikes"], ["torch"]] and before != snapshot()

        if not mobile:
            before = snapshot()
            start(room(entrance, 0), room(other, 0))
            release()
            assert page.locator("#sheet [data-confirm-slot]").is_visible()
            page.mouse.click(*room(entrance, 0), button="right")
            assert not page.locator("[data-confirm-slot]").count() and snapshot() == before
            page.mouse.click(*room(entrance, 0), button="right")
            assert model() == [["chest", "spikes"], []]
        print("touch" if mobile else "mouse", "drag cancellation, fresh selection and single placement passed", flush=True)
    finally:
        page.close()


if __name__ == "__main__":
    html = (Path(__file__).resolve().parents[1] / "dist/index.html").read_text()
    with sync_playwright() as pw:
        browser = pw.chromium.launch(executable_path=shutil.which("chromium"))
        for mobile in (False, True):
            run(browser, html, mobile)
        browser.close()
