import functools, http.server, threading
from pathlib import Path
from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parents[1]
DIST_DIR = ROOT / "dist"
OUT = Path("/home/antigravity/.gemini/jetski/brain/v1/default/jetski_remote_agents_3p_devbox/92a5d871-3c14-49c9-8d92-5b9615163535/scratch/tower-shots-v2")
OUT.mkdir(parents=True, exist_ok=True)
CHROMIUM = "/usr/bin/google-chrome"


class QuietHandler(http.server.SimpleHTTPRequestHandler):
    def log_message(self, *args): pass
    def do_GET(self):
        if self.path == "/favicon.ico":
            self.send_response(204); self.end_headers(); return
        super().do_GET()


def start_server():
    srv = http.server.ThreadingHTTPServer(("127.0.0.1", 0), functools.partial(QuietHandler, directory=str(DIST_DIR)))
    threading.Thread(target=srv.serve_forever, daemon=True).start()
    return srv, f"http://127.0.0.1:{srv.server_address[1]}/index.html"


def test_desktop(browser, url):
    ctx = browser.new_context(viewport={"width": 1280, "height": 800})
    page = ctx.new_page()
    errs = []
    page.on("pageerror", lambda e: errs.append(f"pageerror: {e}"))
    page.on("console", lambda m: errs.append(f"console.{m.type}: {m.text}") if m.type == "error" else None)

    page.goto(url, wait_until="domcontentloaded")
    page.wait_for_function("() => window.__T && document.querySelector('#hand .card')", timeout=10000)
    page.wait_for_timeout(700)
    page.screenshot(path=str(OUT / "desktop-01-opening-iso.png"))

    # 1. Click card -> click isometric chamber center -> casts immediately
    page.locator("#hand .card").first.click()
    page.wait_for_timeout(120)
    center = page.evaluate("""() => {
      const r = document.getElementById('cv').getBoundingClientRect();
      return { x: r.left + r.width * 0.5, y: r.top + r.height * 0.5 };
    }""")
    page.mouse.click(center["x"], center["y"])
    page.wait_for_timeout(180)
    c1 = page.evaluate("() => ({ activeBuf: __T.state.floors[0].activeBuf.length, energy: __T.state.energy })")
    print("1. ISO CHAMBER CAST:", c1)
    assert c1["activeBuf"] >= 1, c1

    # 2. Drag hand card and drop OUTSIDE chamber -> cancels cleanly without casting (fc1cc4a rule)
    buf_before = page.evaluate("() => __T.state.floors[0].activeBuf.reduce((a,x)=>a+x.left,0)")
    card_box = page.locator("#hand .card").first.bounding_box()
    page.mouse.move(card_box["x"] + 40, card_box["y"] + 40)
    page.mouse.down()
    page.mouse.move(center["x"] - 310, center["y"] - 220, steps=8)
    page.wait_for_timeout(80)
    page.mouse.up()
    page.wait_for_timeout(150)
    buf_after = page.evaluate("() => __T.state.floors[0].activeBuf.reduce((a,x)=>a+x.left,0)")
    print("2. CANCEL DRAG OUTSIDE:", {"before": buf_before, "after": buf_after})
    assert buf_after == buf_before, (buf_before, buf_after)

    # 3. Switch to Lord tab in #work -> buy 1st Permanent Slot -> switch back to Hand -> socket card -> deck thins!
    page.evaluate("() => { __T.state.magic = 650; }")
    page.wait_for_timeout(200)
    page.locator('#hudnav .tab[data-w="lord"]').click()
    page.wait_for_timeout(150)
    page.locator("#buy-slot").click()
    page.wait_for_timeout(150)
    page.locator('#hudnav .tab[data-w="hand"]').click()
    page.wait_for_timeout(150)
    free_before = page.evaluate("() => __T.state.hand.length + __T.state.drawPile.length + __T.state.discardPile.length")
    page.locator("#hand .card [data-qsock]").first.click()
    page.wait_for_timeout(180)
    after_sock = page.evaluate("() => ({ perm: __T.socketedUids().size, free: __T.state.hand.length + __T.state.drawPile.length + __T.state.discardPile.length })")
    print("3. SOCKET & DECK THIN:", {"beforeFree": free_before, "after": after_sock})
    assert after_sock["perm"] == 1 and after_sock["free"] == free_before - 1, after_sock

    # 4. Click chamber with no card selected -> pointer-anchored #sheet opens
    page.mouse.click(center["x"], center["y"])
    page.wait_for_timeout(180)
    sh_on = page.evaluate("() => document.getElementById('sheet').classList.contains('on')")
    print("4. POINTER-ANCHORED SHEET:", {"on": sh_on})
    assert sh_on
    page.locator("#sh-ut").click()
    page.wait_for_timeout(120)
    page.locator("#sh-x").click()

    # 5. 3D Flip-Card Pack Opening
    page.locator("#packs .pk").first.click()
    page.wait_for_timeout(520)
    page.screenshot(path=str(OUT / "desktop-02-pack-flip.png"))
    page.locator("#offer .fc").first.click()
    page.wait_for_timeout(200)
    print("5. 3D PACK PICKED, DECK:", page.evaluate("() => __T.state.deck.map(c => c.id + ':Lv' + c.lv)"))

    # 6. Advance to 3-floor midgame + test #map-layers dropdown switching (surface / b1 / b2 / b3)
    mid = page.evaluate("""() => {
      for (let step = 0; step < 900; step++) {
        __T.step(0.2);
        const S = __T.state;
        if (S.bossOffer) __T.pickBoss(S.bossOffer.bosses[0], S.bossOffer.terrains[S.floors.length % S.bossOffer.terrains.length]);
        if (S.offer) __T.pickPack(0);
        const sc = __T.lordSlotCost(); if (sc !== null && S.magic >= sc) __T.buyLordSlot();
        if (!S.raid) {
          for (let fi = 0; fi < S.floors.length; fi++) {
            const ei = S.floors[fi].permSlots.findIndex(x => x === null);
            if (ei >= 0) {
              const sock = __T.socketedUids();
              const cand = S.deck.find(c => !sock.has(c.uid));
              if (cand) __T.socketCard(cand.uid, fi, ei);
            }
          }
        }
        if (!S.offer && S.magic >= __T.packCost() && S.packBuys < 6) { __T.openPack(); __T.pickPack(0); }
        for (let fi = 0; fi < S.floors.length; fi++) {
          const tc = __T.terrainCost(fi); if (tc !== null && S.magic >= tc) __T.upgradeTerrain(fi);
          const bc = __T.bossCost(fi); if (bc !== null && S.magic >= bc) __T.upgradeBoss(fi);
        }
        if (!S.raid && !S.bossOffer && S.tier < 3 && __T.estimateRaid().ok) __T.startRaid();
        if (S.energy >= 1 && S.hand.length && step % 6 === 0) __T.castCard(0, S.floors.length - 1);
      }
      __setLayer('b2');
      return { tier: __T.state.tier, floors: __T.state.floors.length, layer: __layer(), infamy: __T.calcInfamy() };
    }""")
    print("6. MID-GAME ISO STACK:", mid)
    assert mid["floors"] >= 2, mid
    page.wait_for_timeout(650)
    page.screenshot(path=str(OUT / "desktop-03-midgame-iso.png"))

    # Layer dropdown to surface & back
    page.locator("#layer-btn").click()
    page.wait_for_timeout(120)
    page.locator('#layer-menu [data-l="surface"]').click()
    page.wait_for_timeout(520)
    assert page.evaluate("() => __layer() === 'surface'")
    page.screenshot(path=str(OUT / "desktop-04-surface.png"))
    page.evaluate("() => __setLayer('b1')")
    page.wait_for_timeout(450)

    # 7. Lord tab Rebirth inside #work
    page.locator('#hudnav .tab[data-w="lord"]').click()
    page.wait_for_timeout(180)
    page.screenshot(path=str(OUT / "desktop-05-lord-panel.png"))
    page.locator("#btn-rebirth").click()
    page.wait_for_timeout(180)
    rb = page.evaluate("() => ({ runs: __T.meta.runs, infamy: __T.meta.infamy })")
    print("7. IN-PANEL REBIRTH:", rb)
    assert rb["runs"] == 2 and rb["infamy"] > 0, rb
    assert not errs, errs
    ctx.close()


