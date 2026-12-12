"""检查手牌落在已有家具、空位及房型的真实触屏和鼠标输入。先运行 web/build.py。"""
import argparse
import json
import shutil
from pathlib import Path

from playwright.sync_api import sync_playwright


OBSERVE = """
window.stackState = () => ({
  selected:selKey, preview:replacement?.slot ?? null, room:V.rooms.find(r=>r.usable),
  hand:V.hand.map(c=>keyOf(c)), landing:landings.findLast(m=>m.upgrade), hover:[hoverRoom,hoverSlot]
});
window.stackPoint = slot => {
  const room=V.rooms.findIndex(r=>r.usable),r=V.rooms[room],b=cv.getBoundingClientRect();
  const on=(x,y)=>document.elementFromPoint(x,y)===cv && mapTarget({clientX:x,clientY:y});
  if(slot!==null) {
    const o=isoObjects.find(o=>o.kind==="furn" && o.room===room && o.slot===slot);
    if(!o)return null;
    const x=b.left+(o.left+o.right)/2,y=b.top+(o.top+o.bottom)/2;
    const t=on(x,y);
    return t && t.r===room && furnAt(t)===slot ? [x,y] : null;
  }
  for(const dx of [1.5,.7,2.4,1,2])for(const dy of [1.6,.55,2.45,.9,2]) {
    const [x,y]=mapClient(r.x+dx,r.y+dy),t=on(x,y);
    if(t && t.r===room && !t.object && furnAt(t)<0)return [x,y];
  }
  return null;
};
"""


