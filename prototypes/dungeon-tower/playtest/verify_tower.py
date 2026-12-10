import functools, http.server, threading
from pathlib import Path
from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parents[1]
DIST_DIR = ROOT / "dist"
OUT = Path("/home/antigravity/.gemini/jetski/brain/v1/default/jetski_remote_agents_3p_devbox/92a5d871-3c14-49c9-8d92-5b9615163535/scratch/tower-shots")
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
    page.screenshot(path=str(OUT / "desktop-01-opening.png"))

    # 1. Manual clicker card cast onto Floor 1
    e_before = page.evaluate("() => __T.state.energy")
    page.locator("#hand .card").first.click()
    page.wait_for_timeout(120)
    b1_pt = page.evaluate("""() => {
      const r = document.getElementById('cv').getBoundingClientRect();
      return { x: r.left + r.width * 0.5, y: r.top + 150 };
    }""")
    page.mouse.click(b1_pt["x"], b1_pt["y"])
    page.wait_for_timeout(200)
    e_after = page.evaluate("() => ({ energy: __T.state.energy, activeBuf: __T.state.floors[0].activeBuf.length })")
    print("1. DESKTOP MANUAL CAST:", {"before": round(e_before, 2), "after": e_after})
    assert e_after["activeBuf"] >= 1, e_after

    # 2. Unlock Permanent Slot 1 + Socket a card (verifies deck thins!)
    page.evaluate("() => { __T.state.magic = 600; }")
    page.wait_for_timeout(250)
    page.locator("#btn-lord").click()
    page.wait_for_timeout(150)
    page.locator("#buy-slot").click()
    page.wait_for_timeout(150)
    page.locator("#mclose").click()
    page.wait_for_timeout(150)
    before_free = page.evaluate("() => __T.state.hand.length + __T.state.drawPile.length + __T.state.discardPile.length")
    page.locator("#hand .card [data-qsock]").first.click()
    page.wait_for_timeout(200)
    after_sock = page.evaluate("() => ({ perm: __T.socketedUids().size, free: __T.state.hand.length + __T.state.drawPile.length + __T.state.discardPile.length })")
    print("2. SOCKET & DECK THIN:", {"beforeFree": before_free, "after": after_sock})
    assert after_sock["perm"] == 1 and after_sock["free"] == before_free - 1, after_sock

    # 3. Open Card Pack & Pick
    page.locator("#pack-btn").click()
    page.wait_for_timeout(180)
    page.screenshot(path=str(OUT / "desktop-02-pack-modal.png"))
    page.locator(".pick-card[data-pick]").first.click()
    page.wait_for_timeout(180)
    print("3. PACK PICKED, DECK:", page.evaluate("() => __T.state.deck.map(c => c.id + ':Lv' + c.lv)"))

    # 4. Simulate forward to Tier 3 multi-floor mid-game state & capture live 3-floor pipeline screenshot!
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
        if (S.energy >= 1 && S.hand.length && step % 5 === 0) __T.castCard(0, S.floors.length - 1);
      }
      return { tier: __T.state.tier, floors: __T.state.floors.length, magic: Math.round(__T.state.magic), infamy: __T.calcInfamy(), mps: Math.round(__T.magicPerSec()) };
    }""")
    print("4. MID-GAME MULTI-FLOOR:", mid)
    assert mid["tier"] >= 2 and mid["floors"] >= 2, mid
    page.wait_for_timeout(600)
    page.screenshot(path=str(OUT / "desktop-03-midgame-multifloor.png"))

    # 5. Open Raid Examination Card modal
    page.locator("#raid-btn").click()
    page.wait_for_timeout(180)
    page.screenshot(path=str(OUT / "desktop-04-raid-card.png"))
    page.locator("#raid-no").click()
    page.wait_for_timeout(120)

    # 6. Open Lord Modal -> Rebirth -> Buy Talent -> Verify Run 2
    page.locator("#btn-lord").click()
    page.wait_for_timeout(180)
    page.screenshot(path=str(OUT / "desktop-05-lord-tree.png"))
    page.locator("#btn-rebirth").click()
    page.wait_for_timeout(180)
    after_rb = page.evaluate("() => ({ runs: __T.meta.runs, infamy: __T.meta.infamy })")
    print("5. REBIRTH:", after_rb)
    assert after_rb["runs"] == 2 and after_rb["infamy"] > 0, after_rb
    if page.locator('[data-tl="start_slot"]:not([disabled])').count():
        page.locator('[data-tl="start_slot"]').click()
        page.wait_for_timeout(120)
        assert page.evaluate("() => __T.tLv('start_slot') === 1")
    page.locator("#mclose").click()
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
    # Advance slightly so 2 floors + visitors are visible on phone
    page.evaluate("""() => {
      __T.state.magic = 500;
      __T.buyLordSlot();
      __T.socketCard(__T.state.deck[0].uid, 0, 0);
      for (let i = 0; i < 60; i++) __T.step(0.2);
    }""")
    page.wait_for_timeout(450)
    page.screenshot(path=str(OUT / "phone-01-live.png"))
    layout = page.evaluate("""() => {
      const dock = document.getElementById('dock').getBoundingClientRect();
      const card = document.querySelector('#hand .card').getBoundingClientRect();
      return { dockH: Math.round(dock.height), cardW: Math.round(card.width), cardH: Math.round(card.height), viewportW: window.innerWidth, overflowX: document.documentElement.scrollWidth > window.innerWidth };
    }""")
    print("6. PHONE LAYOUT:", layout)
    assert not layout["overflowX"], layout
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
print("ALL DUNGEON-TOWER DEMO VERIFICATIONS PASSED!")
