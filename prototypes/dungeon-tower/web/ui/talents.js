  // 天赋：四条分支并排
  // ---------- 连线树（天赋页、首领天赋共用，照 TBH 的符文树：方块节点 + 连线，点节点看详情） ----------
  // nodes: [{id, branch, pos:[x,y], req}]；st(id) → "max" | "can" | "open" | "locked"；lv(id)；ic(id) 图标键
  function treeEdges(nodes) {
    const first = {}, out = [];
    for (const n of nodes) {
      const rq = n.req && Object.keys(n.req)[0];
      if (rq) out.push([rq, n.id]);
      else if (first[n.branch]) out.push([first[n.branch], n.id]);
      else out.push(["root", n.id]);
      if (!first[n.branch]) first[n.branch] = n.id;
    }
    return out;
  }
  function treeHtml(nodes, o) {
    const U = Math.round((PHONE() ? 44 : 58) * (o.gap || 1)), N = PHONE() ? 36 : 44;
    const all = [{ id: "root", pos: [0, 0] }, ...nodes];
    const xs = all.map(n => n.pos[0]), ys = all.map(n => n.pos[1]);
    const x0 = Math.min(...xs), y0 = Math.min(...ys), W = (Math.max(...xs) - x0 + 1) * U, H = (Math.max(...ys) - y0 + 1) * U;
    const P = id => { const n = all.find(m => m.id === id); return [(n.pos[0] - x0) * U + U / 2, (n.pos[1] - y0) * U + U / 2]; };
    const lines = treeEdges(nodes).map(([a, b]) => {
      const [ax, ay] = P(a), [bx, by] = P(b), lit = (a === "root" || o.lv(a) > 0) && o.st(b) !== "locked";
      return `<line x1="${ax}" y1="${ay}" x2="${bx}" y2="${by}" class="${o.lv(b) > 0 ? "on" : lit ? "open" : ""}"/>`;
    }).join("");
    const box = (id, inner, cls, attr) => { const [x, y] = P(id); return `<button class="tn ${cls}" ${attr} style="left:${x - N / 2}px;top:${y - N / 2}px;width:${N}px;height:${N}px">${inner}</button>`; };
    let h = `<div class="tree" style="width:${W}px;height:${H}px"><svg width="${W}" height="${H}">${lines}</svg>`;
    h += box("root", o.root, "root", "");
    for (const n of nodes) {
      const st = o.st(n.id), lv = o.lv(n.id);
      h += box(n.id, `${icon(o.ic(n.id), PHONE() ? "" : "")}${lv ? `<i>${lv}</i>` : ""}`, `b-${n.branch} ${st}${o.sel === n.id ? " sel" : ""}`, `${o.attr}="${n.id}" title="${o.name(n.id)}"`);
    }
    return h + `</div>`;
  }
  let runeSel = null;
  const ROMAN = ["", "I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X"];
  // 同一种加成拆成好几个节点时，名字后面带段号
  function runeName(id) {
    const r = G.RUNES[id], stat = G.statOf(id), seg = r && r.stat ? +id.slice(stat.length + 1) : 0;
    return seg ? t("rune_seg", { name: t("rune." + stat), n: ROMAN[seg] || seg }) : t("rune." + stat);
  }
  function pageRune() {
    // 没开放的地区段不画（#646）：开了新区，树上才长出新的一段
    const st = S(), nodes = (DATA.runes || []).filter(r => G.runeOpen(r.id));
    const totalLv = nodes.reduce((a, r) => a + G.nodeLv(r.id), 0);
    const stOf = id => { const r = nodes.find(x => x.id === id); return G.nodeLv(id) >= r.max ? "max" : !G.runeReqOk(id) || !G.runeOpen(id) ? "locked" : G.canBuyRune(id) ? "can" : "open"; };
    if (!runeSel || !nodes.some(r => r.id === runeSel)) runeSel = (nodes.find(r => stOf(r.id) === "can") || nodes[0]).id;
    const tree = treeHtml(nodes, { lv: G.nodeLv, st: stOf, ic: id => "icon.t." + G.statOf(id), name: runeName, attr: "data-tnode", gap: 1.5, sel: runeSel, root: icon("icon.t.root") });
    const r = nodes.find(x => x.id === runeSel), stat = G.statOf(r.id), lv = G.nodeLv(r.id), cost = G.runeCost(r.id), reqOk = G.runeReqOk(r.id), can = G.canBuyRune(r.id), max = lv >= r.max;
    const reqs = !reqOk && r.req ? Object.entries(r.req).filter(([k, n]) => G.nodeLv(k) < n).map(([k, n]) => t("rune_req", { name: runeName(k), n })).join(" · ") : "";
    const kNow = 1 + G.statSum(stat), tot = G.runeLv(stat), totMax = G.statMax(stat);
    const desc = t("rune_desc." + stat, { p: Math.round((r.step || 0) * 100), n: r.step || 1, k: r2(kNow), s: Math.round(G.statSum(stat) * 100) });
    const sum = totMax > r.max ? `<div class="small dim">${t("rune_stat_tot", { n: tot, m: totMax })}</div>` : "";
    const det = `<div class="tdet b-${r.branch}"><div class="tdet-h">${icon("icon.t." + stat)}<div><b>${runeName(r.id)}</b><div class="small">${t("rune_branch." + r.branch)} · ${t("rune_lv", { n: lv, m: r.max })}</div></div></div>
      <div class="tdet-d">${desc}</div>${sum}${reqs ? `<div class="tdet-req">${reqs}</div>` : ""}${!G.runeOpen(r.id) ? `<div class="tdet-req">${t("rune_open_need", { name: t("region." + r.open) })}</div>` : ""}
      <div class="tdet-f">${max ? `<button disabled>${t("rune_max")}</button>` : `<button class="${can ? "gold" : ""}" data-rune="${r.id}" ${can ? "" : "disabled"}>${can || !reqOk ? t("tal_buy", { c: nf(cost) }) : t("short_magic", { n: nf(cost - st.magic) })}</button>`}</div></div>`;
    return `<div class="rune-bar"><b>${t("tab_rune")}</b><span class="small">${t("rune_total", { n: totalLv })} · ${t("magic")} ${nf(st.magic)}</span><button class="sm" data-reset="1">${t("reset")}</button></div>
      <div class="tpage"><div class="twrap">${tree}</div>${det}</div>`;
  }
  // 首领天赋：弹窗里一棵小树
  let btUid = null, btSel = null;
  function openBossTree(uid) { btUid = uid; btSel = null; renderBossTree(); $("modal").classList.add("on"); }
  function renderBossTree() {
    const b = G.findBoss(btUid); if (!b) return;
    const nodes = G.bossTree(b), pts = G.bossTalPoints(b);
    const stOf = id => G.btLv(b, id) >= G.btNode(b, id).max ? "max" : !G.bossTalReqOk(b, id) ? "locked" : G.canBossTal(b, id) ? "can" : "open";
    if (!btSel) btSel = (nodes.find(n => stOf(n.id) === "can") || nodes[0]).id;
    const tree = treeHtml(nodes, { lv: id => G.btLv(b, id), st: stOf, ic: id => "icon.bt." + id, name: id => t("btal." + id), attr: "data-bnode", sel: btSel, root: `<div class="art-icon" style="${artStyle(portraitOf("boss", b), PHONE() ? 32 : 40)}"></div>` });
    if (!G.btNode(b, btSel)) btSel = nodes[0].id;
    const n = G.btNode(b, btSel), lv = G.btLv(b, btSel), can = G.canBossTal(b, btSel);
    const reqs = !G.bossTalReqOk(b, btSel) ? Object.entries(n.req || {}).map(([k, m]) => t("rune_req", { name: t("btal." + k), n: m })).join(" · ") : "";
    const sk = btSel === "skill2" ? t("boss_skill2." + G.BOSSES[b.id].skill2.id) : "";
    const det = `<div class="tdet b-${n.branch}"><div class="tdet-h">${icon("icon.bt." + btSel)}<div><b>${t("btal." + btSel)}</b><div class="small">${t("btal_branch." + n.branch)} · ${t("rune_lv", { n: lv, m: n.max })}</div></div></div>
      <div class="tdet-d">${t("btal_desc." + btSel, { p: Math.round(n.step * 100), s: sk })}</div>${reqs ? `<div class="tdet-req">${reqs}</div>` : ""}
      <div class="tdet-f">${lv >= n.max ? `<button disabled>${t("rune_max")}</button>` : `<button class="${can ? "gold" : ""}" data-btal="${btSel}" ${can ? "" : "disabled"}>${pts ? t("btal_buy") : t("btal_nopt")}</button>`}</div></div>`;
    $("mbox").innerHTML = `<div class="mhead"><h2>${t("btal_t", { name: nameOf("boss", b), lv: b.lv })}</h2><button class="sm" data-close="1">✕</button></div>
      <div class="small" style="margin:-4px 0 8px">${t("btal_pts", { n: pts })} · ${t("souls_pool", { n: S().souls || 0 })}
      <button class="sm" data-btreset="1">${t("btal_reset")}</button></div>
      <div class="tpage modal-t"><div class="twrap">${tree}</div>${det}</div>`;
  }
