"""实点等距地图、切层与钉板绘制。先 python web/build.py，再运行本文件。"""
import argparse
import base64
import json
import math
from pathlib import Path
import shutil

from playwright.sync_api import sync_playwright


# These observers sample real paint calls and copy the completed canvas frame.
# They never move the camera, synthesize an actor, or change the simulation clock.
OBSERVE = r"""
// Observe the actual canvas without asking the renderer to draw a second, different frame.
window.observeLayerStack = () => {
    let pending = null, trace = null, before = null, behind = null, foreground = false;
    const pixels = () => new Uint32Array(ctx.getImageData(0,0,cv.width,cv.height).data.buffer);
    const echo = drawPassiveLayer;
    drawPassiveLayer = function(layer,distance,...args) {
        if (!trace) return echo.call(this,layer,distance,...args);
        trace.order.push("passive:"+layer);
        before = pixels();
        const result = echo.call(this,layer,distance,...args);
        behind = pixels();
        trace.pose = layerStackPose(layer,distance,cs);
        return result;
    };
    const image = ctx.drawImage;
    ctx.drawImage = function(...args) {
        if (trace && before && !behind) trace.alphas.add(this.globalAlpha);
        return image.apply(this,args);
    };
    const rooms = drawIsoDungeon, surface = drawIsoSurface;
    const active = layer => {
        if (trace && behind && !foreground) {
            trace.order.push("active:"+layer);
            foreground=true;
        }
    };
    drawIsoDungeon = function(...args) { active("dungeon"); return rooms.apply(this,args); };
    drawIsoSurface = function(...args) { active("surface"); return surface.apply(this,args); };
    const render = draw;
    draw = function(...args) {
        if (!pending) return render.apply(this,args);
        const resolve=pending; pending=null;
        trace={order:[],alphas:new Set()}; behind=before=null; foreground=false;
        const result=render.apply(this,args), final=pixels();
        let changed=0, preserved=0, frontPixels=0, best=null, bestDistance=Infinity;
        const b=cv.getBoundingClientRect(), surfaceActive=__mapLayer()==="surface";
        const ent=isoEntrance(), anchor=__mapPoint(...ent);
        const located=surfaceActive ? V.rooms.filter(r=>r.usable).map(r=>[r.x+1.5,r.y+1.5])
                                    : [[ent[0]-1,ent[1]-1],[ent[0]-3,ent[1]-3],[ent[0]-5,ent[1]-5]];
        if (behind && before) {
            const {x,y,scale}=trace.pose;
            const points=located.map(world=>{
                const [u,v]=isoPoint(...world,cs);
                return [anchor[0]+x+u*scale,anchor[1]+y+v*scale];
            });
            for (let j=0;j<final.length;j++) {
                if (final[j]!==behind[j]) frontPixels++;
                if (before[j]===behind[j]) continue;
                changed++;
                if (final[j]!==behind[j]) continue;
                preserved++;
                const xx=b.left+(j%cv.width+.5)/dpr, yy=b.top+(Math.floor(j/cv.width)+.5)/dpr;
                const ds=Math.min(...points.map(p=>(p[0]-xx)**2+(p[1]-yy)**2));
                if (ds>=bestDistance || document.elementFromPoint(xx,yy)!==cv) continue;
                bestDistance=ds; best=[xx,yy];
            }
        }
        const sample={order:trace.order,alphas:[...trace.alphas],pose:trace.pose,
                      changed,preserved,frontPixels,point:best,pointDistance:Math.sqrt(bestDistance)};
        trace=before=behind=null; resolve(sample);
        return result;
    };
    window.sampleLayerStack=()=>new Promise(resolve=>{ pending=resolve; });
    window.mapSelection=()=>({room:selRoom,fac:selFac,card:selKey});
};
window.probeChestIcon = ri => {
        const r=V.rooms[ri], slot=r.furn.findIndex(f=>f.id==="chest"), pos=slotPos(slot,r.slots);
        const [x,y]=__mapPoint(r.x+pos[0],r.y+pos[1]);
        // Hit the upper half of the actual image, outside the ground anchor's radius.
        const yy=y-.85*cs, tile=mapWorld(x,yy);
        const oldRadius=Math.hypot(tile[0]-r.x-pos[0],tile[1]-r.y-pos[1]);
        window.addEventListener("pointerdown",() => {window.seenObjectSource=drag && {...drag.src};},{once:true});
        return {x,y:yy,oldRadius,slot,top:document.elementFromPoint(x,yy)?.id};
    };
window.observedRosterRow = id => fcRows.findIndex(e => e.id===id && !e.sq);
window.observedRosterPath = () => fcHover?.path;
window.observedLinks = () => ({arcs:linkArcs.length, calls:calls.map(c=>c.s)});
window.observeMap = () => {
    const obs = window.mapObservation = {events:[], actors:[], headings:{}, hit:null, frame:null};
    const handle = handleFx;
    handleFx = function(...args) {
        for (const f of V.fx) if (f.row && Number.isInteger(f.slot) && V.rooms[f.room]?.furn[f.slot]?.id === "spikes")
            obs.events.push({id:f.recipient,room:f.room,slot:f.slot,row:f.row,pos:f.position,day:V.day.no});
        return handle.apply(this,args);
    };
    const crop = lookRect;
    lookRect = function(a,fr,...rest) {
        if (Array.isArray(a.heading) && V.advs.includes(a)) {
            const key=a.heading.join(",");
            obs.headings[key] ??= [];
            if (!obs.headings[key].includes(fr)) obs.headings[key].push(fr);
        }
        return crop.call(this,a,fr,...rest);
    };
    const feet = new Map();
    const actor = drawIsoActor;
    drawIsoActor = function(a,foot,T,now,...rest) {
        feet.set(a.id,[...foot]);
        if (!obs.actors.some(o=>o.id===a.id && o.day===V.day.no))
            obs.actors.push({id:a.id, day:V.day.no, foot:[...foot]});
        return actor.call(this,a,foot,T,now,...rest);
    };
    const strike = drawIsoSpikeStrike;
    drawIsoSpikeStrike = function(m,source,foot,T,now,...rest) {
        const r = strike.call(this,m,source,foot,T,now,...rest);
        const event = obs.events.find(f=>f.id===m.id && f.room===m.room && f.slot===m.slot && f.row===m.rule);
        const age=now-m.at;
        if (!obs.hit && m.started && event?.row==="touch_blade" && event.pos && feet.has(m.id) && age>=75 && age<=160) {
            const xy = event.pos.map(n=>n+.5);
            const impact = isoPoint(...xy,T/2);
            const room=V.rooms[event.room], slot=slotPos(event.slot,room.slots);
            const sourceTile=isoPoint(room.x+slot[0],room.y+slot[1],T/2);
            obs.hit = {event, mark:[m.tx,m.ty], source:[...source], slotPixel:sourceTile, foot:[...foot], actorFoot:feet.get(m.id), engineFoot:impact,
                       ageMs:Math.round(age), tileWidth:T, layer:__mapLayer(), day:V.day.no};
        }
        return r;
    };
    const paint = draw;
    draw = function(...args) {
        feet.clear();
        const r = paint.apply(this,args);
        if (obs.hit && !obs.frame) obs.frame=cv.toDataURL("image/png");
        return r;
    };
};
"""

