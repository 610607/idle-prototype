  const pages = { here:hereHtml, team:pageTeam, bag:pageBag, rune:pageRune, region:pageRegion, set:pageSet };
  const dotSeen = {};
  let pageHtml = "", lastTab = null, revealForm = false, teamJump = false;
  function renderPage() {
    const rBuy = affordableRuneCount(), st = S();
    const nFresh = st.items.filter(o => o.isNew).length + st.mobs.filter(o => o.isNew).length + st.bosses.filter(o => o.isNew).length;
    const raidDot = G.raidReady() && !st.cleared.includes(st.region);
    const awN = st.bosses.filter(b => { const c = G.awCost(b); return (c != null && (st.souls || 0) >= c) || (G.placeOf("boss", b.uid) && G.bossTalPoints(b) > 0); }).length;
    // 页签按功能开关露出（#646）：没开的不画，开着的页被收回时回本层
    if (TAB_FEAT[tab] && !G.featOpen(TAB_FEAT[tab])) tab = "here";
    newTabs.delete(tab);
    if (tab === "rune") dotSeen.rune = rBuy; else if (dotSeen.rune > rBuy) dotSeen.rune = rBuy;
    if (tab === "team") dotSeen.team = awN; else if (dotSeen.team > awN) dotSeen.team = awN;
    for (const b of $("page-nav").querySelectorAll(".tab")) {
      const w = b.dataset.w;
      const off = !!TAB_FEAT[w] && !G.featOpen(TAB_FEAT[w]);
      // 没开放的页签灰着占位（设计者 12-13：位置不挪），点了说怎么开
      b.classList.toggle("locked", off); b.style.opacity = off ? "0.35" : "";
      // 角标只用点：数字（能点的天赋、新到的卡）容易让人以为是“能做几次”
      // 红点只标新的：进过这页就灭，等能做的事变多了再亮（Fable 问题 8 甲）
      const bdg = newTabs.has(w) ? `<span class="bd">${t("tab_new")}</span>` : w === "rune" && rBuy > (dotSeen.rune ?? 0) ? `<span class="bd g dot"></span>` : w === "bag" && nFresh ? `<span class="bd dot"></span>` : w === "team" && (awN > (dotSeen.team ?? 0) || dolls.company && st.jail?.length) ? `<span class="bd dot"></span>` : w === "region" && raidDot ? `<span class="bd dot"></span>` : "";
      const html = t(TAB_LABEL[w]) + bdg;
      if (b.innerHTML !== html) b.innerHTML = html;
      b.classList.toggle("on", w === tab);
    }
    $("coach").hidden = tab !== "here";
    if (tab === "team" && document.activeElement?.matches("select[data-wearer]")) return;
    if (tab === "region" && document.activeElement?.matches("select[data-hunt]")) return;
    if (tab === "set" && lastTab === "set") return;
    $("page-body").dataset.page = tab;
    $("page-body").classList.toggle("fixed", tab === "here" || tab === "bag");
    if (tab === "here") deployN = G.deployCount();
    const html = pages[tab]();
    if (html !== pageHtml || lastTab !== tab) {
      const body = $("page-body"), top = lastTab === tab ? body.scrollTop : 0, g0 = $("dk-grid") || $("wk-grid"), gTop = lastTab === tab && g0 ? g0.scrollTop : 0;
      const r0 = document.querySelector(".wk-rows"), rTop = r0 ? r0.scrollTop : 0;
      // 合成、分解分页（手机整页在 .wk-body 里滚）：同一分页重画时留住位置
      const wb0 = lastTab === tab && body.querySelector(".wk-body"), wbAt = wb0 ? [wb0.closest(".wk").dataset.sub, wb0.scrollTop] : null;
      // 天赋树在自己的框里滚：同页重画时留住位置，刚进页时把选中的节点滚到中间（首屏不再是空白一角）
      // 看页上原来是不是天赋树（lastTab 有时被清空强制重画，不能拿它判断），点节点、学天赋都不让树挪
      const tw0 = tab === "rune" && body.querySelector(".twrap"), twAt = tw0 ? [tw0.scrollLeft, tw0.scrollTop] : null;
      // 战斗更新会重建编队。保留同一层、同一页的滚动位置。
      const sameFloor = tab === "here" && lastTab === tab && body.querySelector(".dk")?.dataset.floor === String(activeFi);
      const offsets = new Map();
      if (sameFloor) {
        for (const selector of [".dk", ".dk.idle .dk-bar", ".dk-grid.shelf", ".dk-sheet"]) {
          const y = body.querySelector(selector)?.scrollTop;
          if (y) offsets.set(selector, y);
        }
      }
      body.innerHTML = html; body.scrollTop = top;
      if (revealForm) {
        body.querySelector(".team-pic .big")?.classList.add("evolving");
        revealForm = false;
      }
      for (const [selector, y] of offsets) {
        const panel = body.querySelector(selector);
        if (panel) panel.scrollTop = y;
      }
      const g1 = $("dk-grid") || $("wk-grid");
      const subSame = !g0?.closest(".wk") || g0.closest(".wk").dataset.sub === g1?.closest(".wk")?.dataset.sub;
      if (g1 && (tab === "bag" && subSame || sameFloor && g0?.dataset.list === g1.dataset.list)) g1.scrollTop = gTop;
      markDrop();
      const r1 = document.querySelector(".wk-rows"); if (r1) r1.scrollTop = rTop;
      const wb1 = body.querySelector(".wk-body"); if (wb1 && wbAt && wb1.closest(".wk").dataset.sub === wbAt[0]) wb1.scrollTop = wbAt[1];
      // 图鉴：点了谁，详情滚进来（手机详情在列表下面）
      if (teamJump && tab === "team") body.querySelector(".team-det")?.scrollIntoView({ block: "nearest" });
      teamJump = false;
      // 手机合成页：背包不满一屏时，详情抽屉跟着往上提，不留一大块空、也不把详情压成一小条
      const wd = PHONE() && body.querySelector(".wk-detail:not(.none)"), wg = wd && body.querySelector("#wk-grid");
      if (wg) wd.style.top = Math.max(150, Math.min(300, wg.offsetTop + wg.scrollHeight + 2)) + "px";
      const tw1 = body.querySelector(".twrap");
      if (tw1 && twAt) { tw1.scrollLeft = twAt[0]; tw1.scrollTop = twAt[1]; }
      else if (tw1) {
        const n = tw1.querySelector(".tn.sel") || tw1.querySelector(".tn.root");
        if (n) { const a = n.getBoundingClientRect(), w = tw1.getBoundingClientRect(); tw1.scrollLeft += a.left - w.left - (w.width - a.width) / 2; tw1.scrollTop += a.top - w.top - (w.height - a.height) / 2; }
      }
      // 手机：选中的格子滚进抽屉上面露出的两行
      if (tab === "bag" && sel && sel.uid !== wkLastSel && g1) { const c = g1.querySelector(".cell.sel"); if (c && PHONE()) g1.scrollTop = c.offsetTop - g1.offsetTop - 4; }
      wkLastSel = sel ? sel.uid : 0;
      pageHtml = html; lastTab = tab;
    }
    glowUids.clear();
  }
