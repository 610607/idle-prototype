  // 本地图集。LIBM[key] = [[x,y,w,h], ...] 每帧一项
  const LIBI = new Image(); LIBI.src = LIBA;
  document.documentElement.style.setProperty("--atlas", `url(${LIBA})`);
  const LIBW = 1024, LIBH = __ATLAS_HEIGHT__;
  // 界面皮肤：从图集切出小图，挂成 CSS 变量（--ui-brick、--ic-gold 等）
  function skinVars() {
    const root = document.documentElement.style;
    for (const k of Object.keys(LIBM)) {
      if (!/^(icon\.(here|team|bag|rune|region|gear|gold|dust|glyph|lock)|chest\.3)$/.test(k)) continue;
      const [x, y, w, h] = LIBM[k][0], c = document.createElement("canvas"); c.width = w; c.height = h;
      c.getContext("2d").drawImage(LIBI, x, y, w, h, 0, 0, w, h);
      root.setProperty("--" + k.replace(/\./g, "-"), `url(${c.toDataURL()})`);
    }
  }
  LIBI.onload = () => { skinVars(); dirty = true; };
  const ART2LIB = { upgrade: "icon.dust", "boss-seal": "icon.boss" };
  for (const [list, pre] of [[DATA.items, "item."], [DATA.mobs, "mob."], [DATA.bosses, "boss."], [DATA.skills, "icon.skill."]]) for (const x of list || []) if (x.art) ART2LIB[x.art] = pre + x.id;
  function libKey(key) {
    if (LIBM[key]) return key;
    if (ART2LIB[key]) return ART2LIB[key];
    return null;
  }
  function artStyle(key, px, maxSc) {
    if (key?.startsWith("party-")) return dolls.style(key, px);
    const k = libKey(key); if (!k) return "";
    const [x, y, w, h] = LIBM[k][0];
    // 整数倍：最多 2 倍，放不下才缩小，格子里像素点一样大
    const fit = px / Math.max(w, h), sc = fit >= 1 ? Math.min(maxSc || 2, Math.floor(fit)) : fit;
    const dw = w * sc, dh = h * sc, mx = (px - dw) / 2, my = (px - dh) / 2;
    // 元素缩到图块大小、用外边距居中，免得露出图集里相邻的图
    return `width:${dw}px;height:${dh}px;margin:${my}px ${mx}px;background-image:var(--atlas);background-size:${LIBW * sc}px ${LIBH * sc}px;background-position:${-x * sc}px ${-y * sc}px;`;
  }
  const icon = (key, cls) => { const px = cls === "xs" ? 16 : cls === "sm" ? 20 : 32; return `<div class="art-icon ${cls || ""}" data-k="${key}" data-px="${px}" style="${artStyle(key, px)}"></div>`; };
  // 形态和觉醒换造型：有图用新图，没有退回本相
  const mobKey = m => { const o = G.ownMob(m) || m, f = G.formOf(o), k = f && `mob.${o.id}.${f.id}`; return k && LIBM[k] ? k : "mob." + o.id; };
  const bossKey = b => { const a = G.awOf(b), k = a && `boss.${b.id}.aw${a.lv}`; return k && LIBM[k] ? k : "boss." + b.id; };
  // 画一帧：x 是脚底中点，y 是脚底；sc 是放大倍数；flip 左右翻
  function drawLib(c, key, fr, x, y, sc, flip, alpha) {
    const f = LIBM[key]; if (!f || !LIBI.complete) return;
    const [sx, sy, w, h] = f[((fr % f.length) + f.length) % f.length];
    const dw = w * sc, dh = h * sc;
    c.imageSmoothingEnabled = false;
    if (alpha != null) c.globalAlpha = Math.max(0, alpha);
    if (flip) { c.save(); c.translate(Math.round(x), 0); c.scale(-1, 1); c.drawImage(LIBI, sx, sy, w, h, -Math.round(dw / 2), Math.round(y - dh), dw, dh); c.restore(); }
    else c.drawImage(LIBI, sx, sy, w, h, Math.round(x - dw / 2), Math.round(y - dh), dw, dh);
    c.globalAlpha = 1;
  }
  const libH = (key, sc) => (LIBM[key] ? LIBM[key][0][3] * sc : 0);
