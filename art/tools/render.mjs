// 立体像素资产：部件是三维小形体（球、椭球、圆角盒、胶囊、柱、环、八面体），
// 按配方拼起来、转到配方给的角度，逐像素求光照，再量化到 art/palette.txt 的五级色阶。
//   node art/tools/render.mjs              渲染 art/recipes/*.json 的全部配方：art/out/<组>/<配方>.png 和 art/out/<组>.png
//   node art/tools/render.mjs <配方>…      只渲染这几个（预览写到 /tmp/art-preview.png）
// 规格见 art/README.md。渲染本身在 engine/artkit（Rust；网页现算编成 WebAssembly 用同一份），
// 这里只管挑配方、调它算、写 PNG 和总览图。
import { readdirSync, readFileSync, writeFileSync, mkdirSync } from 'node:fs';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { spawnSync } from 'node:child_process';
import { deflateSync } from 'node:zlib';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const hex = (h) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16));
export const dims = (r) => (Array.isArray(r.size) ? r.size : [r.size ?? 48, r.size ?? 48]);

// 一组配方（art/recipes/<组>.json），默认值已经并进每个配方。
export function loadRecipes(group) {
  const { defaults = {}, items } = JSON.parse(readFileSync(join(root, 'recipes', `${group}.json`), 'utf8'));
  return items.map((r) => ({ ...defaults, ...r }));
}

// 一批配方交给 artkit 算，回来每张是逐像素颜色（行优先，空是透明）。
export function renderAll(recipes) {
  const run = spawnSync('cargo', ['run', '-q', '--profile', 'fast', '-p', 'artkit', '--example', 'render'], {
    cwd: join(root, '..', 'engine'),
    input: JSON.stringify(recipes),
    maxBuffer: 1 << 30,
    stdio: ['pipe', 'pipe', 'inherit'],
  });
  if (run.status !== 0) throw new Error('artkit 出图失败');
  const buf = run.stdout;
  const imgs = [];
  let at = 0;
  for (let k = 0; k < recipes.length; k++) {
    const w = buf.readUInt32LE(at), h = buf.readUInt32LE(at + 4);
    at += 8;
    const img = [];
    for (let i = 0; i < w * h; i++, at += 4) img.push(buf[at + 3] ? [buf[at], buf[at + 1], buf[at + 2]] : null);
    imgs.push(img);
  }
  return imgs;
}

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
  const only = process.argv.slice(2);
  const groups = readdirSync(join(root, 'recipes')).filter((f) => f.endsWith('.json')).sort().map((f) => f.slice(0, -5));
  const todo = groups.map((group) => [group, loadRecipes(group).filter((r) => !only.length || only.includes(r.id))]).filter(([, rs]) => rs.length);
  const imgs = renderAll(todo.flatMap(([, rs]) => rs));
  const preview = [];
  let n = 0;
  for (const [group, rs] of todo) {
    mkdirSync(join(root, 'out', group), { recursive: true });
    const mine = imgs.slice(n, n + rs.length);
    rs.forEach((r, k) => {
      const [w, h] = dims(r);
      writeFileSync(join(root, 'out', group, `${r.id}.png`), png(w, h, (x, y) => mine[k][y * w + x]));
    });
    const size = dims(rs[0]);
    if (!only.length) writeFileSync(join(root, 'out', `${group}.png`), sheet(mine, size));
    else preview.push(...mine.map((img) => [img, size]));
    n += rs.length;
  }
  if (only.length && preview.length) writeFileSync('/tmp/art-preview.png', sheet(preview.map(([i]) => i), preview[0][1]));
  console.log(`${n} 个配方 → art/out/`);
}