def test_phone(browser, url):
    ctx = browser.new_context(viewport={"width": 390, "height": 844}, has_touch=True, is_mobile=True)
    page = ctx.new_page()
    errs = []
    page.on("pageerror", lambda e: errs.append(f"pageerror: {e}"))
    page.on("console", lambda m: errs.append(f"console.{m.type}: {m.text}") if m.type == "error" else None)

    page.goto(url, wait_until="domcontentloaded")
    page.wait_for_function("() => window.__T && document.querySelector('#hand .card')", timeout=10000)
    page.wait_for_timeout(450)
    page.screenshot(path=str(OUT / "phone-01-opening.png"))

    # 8. Phone #coach sits above #work, #grab toggles half <-> peek, picking card auto-peeks!
    c8 = page.evaluate("""() => {
      const c = document.getElementById('coach'), w = document.getElementById('work');
      const cr = c.getBoundingClientRect(), wr = w.getBoundingClientRect();
      return { parent: c.parentElement?.id, coachBot: Math.round(cr.bottom), workTop: Math.round(wr.top), dr: w.dataset.dr, overflowX: document.documentElement.scrollWidth > window.innerWidth };
    }""")
    print("8. PHONE COACH & DRAWER:", c8)
    assert c8["parent"] == "work" and c8["coachBot"] <= c8["workTop"] + 2 and not c8["overflowX"], c8

    page.locator("#grab").click()
    page.wait_for_timeout(280)
    dr1 = page.evaluate("() => document.getElementById('work').dataset.dr")
    page.locator("#grab").click()
    page.wait_for_timeout(280)
    dr2 = page.evaluate("() => document.getElementById('work').dataset.dr")
    assert dr1 == "peek" and dr2 == "half", (dr1, dr2)

    page.locator("#hand .card").first.click()
    page.wait_for_timeout(300)
    dr3 = page.evaluate("() => document.getElementById('work').dataset.dr")
    print("9. PHONE GRAB & PICK AUTO-PEEK:", {"after1": dr1, "after2": dr2, "afterPick": dr3})
    assert dr3 == "peek", dr3
    page.screenshot(path=str(OUT / "phone-02-pick-peek.png"))
    assert not errs, errs
    ctx.close()


srv, url = start_server()
try:
    with sync_playwright() as p:
        b = p.chromium.launch(executable_path=CHROMIUM, headless=True)
        test_desktop(b, url)
        test_phone(b, url)
        b.close()
finally:
    srv.shutdown()
print("ALL 9 DUNGEON-ALIGNED TOWER DEMO CHECKS PASSED!")