# Exercise a normal new game. No save fields, visitor traits, or roster entries are patched.
FIXTURE = """() => {
    const command = (op,args={}) => {
        const res=call({op,...args});
        if (!res.ok) throw Error(op+": "+res.err);
        return res.r;
    };
    let v=command("new",{seed:3});
    const entrance=v.rooms.findIndex(r=>r.usable);
    v=command("dig",{room:entrance-1});
    v=command("play",{hand:v.hand.findIndex(c=>c.id==="chest"),room:entrance});
    command("dawn");
    v=command("step",{n:2000});
    if (v.day.no!==1 || v.day.phase!=="night" || v.offer.length!==3) throw Error("missing first night");
    command("pick",{k:0});
    v=command("dig",{room:entrance+1});
    if (!__act({op:"load",state:command("save_json")})) throw Error("load fixture");
    return {entrance,left:entrance-1,right:entrance+1,day:v.forecast.day,visitors:v.forecast.list.map(a=>a.id),
            paths:Object.fromEntries(v.forecast.list.map(a=>[a.id,a.outward]))};
}"""


def pointer(mobile, locator):
    if mobile:
        locator.tap()
    else:
        locator.click()


def tap_world(page, mobile, world):
    location = page.evaluate("""xy=>{
        const [x,y]=__mapPoint(...xy);
        return {x,y,top:document.elementFromPoint(x,y)?.id,layer:__mapLayer()};
    }""", world)
    assert location["top"] == "cv", (world, location)
    action = page.touchscreen.tap if mobile else page.mouse.click
    action(location["x"], location["y"])
    return location


def tap_chest_icon(page, mobile, room):
    point = page.evaluate("probeChestIcon", room)
    assert point["slot"] >= 0 and point["top"] == "cv" and point["oldRadius"] > .55, point
    (page.touchscreen.tap if mobile else page.mouse.click)(point["x"], point["y"])
    assert page.evaluate("window.seenObjectSource") == {"kind":"map", "room":room, "slot":point["slot"]}, point
    return point


