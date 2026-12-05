// 网页巡检的页内部分（docs/web-audit.md）。run.mjs 用 addInitScript 把它装进每个页面，
// 在每个画面上调用 window.__audit.scan()：看得清（对比度）、点得到（遮挡）、没被裁、层级、
// 同一概念同一元件。棋盘点格和弹层的规矩要真点，由 run.mjs 驱动，这里只给读数的帮手。
// 这里的规则都是通用的：不认识具体页面，只看样式、几何和 data-* 标记。
(() => {
  const VW = () => window.innerWidth;
  const VH = () => window.innerHeight;

  // ---------------------------------------------------------------- 颜色
  const parseColor = (s) => {
    const m = /rgba?\(([^)]+)\)/.exec(s || '');
    if (!m) return null;
    const p = m[1].split(/[\s,/]+/).filter(Boolean).map(Number);
    return { r: p[0], g: p[1], b: p[2], a: p.length > 3 ? p[3] : 1 };
  };
  const over = (top, base) => ({
    r: top.r * top.a + base.r * (1 - top.a),
    g: top.g * top.a + base.g * (1 - top.a),
    b: top.b * top.a + base.b * (1 - top.a),
    a: 1,
  });
  const lum = (c) => {
    const f = (v) => {
      v /= 255;
      return v <= 0.03928 ? v / 12.92 : Math.pow((v + 0.055) / 1.055, 2.4);
    };
    return 0.2126 * f(c.r) + 0.7152 * f(c.g) + 0.0722 * f(c.b);
  };
  const ratio = (a, b) => {
    const [x, y] = [lum(a), lum(b)];
    return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05);
  };
  const hex = (c) => '#' + [c.r, c.g, c.b].map((v) => Math.round(v).toString(16).padStart(2, '0')).join('');

  // ---------------------------------------------------------------- 元素
  /** 给人看的位置：最近三层带 class 的祖先，像 `.card > h3.small`。 */
  const where = (el) => {
    const parts = [];
    for (let e = el; e && e !== document.body && parts.length < 3; e = e.parentElement) {
      const cls = typeof e.className === 'string' ? e.className : e.getAttribute?.('class') || '';
      const c = cls
        .split(/\s+/)
        .filter((x) => x && !/^(on|open|fresh|has|folded|pulse|veiled|dragging|lv-\d|p9-seal|p9-bone|res-off)$/.test(x))
        .slice(0, 3);
      if (c.length || parts.length === 0) parts.unshift(e.tagName.toLowerCase() + c.map((x) => '.' + x).join(''));
    }
    return parts.join(' > ');
  };
  const layerOf = (el) => el?.closest?.('[data-layer]');
  const RANK = { bar: 1, hint: 2, popover: 3, modal: 4 };
  /** 调试用的界面（调试局标签、调试按钮和面板）：玩家看不到，不查，也不算挡住别人。 */
  const DEBUG = '[data-audit=debug]';
  const shown = (el) => {
    if (!el.checkVisibility) return true;
    return el.checkVisibility({ opacityProperty: true, visibilityProperty: true, contentVisibilityAuto: true });
  };
  const textOf = (el) => (el.innerText || el.textContent || el.getAttribute?.('aria-label') || '').trim().replace(/\s+/g, ' ').slice(0, 40);
  const opacityChain = (el) => {
    let o = 1;
    for (let e = el; e && e.nodeType === 1; e = e.parentElement) o *= Number(getComputedStyle(e).opacity);
    return o;
  };
  const pointerNone = (el) => getComputedStyle(el).pointerEvents === 'none';
  const related = (a, b) => a && b && (a === b || a.contains(b) || b.contains(a));
  /** 在视口里、没被可滚动的祖先藏到看不见的地方的那一块（没有就 null）。 */
  const visiblePart = (el, rect = el.getBoundingClientRect()) => {
    let [l, t, r, b] = [rect.left, rect.top, rect.right, rect.bottom];
    for (let e = el.parentElement; e && e !== document.documentElement; e = e.parentElement) {
      const s = getComputedStyle(e);
      if (s.overflowX !== 'visible' || s.overflowY !== 'visible') {
        // 裁在内边距框上（边框、九宫格的框不显示里面的东西）
        const box = e.getBoundingClientRect();
        const q = { left: box.left + e.clientLeft, top: box.top + e.clientTop, right: box.left + e.clientLeft + e.clientWidth, bottom: box.top + e.clientTop + e.clientHeight };
        if (s.overflowX !== 'visible') [l, r] = [Math.max(l, q.left), Math.min(r, q.right)];
        if (s.overflowY !== 'visible') [t, b] = [Math.max(t, q.top), Math.min(b, q.bottom)];
      }
      if (s.position === 'fixed') break;
    }
    [l, t, r, b] = [Math.max(l, 0), Math.max(t, 0), Math.min(r, VW()), Math.min(b, VH())];
    return r - l >= 2 && b - t >= 2 ? { l, t, r, b, x: (l + r) / 2, y: (t + b) / 2 } : null;
  };
  /** 它在一个用省略号截断的容器里（`text-overflow: ellipsis`，横向不溢出）。 */
  const ellipsized = (el) => {
    for (let e = el.parentElement; e && e !== document.documentElement; e = e.parentElement) {
      const s = getComputedStyle(e);
      if (s.textOverflow === 'ellipsis' && s.overflowX !== 'visible') return true;
    }
    return false;
  };
  /** 在这一点上画了东西（底色、底图、九宫格、图片、svg、自己的字）。透明的大容器不算。 */
  const paints = (e, x, y) => {
    if (e === document.documentElement || e === document.body || e.closest(DEBUG)) return false;
    if (e instanceof SVGElement) return true;
    const tag = e.tagName;
    if (tag === 'IMG' || tag === 'CANVAS' || tag === 'VIDEO' || tag === 'INPUT' || tag === 'SELECT' || tag === 'TEXTAREA') return true;
    const s = getComputedStyle(e);
    if (Number(s.opacity) < 0.05) return false;
    const bg = parseColor(s.backgroundColor);
    if ((bg && bg.a > 0.05) || s.backgroundImage !== 'none' || (s.borderImageSource && s.borderImageSource !== 'none')) return true;
    for (const n of e.childNodes) {
      if (n.nodeType !== 3 || !n.textContent.trim()) continue;
      const rg = document.createRange();
      rg.selectNodeContents(n);
      for (const q of rg.getClientRects()) if (x >= q.left && x <= q.right && y >= q.top && y <= q.bottom) return true;
    }
    return false;
  };
  let forced = null;
  const forcePointer = (on) => {
    if (on && !forced) {
      forced = document.createElement('style');
      forced.textContent = '*, *::before, *::after { pointer-events: auto !important; }';
      document.head.appendChild(forced);
    } else if (!on && forced) {
      forced.remove();
      forced = null;
    }
  };
  /** 这一点上最上面那个画了东西的元素（不管 pointer-events）。要先 forcePointer(true)。 */
  const topPainter = (x, y, skip, stack = document.elementsFromPoint(x, y)) => {
    for (const e of stack) {
      if (skip && skip(e)) continue;
      if (paints(e, x, y)) return e;
    }
    return null;
  };
  /** 盖满几乎整个视口的固定层：遮罩（模态框的底、弹层的透明底）。 */
  const isBackdrop = (e) => {
    const s = getComputedStyle(e);
    if (s.position !== 'fixed' && s.position !== 'absolute') return false;
    const r = e.getBoundingClientRect();
    return r.width >= VW() * 0.9 && r.height >= VH() * 0.9 && !e.querySelector('button, [role=button]') ;
  };

  // ---------------------------------------------------------------- 文字节点
  const textNodes = () => {
    const out = [];
    const w = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT, {
      acceptNode: (n) => {
        if (!n.textContent.trim()) return NodeFilter.FILTER_REJECT;
        const p = n.parentElement;
        if (!p || p.closest('script, style, noscript, title, svg text, ' + DEBUG)) return NodeFilter.FILTER_REJECT;
        return NodeFilter.FILTER_ACCEPT;
      },
    });
    for (let n = w.nextNode(); n; n = w.nextNode()) {
      const el = n.parentElement;
      if (!shown(el)) continue;
      const rg = document.createRange();
      rg.selectNodeContents(n);
      const rects = [...rg.getClientRects()].filter((q) => q.width > 0.5 && q.height > 0.5);
      if (!rects.length) continue;
      const box = rects.reduce((a, q) => ({ left: Math.min(a.left, q.left), top: Math.min(a.top, q.top), right: Math.max(a.right, q.right), bottom: Math.max(a.bottom, q.bottom) }), { left: 1e9, top: 1e9, right: -1e9, bottom: -1e9 });
      out.push({ node: n, el, rects, box, text: n.textContent.trim().replace(/\s+/g, ' ') });
    }
    return out;
  };
  /** 文字在上面、没被别的东西盖住（盖住的字不考它的对比度）。 */
  const onTop = (t) => {
    const r = t.rects[0];
    const [x, y] = [(r.left + r.right) / 2, (r.top + r.bottom) / 2];
    if (x < 0 || y < 0 || x >= VW() || y >= VH()) return false;
    // 压在调试界面下面的字：截图取的底色是调试键的，不考。
    // 同一点的元素栈只取一次：调试界面的判断和“最上面画了东西的”都用它。
    const stack = document.elementsFromPoint(x, y);
    if (stack[0]?.closest(DEBUG)) return false;
    const top = topPainter(x, y, undefined, stack);
    return !top || related(top, t.el) || t.el.contains(top) || top.contains(t.el);
  };

  // ---------------------------------------------------------------- 截图取色
  let shot = null; // { data, w, h }
  async function loadShot(url) {
    shot = null;
    if (!url) return;
    const img = new Image();
    img.src = url;
    await img.decode();
    const c = document.createElement('canvas');
    [c.width, c.height] = [img.width, img.height];
    const g = c.getContext('2d', { willReadFrequently: true });
    g.drawImage(img, 0, 0);
    shot = { data: g.getImageData(0, 0, c.width, c.height).data, w: c.width, h: c.height };
  }
  /** 一块地方最多的颜色。离字色近的像素多半是字本身，先不算；可要是整块几乎都离字色很近，
   *  那就是底色和字色本来就差不多（正是要报的），按全部像素算。 */
  const sampleBg = (box, ink) => {
    if (!shot) return null;
    const far = new Map();
    const all = new Map();
    let near = 0;
    let total = 0;
    const [x0, y0, x1, y1] = [Math.max(0, Math.floor(box.left)), Math.max(0, Math.floor(box.top)), Math.min(shot.w - 1, Math.ceil(box.right)), Math.min(shot.h - 1, Math.ceil(box.bottom))];
    for (let y = y0; y <= y1; y++)
      for (let x = x0; x <= x1; x++) {
        const k = (y * shot.w + x) * 4;
        const [r, g, b] = [shot.data[k], shot.data[k + 1], shot.data[k + 2]];
        const q = ((r >> 3) << 10) | ((g >> 3) << 5) | (b >> 3);
        total++;
        all.set(q, (all.get(q) || 0) + 1);
        if (Math.abs(r - ink.r) + Math.abs(g - ink.g) + Math.abs(b - ink.b) < 90) near++;
        else far.set(q, (far.get(q) || 0) + 1);
      }
    const counts = !far.size || near / Math.max(1, total) > 0.65 ? all : far;
    let best = null;
    let n = 0;
    for (const [q, c] of counts) if (c > n) [best, n] = [q, c];
    if (best === null) return null;
    return { r: ((best >> 10) & 31) * 8 + 4, g: ((best >> 5) & 31) * 8 + 4, b: (best & 31) * 8 + 4, a: 1 };
  };
  /** 文字的实际背景：沿祖先往上叠半透明底色，碰到不透明的就停；碰到底图、九宫格或者一路透明（浮在棋盘上），取截图。 */
  const backgroundOf = (el, box, ink) => {
    const layers = [];
    for (let e = el; e && e.nodeType === 1; e = e.parentElement) {
      const s = getComputedStyle(e);
      const bg = parseColor(s.backgroundColor);
      const img = s.backgroundImage !== 'none' || (s.borderImageSource && s.borderImageSource !== 'none');
      // 底图、九宫格画在底色上面：按截图取。
      if (img) return { color: sampleBg(box, ink), how: 'shot' };
      if (bg && bg.a > 0) layers.push(bg);
      if (bg && bg.a >= 0.99) break;
      if (s.position === 'fixed' || s.position === 'absolute') {
        // 浮层：它下面的东西不是它的祖先。
        if (!layers.some((l) => l.a >= 0.99)) return { color: sampleBg(box, ink), how: 'shot' };
      }
    }
    if (!layers.length || layers[layers.length - 1].a < 0.99) return { color: sampleBg(box, ink), how: 'shot' };
    let c = layers.pop();
    while (layers.length) c = over(layers.pop(), c);
    return { color: c, how: 'css' };
  };

  // ---------------------------------------------------------------- 1 看得清
  /** 有意整体调淡的禁用态：原生的 :disabled、aria-disabled，和网页标明的 data-inactive（倒下的单位、
   *  到不了的站、还没碰出的反应）。WCAG 也不要求停用的控件过对比度。只豁免这几个明确的标记。 */
  const INACTIVE = ':disabled, [aria-disabled=true], [data-inactive]';
  function contrast(texts, out) {
    // texts 是 scan 里已经按 onTop 筛过的（盖住的字不考），这里不再算一遍。
    for (const t of texts) {
      if (t.el.closest(INACTIVE)) continue;
      // 滚到一半、露出一截的字（在滚动区边上）不考：底色取的是边框。
      const vis = visiblePart(t.el, t.box);
      if (!vis || vis.b - vis.t < (t.box.bottom - t.box.top) * 0.9 || vis.r - vis.l < (t.box.right - t.box.left) * 0.9) continue;
      const s = getComputedStyle(t.el);
      const ink = parseColor(s.webkitTextFillColor && s.webkitTextFillColor !== s.color ? s.webkitTextFillColor : s.color);
      if (!ink) continue;
      const alpha = ink.a * opacityChain(t.el);
      if (alpha < 0.02) continue;
      const bg = backgroundOf(t.el, t.box, ink);
      if (!bg.color) continue;
      const seen = over({ ...ink, a: alpha }, bg.color);
      const cr = ratio(seen, bg.color);
      const px = parseFloat(s.fontSize);
      const bold = Number(s.fontWeight) >= 700;
      const large = px >= 24 || (px >= 18.66 && bold);
      const need = large ? 3 : 4.5;
      if (cr < need)
        out.push({
          check: 'contrast',
          where: where(t.el),
          text: t.text.slice(0, 24),
          detail: `${hex(seen)} on ${hex(bg.color)} = ${cr.toFixed(2)} (要 ${need}${bg.how === 'shot' ? '，底色取自截图' : ''})`,
          ink: hex(ink),
          bg: hex(bg.color),
          ratio: Math.round(cr * 100) / 100,
          hard: cr < 3,
          rect: t.box,
        });
    }
  }

  /** 1(b) 表面登记：字底下最近一块自己铺了底的东西，浅底的必须登记成纸（--surface: paper），暗底的
   *  登记成石（docs/design-v2-ui.md 第十三节）。登记了才拿得到配这种底的墨色：没登记的浅底就会沿用
   *  外面暗底的浅字（issue 2 那种）。九宫格看贴图（羊皮纸、骨白是浅，石、龛、朱砂是深）。 */
  const LIGHT_ART = /parchment|bone/;
  const DARK_ART = /stone|niche|seal/;
  function surfaces(texts, out) {
    const seen = new Set();
    for (const t of texts) {
      for (let e = t.el; e && e.nodeType === 1 && e !== document.documentElement; e = e.parentElement) {
        const s = getComputedStyle(e);
        const art = s.borderImageSource && s.borderImageSource !== 'none' ? s.borderImageSource : '';
        const bg = parseColor(s.backgroundColor);
        let tone = null;
        if (art) tone = LIGHT_ART.test(art) ? 'paper' : DARK_ART.test(art) ? 'stone' : null;
        else if (bg && bg.a >= 0.5) {
          const l = lum(bg);
          tone = l > 0.4 ? 'paper' : l < 0.12 ? 'stone' : null;
        } else if (s.backgroundImage === 'none') continue;
        if (seen.has(e)) break;
        seen.add(e);
        const said = s.getPropertyValue('--surface').trim();
        if (tone && said !== tone && !e.closest(DEBUG))
          out.push({ check: 'contrast', kind: 'surface', where: where(e), text: t.text.slice(0, 24), detail: `${tone === 'paper' ? '浅' : '暗'}底的东西没登记成${tone === 'paper' ? '纸' : '石'}（--surface 是 ${said || '空'}）：字会拿错墨色`, ink: 'surface', hard: true });
        break;
      }
    }
  }

  // ---------------------------------------------------------------- 2 点得到
  const CLICKABLE = 'button, a[href], [role=button], [role=tab], [role=link], [role=menuitem], input:not([type=hidden]), select, textarea, summary';
  const clickables = () => {
    const set = new Set(document.querySelectorAll(CLICKABLE));
    // 写成 div/span 却能点的（cursor: pointer），取能点的那一片最外层。
    for (const e of document.body.querySelectorAll('div, span, li, label, img')) {
      if (getComputedStyle(e).cursor === 'pointer' && !(e.parentElement && getComputedStyle(e.parentElement).cursor === 'pointer')) set.add(e);
    }
    return [...set].filter((e) => !e.closest('svg') && !e.closest('[inert]') && !e.closest(DEBUG) && shown(e) && !pointerNone(e) && !(e.parentElement && e.parentElement.closest(CLICKABLE) && e.matches('summary *')));
  };
  /** 它滚到了同一个滚动区里粘住的页头下面：往回滚就露出来，不算挡住。 */
  const underSticky = (el, by) => {
    for (let e = by; e; e = e.parentElement) {
      if (getComputedStyle(e).position === 'sticky') {
        for (let p = e.parentElement; p; p = p.parentElement) {
          const s = getComputedStyle(p);
          if (/auto|scroll/.test(s.overflowY)) return p.contains(el);
        }
        return false;
      }
      if (e.dataset?.layer) return false;
    }
    return false;
  };
  function reach(out) {
    const modalOpen = [...document.querySelectorAll('[data-layer=modal], [data-layer=popover]')].some((e) => shown(e) && e.getBoundingClientRect().width > 0);
    const list = clickables()
      .map((el) => ({ el, part: visiblePart(el) }))
      .filter((x) => x.part);
    // 真点：中心点命中的是不是它自己。
    const real = list.map(({ el, part }) => ({ el, part, hit: document.elementFromPoint(part.x, part.y) }));
    // 看得见：不管 pointer-events，最上面画了东西的是不是它。
    forcePointer(true);
    // 从上往下数：先碰到它自己（或它里面的东西）就是看得见；先碰到别处画了东西的，就是被盖住。
    const vis = real.map(({ el, part }) => {
      const stack = document.elementsFromPoint(part.x, part.y);
      // 省略号前面放不下的整块行内元素（词条元件这类 inline-flex）浏览器整个不画，这一点上根本没有它：
      // 是有意截断藏起来的（和第 3 条一样），不算被盖住。
      if (!stack.some((e) => e === el || el.contains(e)) && ellipsized(el)) return null;
      for (const e of stack) {
        if (e === el || el.contains(e)) return null;
        if (e.contains(el)) continue;
        if (paints(e, part.x, part.y)) return e;
      }
      return null;
    });
    forcePointer(false);
    const rank = (e) => RANK[layerOf(e)?.dataset.layer] ?? 0;
    const popOf = (e) => e.closest('[data-layer=popover], [data-layer=modal]');
    // 盖住它的是玩家自己打开的弹层或模态框（比它高的层）：应该的。
    const expected = (el, by) => {
      // 棋盘上的东西（敌人脚下的标签牌）被常驻控件、通知盖住：棋盘拖一下就露出来，应该的。
      if (el.closest('[data-layer=board]') && layerOf(by) && !layerOf(by).closest('[data-layer=board]')) return true;
      const p = popOf(by);
      return !!p && !p.contains(el) && rank(p) > rank(el);
    };
    real.forEach(({ el, part, hit }, k) => {
      const mine = popOf(el);
      if (hit && !related(hit, el) && !underSticky(el, hit)) {
        const back = isBackdrop(hit);
        // 模态框或弹层开着时，它下面的东西点不到是应该的（点底下的导航键另查，见“弹层的规矩”）。
        if (!(back && modalOpen && !(mine && mine.contains(hit))) && !expected(el, hit))
          out.push({ check: 'click', kind: back ? 'backdrop' : 'blocked', where: where(el), text: textOf(el), detail: `点不到：中心点落在 ${where(hit)}${back ? '（透明遮罩）' : ''}`, by: where(hit), rect: part });
        return;
      }
      const v = vis[k];
      if (v && !related(v, el) && !(modalOpen && isBackdrop(v)) && !expected(el, v) && !underSticky(el, v)) {
        out.push({ check: 'click', kind: 'covered', where: where(el), text: textOf(el), detail: `被盖住：${where(v)} 画在它上面${pointerNone(v) || (layerOf(v) && pointerNone(layerOf(v))) ? '（点得穿，但看不见）' : ''}`, by: where(v), rect: part });
      }
    });
    return list.length;
  }

  // ---------------------------------------------------------------- 9 主操作在首屏
  /** 当前面板的主操作（data-primary：底栏右下的红色主按钮）不滚动就完整看得见、点得到：在屏幕里、
   *  没被滚动区裁掉、中心点真点中它、上面没有别的东西画着。 */
  function primary(out) {
    for (const el of document.querySelectorAll('[data-primary]')) {
      if (!shown(el) || el.closest(DEBUG)) continue;
      const r = el.getBoundingClientRect();
      if (r.width < 1 || r.height < 1) continue;
      const base = { check: 'primary', where: where(el), text: textOf(el) };
      if (r.left < -1 || r.top < -1 || r.right > VW() + 1 || r.bottom > VH() + 1) {
        out.push({ ...base, kind: 'offscreen', detail: '主操作有一部分在屏幕外，要滚动才点得到' });
        continue;
      }
      const v = visiblePart(el, r);
      if (!v || (v.r - v.l) * (v.b - v.t) < r.width * r.height * 0.95) {
        out.push({ ...base, kind: 'clipped', detail: '主操作被滚动区裁掉了一截，要滚动才点得到' });
        continue;
      }
      const [x, y] = [(r.left + r.right) / 2, (r.top + r.bottom) / 2];
      const hit = document.elementFromPoint(x, y);
      forcePointer(true);
      const top = topPainter(x, y);
      forcePointer(false);
      if (!related(hit, el) || (top && !related(top, el)))
        out.push({ ...base, kind: 'covered', detail: `主操作被 ${where(related(hit, el) ? top : hit)} 挡住`, by: where(related(hit, el) ? top : hit) });
    }
  }

  // ---------------------------------------------------------------- 3 没被裁
  function clip(texts, out) {
    const de = document.documentElement;
    if (de.scrollWidth > VW() + 1) out.push({ check: 'clip', kind: 'page-x', where: 'html', text: '', detail: `页面能横向滚动：内容宽 ${de.scrollWidth}，视口 ${VW()}` });
    const docScrollY = de.scrollHeight > VH() + 1 && getComputedStyle(de).overflowY !== 'hidden' && getComputedStyle(document.body).overflowY !== 'hidden';
    const seen = new Set();
    for (const t of texts) {
      const b = t.box;
      let [ax, ay] = [true, true]; // 这条轴上还没碰到能滚动的祖先
      let fixed = false;
      for (let e = t.el; e && e !== de; e = e.parentElement) {
        const s = getComputedStyle(e);
        if (s.position === 'fixed') fixed = true;
        if (e !== t.el || true) {
          const clamp = !!(s.webkitLineClamp && s.webkitLineClamp !== 'none');
          const intended = s.textOverflow === 'ellipsis' || clamp;
          const q = e.getBoundingClientRect();
          const cut = [];
          if (ax && (s.overflowX === 'hidden' || s.overflowX === 'clip') && !intended) {
            if (b.left < q.left - 1) cut.push('左');
            if (b.right > q.right + 1) cut.push('右');
          }
          // 省略号只管横向：单行省略的字被自己的盒子从上下裁掉（盒子被挤矮了）照样算裁。字框比行高
          // 本来就高一点，所以这一种要露出去四分之一个字高才算。行数截断才是有意的纵向截断。
          if (ay && (s.overflowY === 'hidden' || s.overflowY === 'clip') && !clamp) {
            const slack = intended ? Math.max(2, (b.bottom - b.top) / 4) : 1;
            if (b.top < q.top - slack) cut.push('上');
            if (b.bottom > q.bottom + slack) cut.push('下');
          }
          if (cut.length && q.width > 0 && q.height > 0) {
            // 整个在容器外面（藏起来的东西）不算裁：只报露了一半的。
            const outside = b.right <= q.left || b.left >= q.right || b.bottom <= q.top || b.top >= q.bottom;
            const k = where(e) + '|' + where(t.el) + '|' + t.text;
            if (!outside && !seen.has(k)) {
              seen.add(k);
              ax = ay = false; // 已经报了被容器裁，不再报伸出屏幕
              out.push({ check: 'clip', kind: 'cut', where: where(t.el), text: t.text.slice(0, 24), detail: `字被 ${where(e)} 裁掉（${cut.join('')}边）`, by: where(e), rect: b });
            }
            break;
          }
          if (/auto|scroll/.test(s.overflowX)) ax = false;
          if (/auto|scroll/.test(s.overflowY)) ay = false;
          // 有意截断（省略号、行数截断）的元素已经把多出来的字藏起来了：外面的容器和屏幕边裁到的
          // 只是这些藏起来的字，不再往外查这条轴。
          if (intended && s.overflowX !== 'visible') ax = false;
          if (intended && s.webkitLineClamp && s.webkitLineClamp !== 'none') ay = false;
        }
      }
      // 视口外：固定定位的或页面不滚动时，伸出视口的字看不到。
      if ((fixed || !docScrollY) && (ax || ay)) {
        const cut = [];
        if (ax && (b.left < -1 || b.right > VW() + 1)) cut.push(b.left < -1 ? '左' : '右');
        if (ay && (b.bottom > VH() + 1 || b.top < -1)) cut.push(b.top < -1 ? '上' : '下');
        const outside = b.right <= 0 || b.left >= VW() || b.bottom <= 0 || b.top >= VH();
        if (cut.length && !outside) out.push({ check: 'clip', kind: 'viewport', where: where(t.el), text: t.text.slice(0, 24), detail: `字伸出屏幕（${cut.join('')}边），又滚不过去`, by: 'viewport', rect: b });
      }
    }
  }

  // ---------------------------------------------------------------- 5 层级
  function layers(texts, out) {
    const ls = [...document.querySelectorAll('[data-layer]')].filter((e) => shown(e) && RANK[e.dataset.layer] && !e.closest(DEBUG));
    const boxes = ls.map((e) => {
      // 模态框量它的对话框，不量遮罩（遮罩本来就盖满屏）。
      const d = e.dataset.layer === 'modal' ? e.querySelector('[role=dialog]') || e.firstElementChild || e : e;
      return { e, d, r: d.getBoundingClientRect(), rank: RANK[e.dataset.layer] };
    }).filter((x) => x.r.width > 0 && x.r.height > 0);
    forcePointer(true);
    const seen = new Set();
    for (let i = 0; i < boxes.length; i++)
      for (let j = 0; j < boxes.length; j++) {
        const [a, b] = [boxes[i], boxes[j]]; // a 该在下面
        if (a.rank >= b.rank || a.e.contains(b.e) || b.e.contains(a.e)) continue;
        const [l, t, r, bt] = [Math.max(a.r.left, b.r.left, 0), Math.max(a.r.top, b.r.top, 0), Math.min(a.r.right, b.r.right, VW()), Math.min(a.r.bottom, b.r.bottom, VH())];
        if (r - l < 2 || bt - t < 2) continue;
        for (let gx = 1; gx <= 3; gx++)
          for (let gy = 1; gy <= 3; gy++) {
            const [x, y] = [l + ((r - l) * gx) / 4, t + ((bt - t) * gy) / 4];
            const p = topPainter(x, y);
            if (!p || !a.e.contains(p)) continue;
            // 低的那层画在上面：高的那层在这一点下面也画了东西才算越级。
            const below = document.elementsFromPoint(x, y).some((e) => b.d.contains(e) && paints(e, x, y));
            if (!below && !(b.rank === 4)) continue;
            const k = where(a.e) + '>' + where(b.e);
            if (seen.has(k)) continue;
            seen.add(k);
            out.push({ check: 'layer', kind: 'order', where: where(p), text: textOf(p), detail: `${a.e.dataset.layer}「${where(a.e)}」盖在 ${b.e.dataset.layer}「${where(b.e)}」上面`, by: where(b.e) });
          }
      }
    // 模态框开着：它的对话框上面不该有别的东西（没标层的也算）。
    for (const m of boxes.filter((x) => x.rank === 4)) {
      const { l, t, r, b } = { l: Math.max(0, m.r.left), t: Math.max(0, m.r.top), r: Math.min(VW(), m.r.right), b: Math.min(VH(), m.r.bottom) };
      const hits = new Map();
      for (let gx = 0; gx <= 6; gx++)
        for (let gy = 0; gy <= 6; gy++) {
          const [x, y] = [l + 2 + ((r - l - 4) * gx) / 6, t + 2 + ((b - t - 4) * gy) / 6];
          const p = topPainter(x, y);
          if (p && !m.e.contains(p)) hits.set(where(p), p);
        }
      for (const [w, p] of hits) out.push({ check: 'layer', kind: 'over-modal', where: w, text: textOf(p), detail: `「${w}」画在模态框「${where(m.d)}」上面` });
    }
    forcePointer(false);
    // 模态框开着：遮罩下面又看得到一份它的内容（同一组件渲染了两份）。
    for (const m of boxes.filter((x) => x.rank === 4)) {
      const mine = new Set(texts.filter((t) => m.e.contains(t.el) && t.text.length >= 6).map((t) => t.text));
      const twice = new Set(texts.filter((t) => !m.e.contains(t.el) && mine.has(t.text) && t.box.bottom > 0 && t.box.top < VH() && t.box.right > 0 && t.box.left < VW()).map((t) => t.text));
      if (twice.size >= 3) out.push({ check: 'layer', kind: 'ghost', where: where(m.d), text: [...twice][0].slice(0, 24), detail: `模态框的 ${twice.size} 行字在遮罩下面又出现一遍（重影）：${[...twice].slice(0, 3).join(' / ').slice(0, 60)}` });
    }
  }

  // ---------------------------------------------------------------- 8 同一概念同一元件
  let names = null;
  async function nameTable() {
    const h = window.__idle;
    if (!h) return [];
    const res = await import('/src/resources.ts').catch(() => null);
    const v = h.view();
    const g = h.game.glossary();
    const out = [];
    const add = (kind, id, name) => {
      if (name && name.length >= 2 && !/^[\d\s]+$/.test(name)) out.push({ kind, id, name });
    };
    for (const x of g.terms) if (['tag', 'reaction', 'facility', 'kin'].includes(x.kind)) add(x.kind, x.id, x.name);
    const r = v.research;
    for (const d of [...(r?.held ?? []), ...(r?.offers ?? []), ...(r?.archive ?? []), ...(r?.library ?? [])]) add('doctrine', d.ref.term, d.ref.name);
    if (res) for (const k of res.resKeys()) add('resource', 'res.' + k, res.resName(k));
    for (const o of v.operatives ?? []) add('operative', o.ref.term, o.ref.name);
    // 长的先认（“锈蚀巡逻机傀”先于“巡逻”）。
    const seen = new Set();
    names = out.filter((x) => (seen.has(x.kind + x.name) ? false : seen.add(x.kind + x.name))).sort((a, b) => b.name.length - a.name.length);
    return names;
  }
  /** 元件的样子：有没有图标、色块、名字。 */
  const look = (e) => {
    const icon = !!e.querySelector('svg, img, .icon, .chip-ico, i');
    const name = !!(e.innerText || '').trim();
    // 词条外面包了一层（Term 包着牌子）：看里面那块牌子。
    const chip = e.matches('.chip') ? e : e.querySelector('.chip') || e;
    const cls = (typeof chip.className === 'string' ? chip.className : '').split(/\s+/).filter((c) => /^(chip|term|ref-chip|tile-chip|dist-chip|tag|kin-chip|doc-chip|rx-chip|compact|dot|plain|off|unseen|second|bad)$/.test(c)).sort().join('.');
    return `${cls || e.tagName.toLowerCase()}${icon ? '+图标' : ''}${name ? '+名字' : '（没有名字）'}`;
  };
  function terms(texts, out, looks) {
    for (const e of document.querySelectorAll('[data-term]')) {
      if (!shown(e) || !visiblePart(e)) continue;
      const id = e.dataset.term;
      const kind = id.split('.')[0];
      looks.push({ kind, id, look: look(e), where: where(e.parentElement || e) });
    }
    if (!names) return;
    const seen = new Set();
    for (const t of texts) {
      // 豁免：已经是词条元件本身、词条卡弹窗内、输入框、调试面板、明确标为普通动词而非同名概念的按钮（如队员防误退的“锁定”按钮），
      // 以及详情页页头写着这一页自己的名字（已经在它自己的详情页里，点标题无处可跳）。
      if (t.el.closest('[data-term], .term-card, input, textarea, .debug-panel, [data-audit-skip]')) continue;
      if (t.box.bottom < 0 || t.box.top > VH()) continue;
      const selfPage = t.el.closest('.page[data-self-term]');
      const selfTerm = selfPage && t.el.closest('.page-head h2, .op-hero-name') ? selfPage.dataset.selfTerm : null;
      let s = t.text;
      for (const n of names) {
        if (selfTerm && n.id === selfTerm) continue;
        if (!s.includes(n.name)) continue;
        s = s.split(n.name).join('\u0000');
        const k = n.kind + '|' + n.name + '|' + where(t.el);
        if (seen.has(k)) continue;
        seen.add(k);
        out.push({ check: 'term', kind: 'bare', where: where(t.el), text: t.text.slice(0, 24), detail: `${n.kind}「${n.name}」是裸文字，不是词条元件`, term: n.kind, name: n.name });
      }
    }
  }

  // ---------------------------------------------------------------- 4(b) 棋子底座不越出本格菱形
  const spriteMasks = new Map();
  async function spriteMask(url) {
    if (spriteMasks.has(url)) return spriteMasks.get(url);
    const img = new Image();
    img.src = url;
    await img.decode().catch(() => null);
    if (!img.width || !img.height) {
      spriteMasks.set(url, null);
      return null;
    }
    const c = document.createElement('canvas');
    [c.width, c.height] = [img.width, img.height];
    const g = c.getContext('2d');
    g.drawImage(img, 0, 0);
    const d = g.getImageData(0, 0, img.width, img.height).data;
    const alpha = new Uint8Array(img.width * img.height);
    const rows = new Int16Array(img.height * 2).fill(-1);
    for (let y = 0; y < img.height; y++) {
      let [lo, hi] = [-1, -1];
      for (let x = 0; x < img.width; x++) {
        const k = y * img.width + x;
        if (d[k * 4 + 3] > 40) {
          alpha[k] = 1;
          if (lo < 0) lo = x;
          hi = x;
        }
      }
      rows[y * 2] = lo;
      rows[y * 2 + 1] = hi;
    }
    const res = { w: img.width, h: img.height, alpha, rows };
    spriteMasks.set(url, res);
    return res;
  }

  let lastCleanBoard = '';
  /** 棋盘上每颗棋子（建筑、敌人、标记、小队标记）：底座（y >= cy - 2）不越出 64×32 本格菱形，横向也不越出 ±32。 */
  async function pieceFootprints(out) {
    const svg = document.querySelector('svg.board');
    if (!svg || !shown(svg) || !svg.getClientRects().length) return;
    const pieces = svg.querySelectorAll('g[data-piece], g[data-piece-seat]');
    const rects = svg.querySelectorAll('g[data-piece] rect, g[data-piece-seat] rect');
    const imgs = svg.querySelectorAll('g[data-piece] image, g[data-piece-seat] image');
    const stamp = `${svg.dataset.selected || ''}:${pieces.length}:${rects.length}:${imgs.length}`;
    if (stamp === lastCleanBoard) return;
    const startLen = out.length;
    const SX = 32;
    const LIMIT = SX + 0.5;
    const seats = new Map();
    for (const tg of svg.querySelectorAll('g[data-tile]')) {
      if (tg.dataset.seat) seats.set(tg.dataset.tile, tg);
    }
    const items = [];
    for (const g of pieces) {
      if (g.dataset.piece !== undefined) {
        const tg = seats.get(g.dataset.piece);
        if (!tg) continue;
        const [cx, cy] = tg.dataset.seat.split(',').map(Number);
        items.push({ g, cx, cy, label: tg.dataset.label || g.dataset.piece });
      } else if (g.dataset.pieceSeat) {
        const [cx, cy] = g.dataset.pieceSeat.split(',').map(Number);
        items.push({ g, cx, cy, label: g.dataset.pieceLabel || 'piece' });
      }
    }
    for (const { g, cx, cy, label } of items) {
      const tr = /translate\(\s*([+-]?[\d.]+)(?:[\s,]+([+-]?[\d.]+))?/.exec(g.getAttribute('transform') || '');
      const [tx, ty] = tr ? [Number(tr[1]), Number(tr[2] || 0)] : [0, 0];
      let worstD = 0;
      let worstX = 0;
      const checkBox = (bx, by, bw, bh) => {
        if (!(bw > 0 && bh > 0)) return;
        worstX = Math.max(worstX, Math.abs(bx - cx), Math.abs(bx + bw - cx));
        if (by + bh <= cy - 2) return;
        const y0 = Math.max(by, cy - 2);
        for (const mx of [bx, bx + bw]) {
          for (const my of [y0, by + bh]) {
            worstD = Math.max(worstD, Math.abs(mx - cx) + 2 * Math.abs(my - cy));
          }
        }
      };
      for (const im of g.querySelectorAll('image')) {
        const href = im.href?.baseVal || im.getAttribute('href');
        if (!href) continue;
        const mask = await spriteMask(href);
        if (!mask) continue;
        const [ix, iy, iw, ih] = [
          Number(im.getAttribute('x')) + tx,
          Number(im.getAttribute('y')) + ty,
          Number(im.getAttribute('width')),
          Number(im.getAttribute('height')),
        ];
        if (!(iw > 0 && ih > 0)) continue;
        for (let sy = 0; sy < ih; sy++) {
          const py = Math.floor((sy * mask.h) / ih);
          const lo = mask.rows[py * 2];
          if (lo < 0) continue;
          const hi = mask.rows[py * 2 + 1];
          const sx0 = Math.ceil((lo * iw) / mask.w);
          const sx1 = Math.min(iw - 1, Math.floor(((hi + 1) * iw - 1) / mask.w));
          const my = iy + sy + 0.5;
          const adx = Math.max(Math.abs(ix + sx0 + 0.5 - cx), Math.abs(ix + sx1 + 0.5 - cx));
          if (adx > worstX) worstX = adx;
          if (my >= cy - 2) {
            const d = adx + 2 * Math.abs(my - cy);
            if (d > worstD) worstD = d;
          }
        }
      }
      for (const r of g.querySelectorAll('rect')) {
        if (r.closest('.fx-pips') || r.closest('svg:not(.board)')) continue;
        const sw = Number(r.getAttribute('stroke-width') || 0) / 2;
        const rx = Number(r.getAttribute('x')) + tx - sw;
        const ry = Number(r.getAttribute('y')) + ty - sw;
        const rw = Number(r.getAttribute('width') || parseFloat(r.style.width) || 0) + sw * 2;
        const rh = Number(r.getAttribute('height') || 0) + sw * 2;
        checkBox(rx, ry, rw, rh);
      }
      for (const s of g.querySelectorAll('svg')) {
        if (s.closest('.fx-pips')) continue;
        checkBox(
          Number(s.getAttribute('x')) + tx,
          Number(s.getAttribute('y')) + ty,
          Number(s.getAttribute('width') || 0),
          Number(s.getAttribute('height') || 0),
        );
      }
      if (worstD > LIMIT || worstX > LIMIT) {
        out.push({
          check: 'board',
          kind: 'footprint',
          where: `footprint:${label}`,
          text: String(label),
          detail:
            worstD > LIMIT
              ? `棋子「${label}」底座越出本格菱形（|dx|+2|dy| = ${worstD.toFixed(1)} > ${SX}）`
              : `棋子「${label}」横向越出本格宽度（|dx| = ${worstX.toFixed(1)} > ${SX}）`,
        });
      }
    }
    if (out.length === startLen) lastCleanBoard = stamp;
  }

  function chipSpec(out) {
    const report = (el, kind, detail) =>
      out.push({ check: 'chip-spec', kind, where: where(el), text: el.textContent.trim().slice(0, 24), detail });
    for (const el of document.querySelectorAll('.chip:is(.tag, .rx-chip, .ref-chip, .tile-chip):not(.dot)')) {
      if (!el.offsetHeight) continue;
      const compact = el.matches('.compact, .route-pass .rx-chip, .foe-plate .tag');
      const height = compact ? 22 : 24;
      if (el.offsetHeight !== height) report(el, 'height', `牌高 ${el.offsetHeight}px，应为 ${height}px`);
    }
    const adjacentText = (el, side) => {
      let node = el[side];
      while (node && (node.nodeType === Node.COMMENT_NODE || node.textContent === '')) node = node[side];
      return node?.nodeType === Node.TEXT_NODE ? node.textContent : '';
    };
    const proseRows = new Map();
    for (const el of document.querySelectorAll('.prose-ref > .chip')) {
      if (!el.offsetHeight) continue;
      // 开括号和牌包在不换行的 .prose-keep 里时，段落是它外面那层。
      const flow = (el.parentElement.closest('.prose-keep') ?? el.parentElement).parentElement;
      if (!proseRows.has(flow)) proseRows.set(flow, []);
      proseRows.get(flow).push(el);
      const prev = adjacentText(el.parentElement, 'previousSibling');
      const next = adjacentText(el.parentElement, 'nextSibling');
      const style = getComputedStyle(el);
      if (style.fontSize !== getComputedStyle(flow).fontSize)
        report(el, 'font-size', '正文牌应与所在段落字号一致');
      if (/[\p{Ps}\p{Pi}]$/u.test(prev) && parseFloat(style.marginInlineStart) !== 2)
        report(el, 'punctuation', '左括号与正文牌之间应为 2px');
      if (/^[。，、；：！？\p{Pe}\p{Pf}]/u.test(next) && parseFloat(style.marginInlineEnd) !== 2)
        report(el, 'punctuation', '正文牌与后面的标点之间应为 2px');
    }
    const structured = '.chip-row, .cost, .tag-io, .defend-line, .defend-gives, .passed-line, .pass-item';
    for (const flow of document.querySelectorAll(structured + ', .build-option-copy, .muster, .route-pass, .squad-tags')) {
      const chips = [...flow.querySelectorAll('.chip:not(.dot)')];
      proseRows.set(flow, chips);
      for (const el of flow.querySelectorAll('.chip:not(.dot), .chip .num, .small, .tiny, .build-option-desc, .tag-group-name, :scope.cost > :not(.chip)')) {
        if (el.getClientRects().length && getComputedStyle(el).fontSize !== '12px')
          report(el, 'font-size', '结构化行的牌、正文与说明词应统一为 12px');
      }
    }
    for (const [flow, chips] of proseRows) {
      const boxes = chips.map((el) => el.getBoundingClientRect()).filter((box) => box.height && box.width);
      const center = (box) => (box.top + box.bottom) / 2;
      boxes.sort((a, b) => center(a) - center(b));
      let row;
      for (const box of boxes) {
        if (!row || center(box) - row.center > 2) {
          if (row && box.top - row.bottom < 7.9) {
            report(flow, 'line-gap', '相邻行的牌边框之间应至少留 8px');
            break;
          }
          row = { center: center(box), bottom: box.bottom };
        } else {
          row.bottom = Math.max(row.bottom, box.bottom);
        }
      }
    }
    for (const row of document.querySelectorAll(`.tile-actionbar .bar-title, ${structured}`)) {
      const items = [...row.children].filter((el) => el.getClientRects().length);
      let prev;
      for (const el of items) {
        const rect = el.getBoundingClientRect();
        if (prev && rect.top < prev.bottom && rect.bottom > prev.top && rect.left >= prev.right && Math.abs((prev.top + prev.bottom) - (rect.top + rect.bottom)) > 1) {
          report(row, 'center', '同一行的元件盒子中线未对齐');
          break;
        }
        prev = rect;
      }
    }
  }

  // ---------------------------------------------------------------- 入口
  window.__audit = {
    where,
    /** 等一轮宏任务（不靠计时器：巡检把钟换成了假的）。React 的提交也排在这样的消息上。 */
    tick: () =>
      new Promise((r) => {
        const c = new MessageChannel();
        c.port1.onmessage = () => r();
        c.port2.postMessage(0);
      }),
    async scan(opts = {}) {
      await loadShot(opts.shot);
      if (opts.terms && !names) await nameTable().catch(() => null);
      const out = [];
      const looks = [];
      const texts = textNodes();
      forcePointer(true);
      const topTexts = texts.filter(onTop);
      contrast(topTexts, out);
      surfaces(topTexts, out);
      forcePointer(false);
      const n = reach(out);
      clip(texts, out);
      layers(texts, out);
      primary(out);
      await pieceFootprints(out);
      chipSpec(out);
      if (opts.terms) terms(topTexts, out, looks);
      shot = null;
      return { findings: out, looks, texts: texts.length, clickables: n };
    },
    /** 能点开的引用元件（每个 id+open+位置取一个），给 run.mjs 去真点。 */
    termTargets() {
      const seen = new Set();
      const out = [];
      for (const e of document.querySelectorAll('[data-term]')) {
        // 放在 inert 里的元件只看不点（比如战况条：点整条打开战报），和可点元素的清单一样跳过。
        if (e.closest('[inert]')) continue;
        const p = visiblePart(e);
        if (!p || !shown(e)) continue;
        const open = e.dataset.open || 'card';
        const k = e.dataset.term + '|' + open + '|' + where(e);
        if (seen.has(k)) continue;
        seen.add(k);
        const hit = document.elementFromPoint(p.x, p.y);
        if (!related(hit, e)) continue;
        out.push({ id: e.dataset.term, open, where: where(e.parentElement || e), x: p.x, y: p.y, layered: !!e.closest('[data-layer=popover], [data-layer=modal]') });
      }
      return out;
    },
    /** 棋盘上每个看得见的格子：地面菱形中心的屏幕坐标、中心点上是不是棋盘自己。 */
    tiles(all = false, tile) {
      const svg = document.querySelector('svg.board');
      const m = svg?.getScreenCTM();
      if (!svg || !m) return [];
      const scroll = svg.closest('.board-scroll')?.getBoundingClientRect();
      const out = [];
      const selector = tile === undefined ? 'g[data-tile]' : `g[data-tile="${tile}"]`;
      for (const g of svg.querySelectorAll(selector)) {
        const [cx, cy] = g.dataset.seat.split(',').map(Number);
        const p = new DOMPoint(cx, cy).matrixTransform(m);
        if (!all && (!scroll || p.x < scroll.left + 2 || p.x > scroll.right - 2 || p.y < scroll.top + 2 || p.y > scroll.bottom - 2)) continue;
        const hit = document.elementFromPoint(p.x, p.y);
        // 地面菱形靠后的一点（中心往上 10 个地图像素，离中心那一小圈之外）：前排的立像没真画像素的话也该选中这一格
        const q = new DOMPoint(cx, cy - 10).matrixTransform(m);
        const hitQ = document.elementFromPoint(q.x, q.y);
        out.push({ i: Number(g.dataset.tile), label: g.dataset.label, x: p.x, y: p.y, free: !!hit && svg.contains(hit), back: { x: q.x, y: q.y, free: !!hitQ && svg.contains(hitQ) } });
      }
      return out;
    },
    selected() {
      const s = document.querySelector('svg.board')?.dataset.selected;
      return s === '' || s === undefined ? null : Number(s);
    },
    /** 格子 `tile` 的地面菱形中心是不是落在棋盘没被顶栏、面板、底栏盖住的可见视口里。 */
    tileInSight(tile) {
      const svg = document.querySelector('svg.board');
      const m = svg?.getScreenCTM();
      const scroll = svg?.closest('.board-scroll');
      const g = svg?.querySelector(`g[data-tile="${tile}"]`);
      if (!svg || !m || !scroll || !g || !svg.getClientRects().length) return false;
      const [cx, cy] = g.dataset.seat.split(',').map(Number);
      const p = new DOMPoint(cx, cy).matrixTransform(m);
      const er = scroll.getBoundingClientRect();
      const pills = scroll.closest('.stage')?.querySelector('.pills')?.getBoundingClientRect();
      const dock = scroll.closest('.stage')?.querySelector('.dock');
      const play = dock?.querySelector('.dock-play')?.getBoundingClientRect();
      let top = Math.max(er.top, pills?.bottom ?? er.top);
      let bottom = Math.min(er.bottom, play && play.height > 0 ? play.top : (dock?.getBoundingClientRect().top ?? er.bottom));
      let right = er.right;
      const work = scroll.closest('.main')?.querySelector('.work')?.getBoundingClientRect();
      if (work && work.width > 0 && work.height > 0) {
        if (work.left > er.left + 80) right = Math.min(right, work.left);
        else if (work.top > top) bottom = Math.min(bottom, work.top);
      }
      return p.x >= er.left + 2 && p.x <= right - 2 && p.y >= top + 2 && p.y <= bottom - 2;
    },
    /** 这一点上，前排格子立着的东西（建筑、敌人）真画了不透明像素没有。 */
    async pieceCovers(tile, x, y) {
      const g = document.querySelector(`g[data-piece="${tile}"]`);
      if (!g) return null;
      for (const im of g.querySelectorAll('image')) {
        const r = im.getBoundingClientRect();
        if (x < r.left || x >= r.right || y < r.top || y >= r.bottom) continue;
        const mask = await spriteMask(im.href.baseVal);
        if (!mask) continue;
        const px = Math.floor(((x - r.left) / r.width) * mask.w);
        const py = Math.floor(((y - r.top) / r.height) * mask.h);
        if (mask.alpha[py * mask.w + px]) return true;
      }
      return false;
    },
  };
})();
