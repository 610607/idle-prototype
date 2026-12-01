// 纸娃娃：检查部件、按配方合成、出预览。
//   node art/tools/doll.mjs                 检查全部部件和配方，写 art/doll/preview.svg
//   node art/tools/doll.mjs --print <配方>   把合成结果按调色板字符打出来
// 规格见 art/README.md。没有依赖。
import { readdirSync, readFileSync, writeFileSync, existsSync } from 'node:fs';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { Grid, loadPalette, toPaths } from '../../icons/tools/px.mjs';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const pal = loadPalette(join(root, '..', 'icons', 'palette.txt'));
const N = 32;
// 图层从后往前；文件名前缀就是图层。
export const LAYERS = ['back', 'body', 'face', 'outfit', 'hair', 'head', 'off', 'hand', 'fx'];
const SLOTS = '123456';

function fail(msg) {
  throw new Error(msg);
}

export function loadParts() {
  const parts = {};
  for (const rig of readdirSync(join(root, 'doll'), { withFileTypes: true }).filter((d) => d.isDirectory())) {
    for (const f of readdirSync(join(root, 'doll', rig.name)).filter((f) => f.endsWith('.txt'))) {
      const name = f.slice(0, -4);
      const id = `${rig.name}/${name}`;
      const layer = name.split('-')[0];
      if (!LAYERS.includes(layer)) fail(`${id}: 文件名要以图层开头（${LAYERS.join('、')}）`);
      const g = Grid.parse(readFileSync(join(root, 'doll', rig.name, f), 'utf8'));
      if (g.n !== N) fail(`${id}: ${g.n} 行，应为 ${N}`);
      g.each((x, y) => {
        const v = g.c[y][x];
        if (v === '.' || v === 'k' || SLOTS.includes(v) || v in pal.materials || v in pal.colors) return;
        fail(`${id}: 第 ${y + 1} 行有不认识的字符 ${v}`);
      });
      parts[id] = { id, rig: rig.name, layer, grid: g };
    }
  }
  return parts;
}

/** 配方 → 32×32 成品（只含调色板字符和 '.'）。 */
export function compose(recipe, parts) {
  const list = recipe.parts.map((p) => {
    const id = p.includes('/') ? p : `${recipe.rig}/${p}`;
    return parts[id] ?? fail(`${recipe.id}: 没有部件 ${id}`);
  });
  list.sort((a, b) => LAYERS.indexOf(a.layer) - LAYERS.indexOf(b.layer));
  const g = new Grid(N);
  const owner = Array.from({ length: N }, () => Array(N).fill(-1));
  list.forEach((part, i) => {
    part.grid.each((x, y) => {
      let v = part.grid.c[y][x];
      if (v === '.') return;
      if (SLOTS.includes(v)) v = recipe.slots?.[v] ?? fail(`${recipe.id}: ${part.id} 用了换色槽 ${v}，配方没给`);
      g.c[y][x] = v;
      owner[y][x] = i;
    });
  });
  // 左上光源：挨着透明、墨线或别的部件的边算“外边”，朝上/朝左亮，朝下/朝右暗。
  const out = g.clone();
  const open = (x, y, me) => {
    const v = g.get(x, y);
    return v === '.' || v === 'k' || !g.in(x, y) || owner[y][x] !== me;
  };
  g.each((x, y) => {
    const m = pal.materials[g.c[y][x]];
    if (!m) return;
    const me = owner[y][x];
    const lit = open(x, y - 1, me) || open(x - 1, y, me);
    const dark = open(x, y + 1, me) || open(x + 1, y, me);
    // 压在前面部件下面的边投一道影：上方或左方是更靠前的部件就用暗色。
    const under = [[0, -1], [-1, 0]].some(([dx, dy]) => g.in(x + dx, y + dy) && owner[y + dy][x + dx] > me && g.get(x + dx, y + dy) !== 'k');
    out.c[y][x] = under ? m.dark : lit && !dark ? m.light : dark && !lit ? m.dark : m.base;
  });
  return out.outline();
}

function svg(grid, x0, y0, s) {
  return Object.entries(toPaths(grid))
    .map(([ch, d]) => `<path transform="translate(${x0} ${y0}) scale(${s})" d="${d}" fill="${pal.colors[ch]}"/>`)
    .join('');
}

const BG = ['#1f1c2c', '#282438', '#100e17'];

function preview(parts, recipes) {
  const cell = 104;
  const rows = [];
  let y = 8;
  const items = [];
  const label = (x, yy, t) => `<text x="${x}" y="${yy}" font-size="9" fill="#c2b8a4" font-family="monospace">${t}</text>`;
  // 配方：1× 2× 3×
  for (const r of recipes) items.push({ name: r.id, grid: compose(r, parts) });
  const perRow = 6;
  const W = perRow * cell + 16;
  items.forEach((it, i) => {
    const cx = 8 + (i % perRow) * cell;
    const cy = 8 + Math.floor(i / perRow) * (cell + 8);
    rows.push(`<rect x="${cx}" y="${cy}" width="${cell - 4}" height="${cell + 4}" fill="${BG[Math.floor(i / perRow) % 2]}" rx="4"/>`);
    rows.push(svg(it.grid, cx + 4, cy + 4, 2));
    rows.push(svg(it.grid, cx + 70, cy + 4, 1));
    rows.push(label(cx + 4, cy + cell, it.name));
  });
  y = 16 + Math.ceil(items.length / perRow) * (cell + 8);
  // 部件：按图层原样（换色槽用灰阶示意）
  const demo = { 1: 'S', 2: 'T', 3: 'A', 4: 'F', 5: 'O', 6: 'e' };
  const ids = Object.keys(parts).sort();
  const pc = 76;
  const per2 = Math.floor((W - 16) / pc);
  ids.forEach((id, i) => {
    const p = parts[id];
    const g = compose({ id, rig: p.rig, parts: [id], slots: demo }, parts);
    const cx = 8 + (i % per2) * pc;
    const cy = y + Math.floor(i / per2) * (pc + 4);
    rows.push(`<rect x="${cx}" y="${cy}" width="${pc - 4}" height="${pc}" fill="${BG[2]}" rx="3"/>`);
    rows.push(svg(g, cx + 4, cy + 2, 2));
    rows.push(`<text x="${cx + 2}" y="${cy + pc - 3}" font-size="7" fill="#8e8799" font-family="monospace">${id}</text>`);
  });
  const H = y + Math.ceil(ids.length / per2) * (pc + 4) + 8;
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${W}" height="${H}" viewBox="0 0 ${W} ${H}" shape-rendering="crispEdges"><rect width="${W}" height="${H}" fill="#15131e"/>${rows.join('')}</svg>\n`;
}

const isMain = process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1];
if (isMain) {
  const parts = loadParts();
  const recipeFile = join(root, 'doll', 'samples.json');
  const recipes = existsSync(recipeFile) ? JSON.parse(readFileSync(recipeFile, 'utf8')).dolls : [];
  const args = process.argv.slice(2);
  if (args[0] === '--print') {
    const r = recipes.find((r) => r.id === args[1]) ?? fail(`没有配方 ${args[1]}`);
    process.stdout.write(compose(r, parts).text());
  } else {
    for (const r of recipes) compose(r, parts);
    writeFileSync(join(root, 'doll', 'preview.svg'), preview(parts, recipes));
    console.log(`${Object.keys(parts).length} 个部件、${recipes.length} 个配方 → art/doll/preview.svg`);
  }
}