def gesture(page, mobile, point, toward):
    x, y = point
    if mobile:
        # A finger sliding up reveals the lower floor. CDP emits genuine touch
        # and pointer events, including the click suppression on touchEnd.
        travel = -86 if toward == "dungeon" else 86
        cdp = page.context.new_cdp_session(page)
        try:
            cdp.send("Input.dispatchTouchEvent", {"type": "touchStart", "touchPoints": [{"x": x, "y": y}]})
            for step in range(1, 6):
                cdp.send("Input.dispatchTouchEvent", {"type": "touchMove", "touchPoints": [
                    {"x": x + 1, "y": y + travel * step / 5}
                ]})
            cdp.send("Input.dispatchTouchEvent", {"type": "touchEnd", "touchPoints": []})
        finally:
            cdp.detach()
    else:
        page.mouse.move(x, y)
        page.mouse.wheel(0, 128 if toward == "dungeon" else -128)
    page.wait_for_function("layer=>__mapLayer()===layer", arg=toward, timeout=3500)
    page.wait_for_function("!window.__layerAnim?.()", timeout=3000)


mapLayers = ["surface", "dungeon"]


def check_stack(page, mobile, state):
    page.evaluate("observeLayerStack()")
    # 竖屏夜里抽屉拉到半屏会盖住地图下半；收成一排手牌再取样。
    page.evaluate("window.__drawer?.('peek')")
    original = page.evaluate("call({op:'save_json'}).r")
    card = page.locator("#hand .card[data-cid=spikes]").first
    pointer(mobile, card)
    origin = page.evaluate("r=>{const v=__V().rooms[r];return __mapPoint(v.x+1.5,v.y+1.5)}", state["left"])
    assert page.evaluate("xy=>document.elementFromPoint(...xy)?.id", origin) == "cv"
    assert page.evaluate("mapSelection().card") is not None
    gesture(page, mobile, origin, "surface")
    assert page.evaluate("call({op:'save_json'}).r") == original, "swiping from a room accidentally played the selected card"

    samples = {}
    for front, back in [("surface", "dungeon"), ("dungeon", "surface")]:
        if front == "dungeon":
            if page.evaluate("mapSelection().card") is None:
                pointer(mobile, card)
        sample = page.evaluate("sampleLayerStack()")
        assert sample["order"] == ["passive:" + back, "active:" + front], sample
        pose = sample["pose"]
        # 楼层竖着排：地表在上。看地下时地表露在上方，看地表时地下露在下方。
        above = mapLayers.index(back) < mapLayers.index(front)
        assert 0 < pose["opacity"] < 1 and pose["scale"] > 0 and (pose["y"] < 0 if above else pose["y"] > 0), sample
        assert any(0 < x < 1 for x in sample["alphas"]), sample
        # Count pixels altered by the back floor that survive the completed front floor,
        # then click an actual on-screen back-floor pixel near a real room or tavern.
        assert sample["preserved"] >= 100 and sample["frontPixels"] >= 100, sample
        assert sample["point"] is not None and sample["pointDistance"] < 24, sample
        selected = page.evaluate("mapSelection()")
        hit = page.touchscreen.tap if mobile else page.mouse.click
        hit(*sample["point"])
        assert page.evaluate("__mapLayer()") == front
        now = page.evaluate("mapSelection()")
        if front == "surface":
            assert now["room"] == selected["room"], (sample, selected, now)
        else:
            assert now["fac"] == selected["fac"], (sample, selected, now)
        assert page.evaluate("call({op:'save_json'}).r") == original, (sample, selected, now)
        samples[front] = sample
        if front == "surface":
            origin = page.evaluate("""() => {
                const b=document.querySelector("#cv").getBoundingClientRect();
                return [b.left+b.width*.63,b.top+b.height*.64];
            }""")
            assert page.evaluate("xy=>document.elementFromPoint(...xy)?.id", origin) == "cv"
            gesture(page, mobile, origin, "dungeon")
    return samples


