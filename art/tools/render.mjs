// 立体像素资产：部件是三维小形体（球、椭球、圆角盒、胶囊、柱、环、八面体），
// 按配方拼起来、转到配方给的角度，逐像素求光照，再量化到 art/palette.txt 的五级色阶。
//   node art/tools/render.mjs              渲染 art/recipes/*.json 的全部配方：art/out/<组>/<配方>.png 和 art/out/<组>.png
//   node art/tools/render.mjs <配方>…      只渲染这几个（预览写到 /tmp/art-preview.png）
// 规格见 art/README.md。没有依赖。
import { readdirSync, readFileSync, writeFileSync, mkdirSync } from 'node:fs';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { deflateSync } from 'node:zlib';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const dir = join(root, 'parts');
// 文件名前缀就是图层；画在同一点上时，排在后面的图层的上色（paint）盖住前面的。
export const LAYERS = ['base', 'body', 'outfit', 'face', 'hair', 'roof', 'head', 'gear', 'sign', 'fx'];
const SLOTS = '123456';
const TYPES = ['sphere', 'ellipsoid', 'box', 'capsule', 'cylinder', 'torus', 'octa'];

const fail = (m) => {
  throw new Error(m);
};

export function loadPalette() {
  const ramps = {};
  for (const line of readFileSync(join(root, 'palette.txt'), 'utf8').split('\n')) {
    const t = line.replace(/#\s.*$/, '').trim();
    if (!t || t.startsWith('#')) continue;
    const [name, ...rest] = t.split(/\s+/);
    const cols = rest.filter((c) => c.startsWith('#'));
    if (cols.length !== 5) fail(`palette.txt: ${name} 要五个颜色`);
    ramps[name] = { cols: cols.map(hex), shiny: rest.includes('shiny'), glow: rest.includes('glow') };
  }
  return ramps;
}
const hex = (h) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16));

// ---- 形体 ----
const rad = (d) => (d * Math.PI) / 180;
function rotInv([ax, ay, az] = [0, 0, 0]) {
  // 局部→部件空间 R = Rz·Ry·Rx；存它的转置，把点转回局部。
  const [cx, sx, cy, sy, cz, sz] = [Math.cos(rad(ax)), Math.sin(rad(ax)), Math.cos(rad(ay)), Math.sin(rad(ay)), Math.cos(rad(az)), Math.sin(rad(az))];
  const R = [
    [cz * cy, cz * sy * sx - sz * cx, cz * sy * cx + sz * sx],
    [sz * cy, sz * sy * sx + cz * cx, sz * sy * cx - cz * sx],
    [-sy, cy * sx, cy * cx],
  ];
  return [R[0][0], R[1][0], R[2][0], R[0][1], R[1][1], R[2][1], R[0][2], R[1][2], R[2][2]];
}
const len3 = (x, y, z) => Math.sqrt(x * x + y * y + z * z);

