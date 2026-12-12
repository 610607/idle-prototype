  // ---------- 拖拽：照地城原型。移动 6px 才算拖，触屏按住 0.3 秒；幽灵跟手；松手出结果字；松手后吞掉这一次点击 ----------
  let drag = null, swallowUntil = 0;
  const DRAG_PX = 6, HOLD_MS = 300;
  function cellInfo(c) {
    if (c.dataset.slot) { const [k, fi, si] = c.dataset.slot.split(":"); const u = slotOcc(k, +fi, +si); return u ? { kind: k, uid: u, from: { fi: +fi, si: +si } } : null; }
    if (c.dataset.uid) return { kind: c.dataset.k, uid: +c.dataset.uid, from: null };
    return null;
  }
  $("page-body").addEventListener("pointerdown", e => {
    if (tab !== "here" || drag || e.button > 0) return;
    const c = formationCell(e.target); if (!c?.hasAttribute("data-drag")) return;
    const info = cellInfo(c); if (!info) return;
    drag = Object.assign(info, { el: c, x0: e.clientX, y0: e.clientY, lx: e.clientX, ly: e.clientY, id: e.pointerId, touch: e.pointerType !== "mouse", on: false, timer: 0 });
    if (drag.touch) drag.timer = setTimeout(() => { if (drag && !drag.on) startDrag(); }, HOLD_MS);
  });
  function startDrag() {
    const d = drag; d.on = true;
    const r = d.el.getBoundingClientRect(), g = d.el.cloneNode(true);
    g.classList.add("ghost"); g.classList.remove("sel", "dim"); g.style.width = r.width + "px"; g.style.height = r.height + "px";
    document.body.appendChild(g); d.ghost = g;
    d.el.classList.add("src");
    markDrop();
    try { navigator.vibrate && navigator.vibrate(8); } catch (e) {}
    moveGhost();
  }
  // 拖着时高亮能放的槽；层签也能放：停在层签上一会儿就切到那层
  function markDrop() {
    const d = drag; if (!d || !d.on) return;
    for (const c of $("page-body").querySelectorAll(".cell[data-slot]")) c.classList.add(c.dataset.slot.startsWith(d.kind + ":") ? "drop-ok" : "drop-no");
    if (d.from && $("dk-grid")?.dataset.list === d.kind) $("dk-grid").classList.add("drop-ok");
    for (const c of $("page-body").querySelectorAll(".cell[data-uid]")) if (+c.dataset.uid === d.uid) c.classList.add("src");
    for (const c of document.querySelectorAll(".lt")) c.classList.add("drop-ok");
  }
  function hoverTab(x, y) {
    const el = document.elementFromPoint(x, y), lt = el && el.closest(".lt"), fi = lt ? +lt.dataset.fi : -1;
    if (fi === drag.tabFi) return;
    clearTimeout(drag.tabT); drag.tabFi = fi;
    if (fi >= 0 && fi !== activeFi) drag.tabT = setTimeout(() => { if (drag && drag.on) { setFloor(fi); slotSel = null; renderPage(); renderStrip(); } }, 350);
  }
  const ghostXY = () => [drag.lx, drag.ly - (drag.touch ? 40 : 0)];
  function moveGhost() { const [x, y] = ghostXY(); drag.ghost.style.transform = `translate(${x - 34}px,${y - 34}px)`; }
  function endDrag() {
    const d = drag; if (!d) return;
    clearTimeout(d.timer); clearTimeout(d.tabT);
    if (d.ghost) d.ghost.remove();
    for (const c of document.querySelectorAll(".drop-ok,.drop-no,.src")) c.classList.remove("drop-ok", "drop-no", "src");
    drag = null; dirty = true;
  }
  function dropText(x, y, txt, bad) {
    const el = document.createElement("div"); el.className = "drop-txt" + (bad ? " no" : ""); el.textContent = txt;
    el.style.left = x + "px"; el.style.top = y + "px"; document.body.appendChild(el);
    if (el.animate && !RM) el.animate([{ transform: "translate(-50%,-50%)", opacity: 1 }, { transform: "translate(-50%,calc(-50% - 24px))", opacity: 0 }], { duration: 600, easing: "ease-out", fill: "forwards" });
    setTimeout(() => el.remove(), 650);
  }
  function dropAt() {
    const d = drag, [x, y] = ghostXY();
    d.ghost.style.display = "none";
    const el = document.elementFromPoint(x, y), slot = el && formationCell(el), toGrid = el && el.closest("#dk-grid");
    swallowUntil = performance.now() + 400;
    if (slot?.dataset.slot) {
      const [k, fi, si] = slot.dataset.slot.split(":");
      if (k === d.kind && d.from && d.from.fi === +fi && d.from.si === +si) { endDrag(); return; }
      if (k !== d.kind) { dropText(x, y, t("drop_no"), true); endDrag(); return; }
      const wasPlaced = !!G.placeOf(k, d.uid), r = G.install(k, d.uid, +fi, +si);
      if (!r.ok) dropText(x, y, t("drop_no"), true);
      else {
        dropText(x, y, t(d.from ? (r.swapped ? "drop_swap" : "drop_move") : wasPlaced ? "drop_move" : "drop_put"));
        G.markSeen(d.uid); slotSel = null; pick = null; save();
      }
    } else if (toGrid && d.from && toGrid.dataset.list === d.kind) {
      G.uninstall(d.kind, d.uid); pick = slotSel = null;
      dropText(x, y, t("drop_off")); save();
    }
    else if (d.ghost.animate && !RM) {
      const r0 = d.el.getBoundingClientRect(), g = d.ghost; d.ghost = null; g.style.display = "";
      g.animate([{ transform: g.style.transform }, { transform: `translate(${r0.left}px,${r0.top}px)` }], { duration: 120 }).onfinish = () => g.remove();
    }
    endDrag();
  }
  addEventListener("pointermove", e => {
    if (!drag || e.pointerId !== drag.id) return;
    drag.lx = e.clientX; drag.ly = e.clientY;
    if (!drag.on) {
      const far = Math.hypot(e.clientX - drag.x0, e.clientY - drag.y0) > DRAG_PX;
      if (drag.touch) { if (far) endDrag(); return; }
      if (!far) return;
      startDrag();
    }
    moveGhost(); hoverTab(...ghostXY());
  });
  addEventListener("pointerup", e => { if (!drag || e.pointerId !== drag.id) return; if (drag.on) dropAt(); else endDrag(); });
  addEventListener("pointercancel", e => { if (drag && e.pointerId === drag.id) endDrag(); });
  document.addEventListener("touchmove", e => { if (drag && drag.on) e.preventDefault(); }, { passive: false });
  document.addEventListener("contextmenu", e => { if (e.target.closest && e.target.closest(".cell,[data-rune]")) e.preventDefault(); });
  function quickPut(c) {
    if (c.dataset.slot) { const [k, fi, si] = c.dataset.slot.split(":"), u = slotOcc(k, +fi, +si); if (u) { G.uninstall(k, u); toast(t("drop_off")); save(); dirty = true; } return; }
    const k = c.dataset.k, u = +c.dataset.uid, fi = activeFi, fl = S().floors[fi];
    let to = slotSel && slotSel.kind === k && slotSel.fi === fi ? slotSel : firstEmpty(k, fi);
    if (!to) { const row = k === "boss" ? [fl.boss] : k === "item" ? fl.items : fl.mobs; let mi = -1, mp = Infinity; row.forEach((x, si) => { const q = power(k, findAny(k, x)); if (q < mp) { mp = q; mi = si; } }); if (mi >= 0) to = { fi, si: mi }; }
    if (to) { place(k, u, to.fi, to.si); pick = null; }
  }
  $("page-body").addEventListener("contextmenu", e => { const c = tab === "here" && e.target.closest(".cell[data-drag]"); if (!c) return; e.preventDefault(); quickPut(c); });
  $("page-body").addEventListener("dblclick", e => { const c = tab === "here" && e.target.closest(".cell[data-drag]"); if (!c) return; quickPut(c); });
  document.addEventListener("click", e => { if (performance.now() < swallowUntil) { swallowUntil = 0; e.stopPropagation(); e.preventDefault(); } }, true);
  addEventListener("keydown", e => { if (e.key === "Escape" && drag) endDrag(); });