def check(browser, html, width, shots):
    phone = width == 390
    context = browser.new_context(viewport={"width":width,"height":844 if phone else 800},
                                  has_touch=phone,is_mobile=phone,reduced_motion="reduce")
    context.add_init_script('localStorage.setItem("dicheng-coach","8")')
    context.route("http://stack.test/", lambda route: route.fulfill(content_type="text/html",body=html))
    context.route("https://**/*", lambda route: route.abort())
    page = context.new_page()
    errors = []
    page.on("pageerror", lambda error: errors.append(str(error)))
    session = context.new_cdp_session(page)
    page.goto("http://stack.test/",wait_until="domcontentloaded")
    page.wait_for_function("window.stackState && window.__V?.()")
    page.evaluate('__act({op:"new",seed:3})')
    initial = page.evaluate('call({op:"save_json"}).r')
    entry = page.evaluate('__V().rooms.findIndex(r=>r.usable)')

    def load(furn, hand, room_type=None):
        state = json.loads(initial)
        state["rooms"][entry].update(furn=furn, rtype=room_type, stock=1)
        state["hand"] = [{"id":card,"lv":lv} for card,lv in hand]
        page.reload(wait_until="domcontentloaded")
        page.wait_for_function("window.stackState && window.__V?.()")
        assert page.evaluate('s=>__act({op:"load",state:s})', json.dumps(state))
        page.wait_for_timeout(330)

    def press(locator):
        locator.tap() if phone else locator.click()

    def aim(slot):
        page.wait_for_function("s=>!!stackPoint(s)",arg=slot,timeout=3000)
        return page.evaluate("s=>stackPoint(s)",slot)

    def screenshot(name):
        if shots:
            page.screenshot(path=str(shots/f"{width}-{name}.png"))

    def place(key, slot, drag=False, expected_tip=None, capture=None):
        card = page.locator(f'#hand [data-k="{key}"]')
        if not drag:
            press(card)
            page.wait_for_timeout(300)
            pos = aim(slot)
            if phone:
                page.touchscreen.tap(*pos)
            else:
                page.mouse.click(*pos)
            return
        rect = card.bounding_box()
        x,y = rect["x"]+rect["width"]/2,rect["y"]+rect["height"]/2

        def touch(kind, x=0, y=0):
            points = [] if kind=="touchEnd" else [{"x":x,"y":y}]
            session.send("Input.dispatchTouchEvent", {"type":kind,"touchPoints":points})

        if phone:
            touch("touchStart",x,y)
            touch("touchMove",x+2,y-14)
        else:
            page.mouse.move(x,y)
            page.mouse.down()
            page.mouse.move(x+2,y-14)
        page.wait_for_timeout(320)
        xx,yy = aim(slot)
        if phone:
            for i in range(1,9):
                touch("touchMove",x+(xx-x)*i/8,y+(yy-y)*i/8)
        else:
            page.mouse.move(xx,yy,steps=8)
        if expected_tip is not None:
            page.wait_for_function('tip=>document.querySelector(".ghost-tip")?.textContent===tip',
                                   arg=expected_tip,timeout=3500)
        if slot is not None:
            assert page.evaluate("stackState().hover") == [entry,slot]
        if capture:
            screenshot(capture+"-hover")
        if phone:
            touch("touchEnd")
        else:
            page.mouse.up()

    def result(furn, hand, selected=None, room_type=None):
        # CDP 返回时，最后一个触摸事件仍可能在浏览器输入队列中。
        expected = json.dumps([furn, hand, selected],ensure_ascii=False,separators=(",",":"))
        page.wait_for_function("""e=>{
          const s=stackState();
          return JSON.stringify([s.room.furn.map(f=>[f.id,f.lv]),s.hand,s.selected])===e;
        }""",arg=expected,timeout=3500)
        actual = page.evaluate("stackState()")
        assert [(f["id"],f["lv"]) for f in actual["room"]["furn"]] == [tuple(f) for f in furn], actual
        assert actual["hand"] == hand and actual["selected"] == selected, actual
        if room_type:
            t = actual["room"]["rtype"]
            assert [t["id"],t["lv"]] == room_type

    # 同等级在两种容量下都升原槽，另一张副本保持选中。用第二槽排除误升首槽。
    for full in (False,True):
        slot = 1 if full else 0
        existing = [[1,1],[0,1]] if full else [[0,1]]
        for dragging in (False,True):
            load(existing,[("chest",1),("chest",1)])
            name = "upgrade-full" if full and dragging else None
            place("chest:1",slot,dragging,"松手升级 1→2",name)
            result(([["spikes",1]] if full else [])+[["chest",2]],["chest:1"],"chest:1")
            mark = page.evaluate("stackState().landing")
            assert (mark["room"],mark["slot"],mark["upgrade"]) == (entry,slot,2)
            if name:
                screenshot(name+"-result")

    # 未满的地面可并排放置；满房地面弹出列表，再按对应槽位执行升级。
    load([[0,1]],[("chest",1)])
    place("chest:1",None)
    result([["chest",1],["chest",1]],[])
    load([[1,1],[0,1]],[("chest",1)])
    place("chest:1",None,True,"松手选家具")
    button = page.locator('#sheet [data-replace="1"]')
    assert button.text_content() == "升级 1→2"
    press(button)
    result([["spikes",1],["chest",2]],[])

    # 明确指向不同种、同种高／低级，需经试换确认，未满房也不占另一空位。
    for placed, incoming in [(2,("chest",1)),(1,("chest",2)),(1,("torch",1))]:
        load([[0,placed]],[incoming])
        key=f"{incoming[0]}:{incoming[1]}"
        place(key,0,True,"松手试换 宝箱")
        assert page.evaluate("stackState().preview")==0
        result([["chest",placed]],[key],key)
        press(page.locator("[data-confirm-slot]"))
        result([[incoming[0],incoming[1]]],[f"chest:{placed}"])

    for dragging in (False,True):
        load([[0,1]],[("hall",1)],room_type=[0,1])
        place("hall:1",None,dragging,"松手升级 1→2")
        result([["chest",1]],[],room_type=["hall",2])
        mark=page.evaluate("stackState().landing")
        assert mark["slot"] is None and mark["upgrade"]==2

    assert not errors,errors
    context.close()
    print(f"{width}px 11 项摆放检查通过",flush=True)


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--html",type=Path,default=Path(__file__).resolve().parents[1]/"dist/index.html")
    parser.add_argument("--shots",type=Path)
    parser.add_argument("--chromium",default=shutil.which("chromium"))
    args=parser.parse_args()
    if args.shots:
        args.shots.mkdir(parents=True,exist_ok=True)
    marker="window.__V = () => V;"
    html=args.html.read_text()
    assert html.count(marker)==1
    with sync_playwright() as pw:
        browser=pw.chromium.launch(executable_path=args.chromium)
        try:
            for width in (390,1280):
                check(browser,html.replace(marker,marker+OBSERVE),width,args.shots)
        finally:
            browser.close()


if __name__=="__main__":
    main()