function makeShape(s, where) {
  const type = TYPES.find((t) => t in s) ?? fail(`${where}: 形体要写类型（${TYPES.join('、')}）`);
  const at = s[type];
  const r = s.r ?? 1;
  const m = rotInv(s.rot);
  const round = s.round ?? 0;
  let f;
  if (type === 'capsule') {
    // capsule: [起点, 终点]，r 可以是 [起点半径, 终点半径]
    const [[ax, ay, az], [bx, by, bz]] = at;
    const [r1, r2] = Array.isArray(r) ? r : [r, r];
    const [bax, bay, baz] = [bx - ax, by - ay, bz - az];
    const bb = bax * bax + bay * bay + baz * baz;
    return { ...s, type, f: (x, y, z) => {
      const [px, py, pz] = [x - ax, y - ay, z - az];
      const h = Math.min(1, Math.max(0, (px * bax + py * bay + pz * baz) / bb));
      return len3(px - bax * h, py - bay * h, pz - baz * h) - (r1 + (r2 - r1) * h);
    } };
  }
  const [ox, oy, oz] = at;
  const local = (x, y, z) => {
    const [px, py, pz] = [x - ox, y - oy, z - oz];
    return [m[0] * px + m[1] * py + m[2] * pz, m[3] * px + m[4] * py + m[5] * pz, m[6] * px + m[7] * py + m[8] * pz];
  };
  if (type === 'sphere') f = (x, y, z) => len3(...local(x, y, z)) - r;
  if (type === 'ellipsoid') {
    const [rx, ry, rz] = r;
    f = (x, y, z) => {
      const [px, py, pz] = local(x, y, z);
      const k0 = len3(px / rx, py / ry, pz / rz);
      const k1 = len3(px / (rx * rx), py / (ry * ry), pz / (rz * rz));
      return k1 === 0 ? -Math.min(rx, ry, rz) : (k0 * (k0 - 1)) / k1;
    };
  }
  if (type === 'box') {
    const [hx, hy, hz] = s.size;
    f = (x, y, z) => {
      const [px, py, pz] = local(x, y, z);
      const qx = Math.abs(px) - hx + round, qy = Math.abs(py) - hy + round, qz = Math.abs(pz) - hz + round;
      return len3(Math.max(qx, 0), Math.max(qy, 0), Math.max(qz, 0)) + Math.min(Math.max(qx, qy, qz), 0) - round;
    };
  }
  if (type === 'cylinder') {
    // 竖轴；h 是半高，转向用 rot
    const h = s.h ?? 1;
    f = (x, y, z) => {
      const [px, py, pz] = local(x, y, z);
      const dx = Math.hypot(px, pz) - r + round, dy = Math.abs(py) - h + round;
      return Math.min(Math.max(dx, dy), 0) + Math.hypot(Math.max(dx, 0), Math.max(dy, 0)) - round;
    };
  }
  if (type === 'torus') {
    // 竖轴；R 大半径，r 管半径
    const R = s.R ?? 4;
    f = (x, y, z) => {
      const [px, py, pz] = local(x, y, z);
      return Math.hypot(Math.hypot(px, pz) - R, py) - r;
    };
  }
  if (type === 'octa') f = (x, y, z) => {
    const [px, py, pz] = local(x, y, z);
    return (Math.abs(px) + Math.abs(py) / (s.tall ?? 1) + Math.abs(pz) - r) * 0.57735;
  };
  return { ...s, type, f };
}

function mirrored(s) {
  const type = TYPES.find((t) => t in s);
  const flip = ([x, y, z]) => [-x, y, z];
  const t = { ...s, mirror: false };
  t[type] = type === 'capsule' ? s[type].map(flip) : flip(s[type]);
  if (s.rot) t.rot = [s.rot[0], -s.rot[1], -s.rot[2]];
  return t;
}

export function loadParts(ramps) {
  const parts = {};
  for (const rig of readdirSync(dir, { withFileTypes: true }).filter((d) => d.isDirectory())) {
    for (const file of readdirSync(join(dir, rig.name)).filter((f) => f.endsWith('.json'))) {
      const name = file.slice(0, -5);
      const id = `${rig.name}/${name}`;
      const layer = name.split('-')[0];
      if (!LAYERS.includes(layer)) fail(`${id}: 文件名要以图层开头（${LAYERS.join('、')}）`);
      const src = JSON.parse(readFileSync(join(dir, rig.name, file), 'utf8'));
      const shapes = [];
      for (const s of src.shapes) {
        for (const one of s.mirror ? [s, mirrored(s)] : [s]) {
          const mat = one.mat;
          if (one.op !== 'sub' && !(one.op === 'paint' && !mat) && !(SLOTS.includes(mat) || mat in ramps)) fail(`${id}: 不认识的颜色 ${mat}`);
          shapes.push(makeShape(one, id));
        }
      }
      parts[id] = { id, rig: rig.name, layer, note: src.note ?? '', solids: shapes.filter((s) => s.op !== 'paint'), paints: shapes.filter((s) => s.op === 'paint') };
    }
  }
  return parts;
}

// ---- 场景 ----
const smin = (a, b, k) => {
  const h = Math.max(k - Math.abs(a - b), 0) / k;
  return Math.min(a, b) - h * h * k * 0.25;
};

function scene(list) {
  // 部件内按顺序加/减/交，部件之间取并集。返回 [距离, 颜色, 部件序号]。
  const solids = list.map((p) => p.solids);
  return (x, y, z) => {
    let best = Infinity, mat = null, who = -1;
    for (let i = 0; i < solids.length; i++) {
      let d = Infinity, m = null;
      for (const s of solids[i]) {
        const e = s.f(x, y, z);
        if (s.op === 'sub') d = s.blend ? -smin(-d, e, s.blend) : Math.max(d, -e);
        else if (s.op === 'isect') d = Math.max(d, e);
        else {
          if (e < d) m = s.mat;
          d = s.blend ? smin(d, e, s.blend) : Math.min(d, e);
        }
      }
      if (d < best) [best, mat, who] = [d, m, i];
    }
    return [best, mat, who];
  };
}

