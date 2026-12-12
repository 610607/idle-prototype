import { readFileSync, writeFileSync, mkdirSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
// 出图工具在仓库里：IDLE=仓库根（默认 /home/user/idle-prototype）。
const IDLE = process.env.IDLE || '/home/user/idle-prototype';
const { loadRecipes, renderAll, png, dims } = await import(join(IDLE, 'art/tools/render.mjs'));
const here = dirname(fileURLToPath(import.meta.url));
const def = loadRecipes('figures')[0];
const base = { ...def }; for (const k of ['id', 'parts', 'slots', 'note']) delete base[k];
const rs = JSON.parse(readFileSync(join(here, 'recipes.json'), 'utf8')).map(r => ({ ...base, ...r }));
const imgs = renderAll(rs);
mkdirSync(join(here, 'out'), { recursive: true });
rs.forEach((r, k) => { const [w, h] = dims(r); const img = imgs[k]; writeFileSync(join(here, 'out', r.id + '.png'), png(w, h, (x, y) => img[y * w + x])); });
console.log(rs.length);