def run(browser, html, width, shots):
    mobile = width == 390
    context = browser.new_context(viewport={"width": width, "height": 844 if mobile else 800},
                                  has_touch=mobile, device_scale_factor=2 if mobile else 1,
                                  reduced_motion="no-preference")
    page = context.new_page()
    errors = []
    page.on("pageerror", lambda e: errors.append(str(e)))
    page.on("console", lambda m: errors.append(m.text) if m.type == "error" else None)
    name = "phone" if mobile else "desktop"

    def shot(scene):
        if shots:
            page.screenshot(path=shots / f"{name}-iso-{scene}.png")

    try:
        url = "http://127.0.0.1/dungeon-map-check"
        page.route("https://**/*", lambda r: r.fulfill(content_type="text/css", body=""))
        page.route(url, lambda r: r.fulfill(content_type="text/html; charset=utf-8", body=html))
        page.goto(url)
        page.wait_for_function("window.__mapPoint && window.__mapLayer && window.__V?.()")
        state = page.evaluate(FIXTURE)
        page.evaluate("observeMap()")
        layers = check_stack(page, mobile, state)
        pointer(mobile, page.locator('#layer-btn'))
        pointer(mobile, page.locator('#layer-menu [data-layer="surface"]'))
        page.wait_for_function("!window.__layerAnim?.()", timeout=3000)
        assert page.evaluate("__mapLayer()") == "surface"
        entrance = page.evaluate("[__V().entry*4+1.5,3.5]")
        tavern_hit = tap_world(page, mobile, [entrance[0]-3, entrance[1]-3])
        page.wait_for_function("document.querySelector('#sheet').innerText.includes('酒馆')")
        shot("tavern")
        before = tap_world(page, mobile, entrance)
        assert page.evaluate("__mapLayer()") == "dungeon"
        # Wait beyond the camera transition and compare the same shared ground tile in CSS pixels.
        page.wait_for_function("!window.__layerAnim?.()", timeout=3000)
        after = page.evaluate("xy=>__mapPoint(...xy)", entrance)
        # 各层按自身中心横向对齐（设计者 12-10），楼梯只会横移，竖直方向不跳。
        shift = abs(before["y"] - after[1])
        assert shift <= 1, (name, "stair shift after transition", before, after, shift)
        chest = tap_chest_icon(page, mobile, state["entrance"])

        pointer(mobile, page.locator("#hand .card[data-cid=spikes]").first)
        room_point = page.evaluate("r=>{const v=__V().rooms[r];return [v.x+1.5,v.y+1.5]}", state["left"])
        target = tap_world(page, mobile, room_point)
        page.wait_for_function("r=>__V().rooms[r].furn.some(f=>f.id==='spikes')", arg=state["left"])
        result = page.locator('#layout-result [data-placement-kind="fork"]')
        result.wait_for()
        ident = int(result.get_attribute("data-visitor-id"))
        path = page.evaluate("id=>__V().forecast.list.find(a=>a.id===id).outward", ident)
        old = state["paths"][str(ident)]
        assert old[:2] == [state['entrance'], state['right']] and path[:2] == [state['entrance'], state['left']], (old, path)
        if not mobile:
            # Inspect the named visitor, so the desktop screenshot includes the route actually highlighted.
            row_index = page.evaluate("id=>observedRosterRow(id)", ident)
            assert row_index >= 0
            row = page.locator(f'#fc .fi[data-f="{row_index}"]')
            squad = row.locator("xpath=ancestor::details[1]")
            if not squad.evaluate("el=>el.open"):
                squad.locator("summary").first.click()
            row.click()
            page.mouse.move(4, 4)
            assert row.get_attribute("aria-pressed") == "true"
            page.wait_for_function("id=>JSON.stringify(observedRosterPath())===JSON.stringify(__V().forecast.list.find(a=>a.id===id).path)", arg=ident)
        shot("fork")

        pointer(mobile, page.locator("#dawn"))
        page.wait_for_function("d=>__V().day.no===d && __V().day.phase==='day'", arg=state["day"])
        page.wait_for_function("mapObservation.actors.length>0", timeout=35000)
        pointer(mobile, page.locator('#spd [data-s="1"]'))
        page.wait_for_function("!!mapObservation.frame", timeout=45000)
        observed = page.evaluate("({hit:mapObservation.hit,actors:mapObservation.actors,headings:mapObservation.headings})")
        expected = {"1,0": 1, "-1,0": 2, "0,1": 0, "0,-1": 3}
        assert len(observed["headings"]) >= 2 and all(
            fs == [expected[direction]] for direction, fs in observed["headings"].items()
        ), observed["headings"]
        hit = observed["hit"]
        assert hit["day"] == state["day"] and hit["event"]["id"] in state["visitors"]
        assert hit["event"]["room"] == state["left"] and hit["event"]["row"] == "touch_blade", hit
        assert hit["event"]["id"] in [a["id"] for a in observed["actors"] if a["day"] == state["day"]], observed
        assert hit["layer"] == "dungeon" and hit["source"] != hit["foot"]
        assert hit["mark"] == [coord + .5 for coord in hit["event"]["pos"]]
        assert math.dist(hit["source"], hit["slotPixel"]) < 1, hit
        assert math.dist(hit["actorFoot"], hit["engineFoot"]) < hit["tileWidth"] * .7, hit
        assert math.dist(hit["actorFoot"], hit["foot"]) < 1, hit
        if shots:
            # The display can advance between screenshot RPCs. Save the exact completed frame too.
            frame = page.evaluate("mapObservation.frame").split(",", 1)[1]
            (shots/f"{name}-iso-spike-frame.png").write_bytes(base64.b64decode(frame))
        shot("spike")
        assert not errors, errors
        print(json.dumps({"view":width, "layers":layers, "chest":chest, "tavern":tavern_hit, "stairShiftPx":shift, "placed":target, "fork":{"id":ident, "from":old, "to":path},
                          **observed}, ensure_ascii=False), flush=True)
    except Exception:
        print(json.dumps({"width":width, "errors":errors[:4], "state":page.evaluate("""() => ({
            layer:window.__mapLayer?.(), day:window.__V?.()?.day?.no, phase:window.__V?.()?.day?.phase,
            visitors:window.__V?.()?.advs?.slice(0,3).map(a=>[a.id,a.x,a.y]),
            actors:window.mapObservation?.actors,hits:window.mapObservation?.events?.slice(0,3),
            speed:document.querySelector("#spd .main")?.textContent, paused:document.querySelector("#pz")?.textContent})""")},
            ensure_ascii=False), flush=True)
        raise
    finally:
        context.close()


