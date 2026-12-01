// 平面二次元像素头像：部件是二维形体（椭圆、多边形、矩形、线、单点），按图层叠上去，
// 每个形体直接写用哪一级色阶（赛璐璐式两三级明暗），最后自动描外轮廓。
//   node art/tools/flat.mjs                渲染 art/flat/samples.json → art/out/flat/<配方>.png 和 art/out/flat.png
// 规格见 art/README.md。色板和头像共用 art/palette.txt。
import { readdirSync, readFileSync, writeFileSync, mkdirSync } from 'node:fs';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { loadPalette, png } from './render.mjs';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const dir = join(root, 'flat');
// 后头发 → 头和颈 → 衣服 → 五官 → 前发 → 眉 → 帽 → 小件 → 特效
export const LAYERS = ['back', 'body', 'outfit', 'face', 'hair', 'brow', 'head', 'gear', 'fx'];
const SLOTS = '123456';
const fail = (m) => {
  throw new Error(m);
};

function inside(s, x, y) {
  if (s.ellipse) {
    const [cx, cy, rx, ry] = s.ellipse;
    return ((x - cx) / rx) ** 2 + ((y - cy) / ry) ** 2 <= 1;
  }
  if (s.rect) {
    const [rx, ry, w, h] = s.rect;
    return x >= rx && x < rx + w && y >= ry && y < ry + h;
  }
  if (s.poly) {
    let c = false;
    const p = s.poly;
    for (let i = 0, j = p.length - 1; i < p.length; j = i++) {
      const [xi, yi] = p[i], [xj, yj] = p[j];
      if (yi > y !== yj > y && x < ((xj - xi) * (y - yi)) / (yj - yi) + xi) c = !c;
    }
    return c;
  }
  if (s.line) {
    const [[ax, ay], [bx, by]] = s.line;
    const [dx, dy] = [bx - ax, by - ay];
    const h = Math.max(0, Math.min(1, ((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy || 1)));
    return Math.hypot(x - ax - dx * h, y - ay - dy * h) <= (s.w ?? 1) / 2;
  }
  if (s.px) return s.px.some(([px, py]) => Math.floor(x) === px && Math.floor(y) === py);
  return false;
}
// 左右对称：连续坐标绕画布中线翻，单点按格子翻。
function mirrored(s, W) {
  const f = (x) => W - x;
  if (s.ellipse) return { ...s, ellipse: [f(s.ellipse[0]), ...s.ellipse.slice(1)] };
  if (s.rect) return { ...s, rect: [W - s.rect[0] - s.rect[2], ...s.rect.slice(1)] };
  if (s.poly) return { ...s, poly: s.poly.map(([x, y]) => [f(x), y]) };
  if (s.line) return { ...s, line: s.line.map(([x, y]) => [f(x), y]) };
  if (s.px) return { ...s, px: s.px.map(([x, y]) => [W - 1 - x, y]) };
}

export function loadParts(ramps) {
  const parts = {};
  for (const rig of readdirSync(dir, { withFileTypes: true }).filter((d) => d.isDirectory())) {
    for (const f of readdirSync(join(dir, rig.name)).filter((f) => f.endsWith('.json'))) {
      const id = `${rig.name}/${f.slice(0, -5)}`;
      const layer = f.split('-')[0];
      if (!LAYERS.includes(layer)) fail(`${id}: 文件名要以图层开头（${LAYERS.join('、')}）`);
      const p = JSON.parse(readFileSync(join(dir, rig.name, f), 'utf8'));
      for (const s of p.shapes) if (s.mat && !SLOTS.includes(s.mat) && !(s.mat in ramps)) fail(`${id}: 不认识的颜色 ${s.mat}`);
      parts[id] = { id, layer, line: p.line ?? false, shapes: p.shapes };
    }
  }
  return parts;
}

export function render(recipe, parts, ramps) {
  const [W, H] = recipe.size ?? [48, 36];
  const list = recipe.parts
    .map((p) => parts[`${recipe.rig}/${p}`] ?? fail(`${recipe.id}: 没有部件 ${p}`))
    .sort((a, b) => LAYERS.indexOf(a.layer) - LAYERS.indexOf(b.layer));
  const resolve = (m) => {
    const name = SLOTS.includes(m) ? recipe.slots?.[m] ?? fail(`${recipe.id}: 用了换色槽 ${m}，配方没给`) : m;
    return ramps[name] ? name : fail(`${recipe.id}: 色板里没有 ${name}`);
  };
  const px = new Array(W * H).fill(null);
  for (const part of list) {
    const mine = new Set();
    const shapes = part.shapes.flatMap((s) => (s.mirror ? [s, mirrored(s, W)] : [s]));
    for (const s of shapes) {
      const on = s.on?.map(resolve);
      for (let j = 0; j < H; j++) for (let i = 0; i < W; i++) {
        if (!inside(s, i + 0.5, j + 0.5)) continue;
        const k = j * W + i, cur = px[k];
        if (on && !(cur && on.includes(cur.ramp))) continue;
        if (s.op === 'erase') px[k] = null;
        else if (s.op === 'shade') {
          if (cur) px[k] = { ...cur, tone: Math.max(0, Math.min(4, cur.tone + (s.shift ?? -1))) };
        } else {
          px[k] = { ramp: resolve(s.mat), tone: s.tone ?? 2, part: part.id };
          mine.add(k);
        }
      }
    }
    // 部件自带描边：边上一圈压到本色最暗级（头发、衣服这种要和下面分开的）。
    if (part.line !== false) {
      const t = part.line === true ? 0 : part.line;
      for (const k of mine) {
        const [i, j] = [k % W, Math.floor(k / W)];
        const edge = [[1, 0], [-1, 0], [0, 1], [0, -1]].some(([di, dj]) => {
          const [x, y] = [i + di, j + dj];
          if (x < 0 || y < 0 || x >= W || y >= H) return false;
          const q = px[y * W + x];
          return q && q.part !== part.id;
        });
        if (edge && px[k]?.part === part.id) px[k] = { ...px[k], tone: Math.min(px[k].tone, t) };
      }
    }
  }
  const ink = ramps.ink.cols[0];
  return Array.from({ length: W * H }, (_, k) => {
    const p = px[k];
    if (p) return ramps[p.ramp].cols[p.tone];
    const [i, j] = [k % W, Math.floor(k / W)];
    const near = [[1, 0], [-1, 0], [0, 1], [0, -1]].some(([di, dj]) => {
      const [x, y] = [i + di, j + dj];
      return x >= 0 && y >= 0 && x < W && y < H && px[y * W + x];
    });
    return near ? ink : null;
  });
}

function sheet(imgs, W, H) {
  // 每格：2× 一张、1× 一张，放在卡片底色上。
  const per = 4, cw = 3 * W + 16, ch = 2 * H + 12;
  const SW = per * cw + 8, SH = Math.ceil(imgs.length / per) * ch + 8;
  const bg = [0x1a, 0x17, 0x26];
  return png(SW, SH, (x, y) => {
    const k = Math.floor((x - 8) / cw) + per * Math.floor((y - 8) / ch);
    const lx = (x - 8) % cw, ly = (y - 8) % ch;
    if (x < 8 || y < 8 || k >= imgs.length || lx >= cw - 8 || ly >= ch - 8) return [0x15, 0x13, 0x1e];
    const img = imgs[k];
    if (lx >= 2 && lx < 2 + 2 * W && ly >= 2 && ly < 2 + 2 * H) return img[Math.floor((ly - 2) / 2) * W + Math.floor((lx - 2) / 2)] ?? bg;
    const x1 = lx - (4 + 2 * W), y1 = ly - 2;
    if (x1 >= 0 && x1 < W && y1 >= 0 && y1 < H) return img[y1 * W + x1] ?? bg;
    return bg;
  });
}

const isMain = process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1];
if (isMain) {
  const ramps = loadPalette();
  const parts = loadParts(ramps);
  const { defaults = {}, items } = JSON.parse(readFileSync(join(dir, 'samples.json'), 'utf8'));
  mkdirSync(join(root, 'out', 'flat'), { recursive: true });
  const all = items.map((r) => ({ ...defaults, ...r }));
  const imgs = all.map((r) => {
    const img = render(r, parts, ramps);
    const [W, H] = r.size ?? [48, 36];
    writeFileSync(join(root, 'out', 'flat', `${r.id}.png`), png(W, H, (x, y) => img[y * W + x]));
    return img;
  });
  const [W, H] = all[0].size ?? [48, 36];
  writeFileSync(join(root, 'out', 'flat.png'), sheet(imgs, W, H));
  console.log(`${Object.keys(parts).length} 个部件、${all.length} 个配方 → art/out/flat/`);
}