const norm = ([x, y, z]) => {
  const l = len3(x, y, z);
  return [x / l, y / l, z / l];
};
const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
// 镜头空间：x 右、y 下、z 朝观众。光从左上前方来，冷色反光从右后方来。
const LIGHT = norm([-0.62, -0.72, 0.55]);
const BOUNCE = norm([0.9, 0.1, -0.2]);

// size 写一个数是正方形，写 [宽, 高] 是长方形；zoom 是一个单位画几格像素（默认 1）。
export const dims = (r) => (Array.isArray(r.size) ? r.size : [r.size ?? 48, r.size ?? 48]);
export function render(recipe, parts, ramps) {
  const [N, M] = dims(recipe), Z = recipe.zoom ?? 1;
  const list = recipe.parts.map((p) => parts[p.includes('/') ? p : `${recipe.rig}/${p}`] ?? fail(`${recipe.id}: 没有部件 ${p}`));
  list.sort((a, b) => LAYERS.indexOf(a.layer) - LAYERS.indexOf(b.layer));
  const resolve = (m) => {
    const name = SLOTS.includes(m) ? recipe.slots?.[m] ?? fail(`${recipe.id}: 用了换色槽 ${m}，配方没给`) : m;
    return ramps[name] ? name : fail(`${recipe.id}: 色板里没有 ${name}`);
  };
  const sdf = scene(list);
  const d = (x, y, z) => sdf(x, y, z)[0];
  const paints = list.flatMap((p) => p.paints);
  // 转成四分之三侧面：脸朝画面左侧（迎光），yaw 是度数。
  const yaw = rad(recipe.yaw ?? 28), pitch = rad(recipe.pitch ?? 6);
  const toObj = ([x, y, z]) => {
    const [cy, sy, cp, sp] = [Math.cos(yaw), Math.sin(yaw), Math.cos(pitch), Math.sin(pitch)];
    const y1 = y * cp - z * sp, z1 = y * sp + z * cp;
    return [x * cy + z1 * sy, y1, -x * sy + z1 * cy];
  };
  const toCam = ([x, y, z]) => {
    const [cy, sy, cp, sp] = [Math.cos(yaw), Math.sin(yaw), Math.cos(pitch), Math.sin(pitch)];
    const x1 = x * cy - z * sy, z1 = x * sy + z * cy;
    return [x1, y * cp + z1 * sp, -y * sp + z1 * cp];
  };
  const L = toObj(LIGHT), B = toObj(BOUNCE), V = toObj([0, 0, 1]), dirO = toObj([0, 0, -1]);
  const H = norm([L[0] + V[0], L[1] + V[1], L[2] + V[2]]);
  const oy = recipe.offset ?? 0;

  const sample = (cx, cy) => {
    const o = toObj([cx, cy + oy, 40]);
    let t = 0;
    for (let i = 0; i < 160 && t < 80; i++) {
      const p = [o[0] + dirO[0] * t, o[1] + dirO[1] * t, o[2] + dirO[2] * t];
      const [dist, mat, who] = sdf(...p);
      if (dist < 0.01) return shade(p, mat, who, t);
      t += Math.max(dist * 0.8, 0.01);
    }
    return null;
  };
  const shade = (p, mat, who, t) => {
    const e = 0.15;
    const n = norm([d(p[0] + e, p[1], p[2]) - d(p[0] - e, p[1], p[2]), d(p[0], p[1] + e, p[2]) - d(p[0], p[1] - e, p[2]), d(p[0], p[1], p[2] + e) - d(p[0], p[1], p[2] - e)]);
    let shadeShift = 0, tone = null;
    const base = mat;
    for (const s of paints) {
      if (s.on && !s.on.includes(base)) continue;
      if (s.f(...p) < 0) {
        if (s.mat) mat = s.mat;
        shadeShift = s.shade ?? 0;
        tone = s.tone ?? null;
      }
    }
    const ramp = resolve(mat);
    // 投影：沿光线方向走，碰到东西就挡光（软边）。
    let lit = 1;
    for (let s = 0.6, i = 0; i < 48 && s < 30; i++) {
      const h = d(p[0] + n[0] * 0.05 + L[0] * s, p[1] + n[1] * 0.05 + L[1] * s, p[2] + n[2] * 0.05 + L[2] * s);
      lit = Math.min(lit, (10 * h) / s);
      if (lit < 0.02) break;
      s += Math.max(h, 0.15);
    }
    lit = Math.max(0, Math.min(1, lit));
    // 遮蔽：沿法线往外探，探不远就是缝隙、下巴底下这种角落。
    let ao = 0;
    for (let i = 1; i <= 4; i++) ao += (i * 0.7 - d(p[0] + n[0] * i * 0.7, p[1] + n[1] * i * 0.7, p[2] + n[2] * i * 0.7)) / 2 ** i;
    ao = Math.max(0, 1 - ao * 0.9);
    const diff = Math.max(0, (dot(n, L) + 0.2) / 1.2);
    const spec = ramps[ramp].shiny ? Math.max(0, dot(n, H)) ** 28 * lit : 0;
    const bounce = Math.max(0, dot(n, B)) * (1 - Math.max(0, dot(n, V))) ** 0.5;
    const v = (0.2 + 0.8 * diff * lit) * (0.6 + 0.4 * ao) + 0.18 * bounce;
    return { ramp, v, spec, bounce, shift: shadeShift, tone, depth: t, who, facing: dot(n, V) };
  };

  // 2×2 采样：过半命中才算画上；颜色取多数。
  const px = [];
  for (let j = 0; j < M; j++) {
    for (let i = 0; i < N; i++) {
      const hits = [];
      for (const [sx, sy] of [[0.25, 0.25], [0.75, 0.25], [0.25, 0.75], [0.75, 0.75]]) {
        const h = sample((i + sx - N / 2) / Z, (j + sy - M / 2) / Z);
        if (h) hits.push(h);
      }
      if (hits.length < 2) {
        px.push(null);
        continue;
      }
      const count = {};
      for (const h of hits) count[h.ramp] = (count[h.ramp] ?? 0) + 1;
      const ramp = Object.keys(count).sort((a, b) => count[b] - count[a])[0];
      const hs = hits.filter((h) => h.ramp === ramp);
      const avg = (k) => hs.reduce((a, h) => a + h[k], 0) / hs.length;
      const h0 = hs[0];
      let tone;
      if (ramps[ramp].glow) tone = avg('facing') > 0.75 ? 4 : 3;
      else {
        const v = avg('v');
        tone = v < 0.3 ? 0 : v < 0.46 ? 1 : v < 0.64 ? 2 : v < 0.86 ? 3 : 4;
        if (avg('spec') > 0.45) tone = 4;
      }
      // 五官这种细线：哪个子采样点画到了就算这一格的。
      const line = hs.reduce((a, h) => (h.shift < a.shift ? h : a), h0);
      if (line.tone !== null) tone = line.tone;
      tone = Math.max(0, Math.min(4, tone + line.shift));
      px.push({ ramp, tone, depth: Math.min(...hs.map((h) => h.depth)), who: h0.who });
    }
  }
  const at = (i, j) => (i < 0 || j < 0 || i >= N || j >= M ? null : px[j * N + i]);
  // 部件交界处深度跳得多，后面那一格压到最暗，前后才分得开。
  const out = px.map((p) => p && { ...p });
  for (let j = 0; j < M; j++) for (let i = 0; i < N; i++) {
    const p = at(i, j);
    if (!p || ramps[p.ramp].glow) continue;
    for (const [di, dj] of [[1, 0], [-1, 0], [0, 1], [0, -1]]) {
      const q = at(i + di, j + dj);
      if (q && q.who !== p.who && p.depth - q.depth > 2.5) out[j * N + i].tone = Math.min(out[j * N + i].tone, 1);
    }
  }
  // 外轮廓：墨线；挨着自发光的地方用发光色的暗级，像光晕。
  const img = [];
  for (let j = 0; j < M; j++) for (let i = 0; i < N; i++) {
    const p = out[j * N + i];
    if (p) {
      img.push(ramps[p.ramp].cols[p.tone]);
      continue;
    }
    const nb = [[1, 0], [-1, 0], [0, 1], [0, -1]].map(([a, b]) => at(i + a, j + b)).filter(Boolean);
    if (!nb.length) img.push(null);
    else {
      const g = nb.find((q) => ramps[q.ramp].glow);
      img.push(g ? ramps[g.ramp].cols[1] : ramps.ink.cols[0]);
    }
  }
  return img;
}

