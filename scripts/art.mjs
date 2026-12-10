#!/usr/bin/env node
// 美术素材注册表（art/registry.json）的工具。素材先在这里登记，再被使用。
//   node scripts/art.mjs check        注册表和磁盘上的素材文件对得上（scripts/check.sh 会跑）
//   node scripts/art.mjs todo         列出还没到位的：缺的、借用的、临时顶着的
//   node scripts/art.mjs scan --write 把磁盘上还没登记的素材文件按“已到位”登记进去
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const file = path.join(root, 'art/registry.json');
// 每一类素材放在哪、文件叫什么、默认规格。新的一类素材在这里加一行，也在注册表的 kinds 里写说明。
const KINDS = {
  icon: { dir: 'icons/pixel', ext: '.txt', spec: () => '16x16' },
  board: { dir: 'web/src/assets/board', ext: '.png', spec: pngSize },
  ui: { dir: 'web/src/assets/ui', ext: '.png', spec: pngSize },
  // 美术分支出的图（art/out/，做法见 art/README.md）。棋盘和界面贴图的在用版本是拷到 web/src/assets/ 的那一份，上面已登记。
  // 胸像和棋子图网页按配方现算（web/src/art/），登记的是配方 id；文件是对照用的预出图（engine/artkit 的测试逐像素比）。
  portrait: { dir: 'art/out/portraits', ext: '.png', spec: pngSize, recipe: true },
  bust: { dir: 'art/out/board-busts', ext: '.png', spec: pngSize, recipe: true },
  figure: { dir: 'art/out/figures', ext: '.png', spec: pngSize, recipe: true },
  seal: { dir: 'art/out/terrain', ext: '.png', prefix: 'tok-', spec: pngSize },
  'dungeon-item': { dir: 'art/out/dungeon-items', ext: '.png', spec: pngSize, recipe: true },
  reaction: { dir: 'art/out/reactions', ext: '.png', spec: pngSize },
  // 爽点演出的特效小图（docs/art-style.md 第九节）。还没有文件，现在由代码画（web/src/ui/Fx.tsx）。
  fx: {},
  // 按界城立体像素翻新过的 16 像素图标（art/recipes/icons.json 出图后拷过来）；网页有同名 PNG 就不画 icons/pixel/ 的旧图。
  icon3d: { dir: 'web/src/assets/icons', ext: '.png', spec: pngSize },
  // 小镇按格拼的地板、墙、门、家具、表情泡（art/recipes/town.json 出图后拷过来；锚点见 art/README.md）。
  town: { dir: 'web/src/assets/town', ext: '.png', spec: pngSize },
  // 小镇的傍晚版和地上的影子（#530，art/tools/town_variants.py 生成配方）：同 id、同尺寸、同锚点。
  'town-dusk': { dir: 'web/src/assets/town-dusk', ext: '.png', spec: pngSize },
  'town-shadow': { dir: 'web/src/assets/town-shadow', ext: '.png', spec: pngSize },
};
const STATUS = ['ready', 'unwired', 'placeholder', 'borrowed', 'missing'];
const FIELDS = ['id', 'kind', 'status', 'spec', 'file', 'stand_in', 'wants', 'used_in', 'source', 'note'];

function pngSize(p) {
  const b = fs.readFileSync(p);
  return `${b.readUInt32BE(16)}x${b.readUInt32BE(20)}`;
}
function load() {
  return JSON.parse(fs.readFileSync(file, 'utf8'));
}
function save(reg) {
  reg.assets.sort((a, b) => (a.id < b.id ? -1 : a.id > b.id ? 1 : 0));
  const rows = reg.assets.map((a) => {
    const o = {};
    for (const k of FIELDS) if (a[k] !== undefined && a[k] !== null) o[k] = a[k];
    return '    ' + JSON.stringify(o);
  });
  const head = JSON.stringify({ version: reg.version, about: reg.about, kinds: reg.kinds, statuses: reg.statuses }, null, 2);
  fs.writeFileSync(file, head.replace(/\n}$/, ',\n  "assets": [\n' + rows.join(',\n') + '\n  ]\n}\n'));
}
// 全部配方 id（art/recipes/*.json）
function recipeIds() {
  const ids = new Set();
  const dir = path.join(root, 'art/recipes');
  for (const f of fs.readdirSync(dir).filter((f) => f.endsWith('.json'))) for (const r of JSON.parse(fs.readFileSync(path.join(dir, f), 'utf8')).items) ids.add(r.id);
  return ids;
}
function onDisk() {
  const out = new Map();
  for (const [kind, k] of Object.entries(KINDS)) {
    if (!k.dir) continue;
    for (const n of fs.readdirSync(path.join(root, k.dir)).sort()) {
      if (!n.endsWith(k.ext) || (k.prefix && !n.startsWith(k.prefix))) continue;
      const rel = `${k.dir}/${n}`;
      out.set(rel, { id: `${kind}/${n.slice(0, -k.ext.length)}`, kind, file: rel, spec: k.spec(path.join(root, rel)) });
    }
  }
  return out;
}

