  function cellHtml(kind, o, op) {
    const attrs = op.slot ? `data-slot="${op.slot}"` : `data-uid="${o.uid}" data-k="${kind}"`;
    const cls = `cell r${rarOf(kind, o)}${op.sel ? " sel" : ""}${op.dim ? " dim" : ""}${o.revive > 0 ? " dead" : ""}`;
    const tr = op.mark === "up" ? `<span class="c-tr up">↑</span>` : op.mark === "down" ? `<span class="c-tr down">↓</span>` : op.mark === "new" ? `<span class="c-tr nw">${t("new")}</span>` : op.mark === "use" ? `<span class="c-tr use">${t("cb_use")}</span>` : "";
    const lv = kind === "boss" ? o.lv : (o.ilvl || 1);
    return `<button class="${cls}" ${op.slot || op.sel != null ? `aria-pressed="${!!op.sel}"` : ""} ${attrs} ${op.nodrag ? "" : 'data-drag="1"'}><div class="art-icon c-art" style="${artStyle(artOf(kind, o, !!op.slot), 48)}"></div><span class="c-lv">${lv}</span>${tr}${op.tag ? `<span class="c-bl">${op.tag}</span>` : ""}${op.sock && kind !== "boss" ? sockPips(o) : ""}${o.lock ? `<span class="c-br">${t("lock_mark")}</span>` : op.count > 1 ? `<span class="c-br">×${op.count}</span>` : ""}<span class="c-nm">${nameOf(kind, o)}</span></button>`;
  }
  // 槽上的孔：实心=插着符文，空心=空孔
  function sockPips(o) {
    const nS = G.socketsOf(o); if (!nS) return "";
    const used = G.usedSockets(o);
    const free = glyphs().some(gl => { const A = G.AFFIX[gl.id], k = G.gearKind(o); return !(A.only && A.only !== k) && !o.affixes.some(a => a.id === gl.id); });
    return `<span class="c-sk">${Array.from({ length: nS }, (_, i) => `<i class="${i < used ? "on" : free ? "free" : ""}"></i>`).join("")}</span>`;
  }
  const glyphs = () => S().glyphs || [];
  const findGlyph = u => glyphs().find(x => x.uid === u) || null;
  const slotLab = a => { const sl = G.AFFIX[a.id].slot, k = sl === "pair" ? "pair" : sl === "do" ? "do" : sl === "if" ? "if" : "mod"; return `<span class="sk sk-${k}">${k === "pair" ? t("wk_pair") : t("sock." + k)}</span>`; };
  function glyphCell(gl, op) {
    op = op || {};
    return `<button class="cell gl t${gl.t || 1}${op.sel ? " sel" : ""}" data-uid="${gl.uid}" data-k="glyph" ${op.gi != null ? `data-gi="${op.gi}"` : ""}><span class="g-rune">${t("affix_name." + gl.id).slice(-1)}</span><span class="c-lv">${tierLab(gl.t)}</span>${op.star ? `<span class="c-star">★</span>` : ""}${op.count > 1 ? `<span class="c-br">×${op.count}</span>` : ""}<span class="c-nm">${t("affix_name." + gl.id)}</span></button>`;
  }
  // 插上这块能不能凑成符文之语（只有道具能凑）
  function wordIfAdd(o, gid) {
    if (!o.affixes || G.gearKind(o) !== "item") return null;
    const ids = o.affixes.map(a => a.id).concat(gid);
    const w = (DATA.words || []).find(w => w.need.includes(gid) && w.need.every(id => ids.includes(id)));
    return w && w.id !== o.word ? w.id : null;
  }