// ---- PNG ----
const CRC = Array.from({ length: 256 }, (_, n) => {
  let c = n;
  for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
  return c >>> 0;
});
function chunk(type, data) {
  const b = Buffer.concat([Buffer.from(type), data]);
  let c = 0xffffffff;
  for (const x of b) c = CRC[(c ^ x) & 255] ^ (c >>> 8);
  const out = Buffer.alloc(b.length + 8);
  out.writeUInt32BE(data.length, 0);
  b.copy(out, 4);
  out.writeUInt32BE((c ^ 0xffffffff) >>> 0, b.length + 4);
  return out;
}
export function png(w, h, get) {
  const raw = Buffer.alloc((w * 4 + 1) * h);
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
    const c = get(x, y);
    if (c) raw.set([...c, 255], y * (w * 4 + 1) + 1 + x * 4);
  }
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(w, 0);
  ihdr.writeUInt32BE(h, 4);
  ihdr.set([8, 6, 0, 0, 0], 8);
  return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk('IHDR', ihdr), chunk('IDAT', deflateSync(raw)), chunk('IEND', Buffer.alloc(0))]);
}

// 预览：每个配方 3× 一张、旁边 1×，底色是网页面板色。
function sheet(imgs, [N, M]) {
  const big = N > 64 ? 1 : N > 40 ? 2 : 3;
  const per = N > 64 ? 4 : 6, cw = big * N + N + 24, ch = big * M + 16;
  const W = per * cw + 8, H = Math.ceil(imgs.length / per) * ch + 8;
  const bg = [hex('#1f1c2c'), hex('#282438')];
  return png(W, H, (x, y) => {
    const k = Math.floor((x - 8) / cw) + per * Math.floor((y - 8) / ch);
    const lx = (x - 8) % cw, ly = (y - 8) % ch;
    if (x < 8 || y < 8 || k >= imgs.length || lx >= cw - 8 || ly >= ch - 8) return hex('#15131e');
    const img = imgs[k];
    const panel = bg[Math.floor(k / per) % 2];
    if (lx >= 4 && lx < 4 + big * N && ly >= 4 && ly < 4 + big * M) return img[Math.floor((ly - 4) / big) * N + Math.floor((lx - 4) / big)] ?? panel;
    const x1 = lx - (8 + big * N), y1 = ly - 4;
    if (x1 >= 0 && x1 < N && y1 >= 0 && y1 < M) return img[y1 * N + x1] ?? panel;
    return panel;
  });
}