const cmd = process.argv[2];
const reg = load();
const disk = onDisk();
if (cmd === 'scan') {
  const known = new Set(reg.assets.map((a) => a.file).filter(Boolean));
  const fresh = [...disk.values()].filter((d) => !known.has(d.file));
  for (const d of fresh) console.log('未登记：' + d.file);
  if (process.argv.includes('--write')) {
    for (const d of fresh) reg.assets.push({ ...d, status: 'ready' });
    save(reg);
    console.log(`登记了 ${fresh.length} 个`);
  }
} else if (cmd === 'todo') {
  for (const s of STATUS.slice(1)) {
    const rows = reg.assets.filter((a) => a.status === s);
    console.log(`\n${reg.statuses[s]}（${rows.length}）`);
    for (const a of rows) {
      const parts = [a.id, a.wants || a.spec, a.used_in && '用在：' + a.used_in, a.stand_in && '现在用：' + a.stand_in, a.source && '来由：' + a.source];
      console.log('  ' + parts.filter(Boolean).join(' ｜ '));
    }
  }
} else if (cmd === 'check') {
  const errs = [];
  const ids = new Set();
  const byFile = new Map();
  for (const a of reg.assets) {
    if (ids.has(a.id)) errs.push(`重复的 id：${a.id}`);
    ids.add(a.id);
    for (const k of Object.keys(a)) if (!FIELDS.includes(k)) errs.push(`${a.id}：不认识的字段 ${k}`);
    if (!KINDS[a.kind] || !reg.kinds[a.kind]) errs.push(`${a.id}：不认识的种类 ${a.kind}`);
    else if (!a.id.startsWith(a.kind + '/')) errs.push(`${a.id}：id 要以“${a.kind}/”开头`);
    if (!STATUS.includes(a.status)) errs.push(`${a.id}：不认识的状态 ${a.status}`);
    const has = a.status === 'ready' || a.status === 'placeholder' || a.status === 'unwired';
    if (has && !a.file) errs.push(`${a.id}：${a.status} 的素材要写 file`);
    if (!has && a.file) errs.push(`${a.id}：${a.status} 的素材还没有自己的文件，不该写 file`);
    if (a.file) {
      byFile.set(a.file, a);
      const d = disk.get(a.file);
      if (!d) errs.push(`${a.id}：文件不存在 ${a.file}`);
      else if (d.id !== a.id) errs.push(`${a.id}：按文件名 id 应该是 ${d.id}`);
      else if (d.spec && a.spec !== d.spec) errs.push(`${a.id}：spec 写的是 ${a.spec}，文件实际是 ${d.spec}`);
    }
    if (a.status !== 'ready' && !a.used_in) errs.push(`${a.id}：没到位的素材要写 used_in（用在哪）`);
    if ((a.status === 'placeholder' || a.status === 'missing') && !a.wants) errs.push(`${a.id}：要写 wants（要一张什么样的）`);
    if (a.status === 'borrowed' && !a.stand_in) errs.push(`${a.id}：borrowed 要写 stand_in（借的是哪个）`);
  }
  const recipes = recipeIds();
  for (const a of reg.assets) if (KINDS[a.kind]?.recipe && a.file && !recipes.has(a.id.slice(a.kind.length + 1))) errs.push(`${a.id}：网页按配方现算，但 art/recipes/ 里没有配方 ${a.id.slice(a.kind.length + 1)}`);
  for (const a of reg.assets) if (a.stand_in && !ids.has(a.stand_in)) errs.push(`${a.id}：stand_in 指的 ${a.stand_in} 没登记`);
  for (const a of reg.assets) if (a.stand_in && reg.assets.find((b) => b.id === a.stand_in)?.status === 'missing') errs.push(`${a.id}：stand_in 指的 ${a.stand_in} 自己还缺着`);
  for (const d of disk.values()) if (!byFile.has(d.file)) errs.push(`没登记的素材文件：${d.file}（先在 art/registry.json 登记，或跑 node scripts/art.mjs scan --write）`);
  for (const e of errs) console.error(e);
  const n = (s) => reg.assets.filter((a) => a.status === s).length;
  console.log(`素材 ${reg.assets.length} 个：到位 ${n('ready')}，画好没接 ${n('unwired')}，临时顶着 ${n('placeholder')}，借用 ${n('borrowed')}，缺 ${n('missing')}`);
  process.exit(errs.length ? 1 : 0);
} else {
  console.error('用法：node scripts/art.mjs check | todo | scan [--write]');
  process.exit(2);
}