def check_reduced_controls(browser, html):
    context = browser.new_context(viewport={"width":390, "height":844}, has_touch=True, reduced_motion="reduce")
    try:
        page = context.new_page()
        url = "http://127.0.0.1/dungeon-motion-check"
        page.route("https://**/*", lambda r: r.fulfill(content_type="text/css", body=""))
        page.route(url, lambda r: r.fulfill(content_type="text/html", body=html))
        page.goto(url)
        page.wait_for_function("window.__V?.()")
        page.evaluate("__act({op:'new',seed:1})")
        handle = page.locator('#grab')
        handle.tap()
        assert handle.get_attribute("aria-expanded") == "false"
        handle.press("Enter")
        assert handle.get_attribute("aria-expanded") == "true"
        handle.press("Space")
        assert handle.get_attribute("aria-expanded") == "false"
        before = page.locator("#dawn").bounding_box()["y"]
        for card in ("chest", "spikes"):
            page.locator(f"#hand .card[data-cid={card}]").first.tap()
            r = page.evaluate("__V().rooms.find(r=>r.usable)")
            tap_world(page, True, [r["x"]+1.5, r["y"]+1.5])
            links = page.evaluate("__V().forecast.links")
            effect = page.evaluate("observedLinks()")
            assert effect["arcs"] == 0
            if card == "chest":
                assert not links and not effect["calls"], (links, effect)
            else:
                assert any(link["row"] == "drop" and [link["from"], link["to"]] == [0, 1] for link in links), links
                assert effect["calls"], effect
        after = page.locator("#dawn").bounding_box()["y"]
        assert abs(before-after) <= 1, (before, after)
        original = page.evaluate("call({op:'save_json'}).r")
        for layer in ("surface", "dungeon"):
            rect = page.locator("#cv").bounding_box()
            gesture(page, True, [rect["x"]+rect["width"]*.7, rect["y"]+rect["height"]*.45], layer)
            assert page.evaluate("__layerAnim()") is None
        assert page.evaluate("call({op:'save_json'}).r") == original
        print(json.dumps({"reducedMotion":True,"drawerKeyboard":True,"dawnY":[before,after],"links":links}), flush=True)
    finally:
        context.close()


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--html", type=Path, default=Path(__file__).resolve().parents[1]/"dist/index.html")
    ap.add_argument("--chromium", default=shutil.which("chromium"))
    ap.add_argument("--shots", type=Path)
    args = ap.parse_args()
    if args.shots:
        args.shots.mkdir(parents=True, exist_ok=True)
    html = args.html.read_text()
    marker = "window.__V = () => V;"
    assert html.count(marker) == 1
    with sync_playwright() as p:
        browser = p.chromium.launch(executable_path=args.chromium)
        try:
            observed = html.replace(marker, marker+OBSERVE)
            check_reduced_controls(browser, observed)
            for width in (390, 1280):
                run(browser, observed, width, args.shots)
        finally:
            browser.close()


if __name__ == "__main__":
    main()