const isMain = process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1];
if (isMain) {
  const ramps = loadPalette();
  const parts = loadParts(ramps);
  const only = process.argv.slice(2);
  const preview = [];
  let n = 0;
  for (const f of readdirSync(join(root, 'recipes')).filter((f) => f.endsWith('.json')).sort()) {
    const group = f.slice(0, -5);
    const { defaults = {}, items } = JSON.parse(readFileSync(join(root, 'recipes', f), 'utf8'));
    const todo = items.map((r) => ({ ...defaults, ...r })).filter((r) => !only.length || only.includes(r.id));
    if (!todo.length) continue;
    mkdirSync(join(root, 'out', group), { recursive: true });
    const imgs = todo.map((r) => {
      const img = render(r, parts, ramps);
      const [w, h] = dims(r);
      writeFileSync(join(root, 'out', group, `${r.id}.png`), png(w, h, (x, y) => img[y * w + x]));
      return img;
    });
    const size = dims(todo[0]);
    if (!only.length) writeFileSync(join(root, 'out', `${group}.png`), sheet(imgs, size));
    else preview.push(...imgs.map((img) => [img, size]));
    n += todo.length;
  }
  if (only.length && preview.length) writeFileSync('/tmp/art-preview.png', sheet(preview.map(([i]) => i), preview[0][1]));
  console.log(`${Object.keys(parts).length} 个部件、${n} 个配方 → art/out/`);
}
