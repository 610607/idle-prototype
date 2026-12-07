// 基本部件的棘轮（docs/ui-kit.md）：页面里散写的部件类名（该用 web/src/ui/kit/ 里的部件的地方）只许变少。
// 数 web/src/ui/*.tsx（不含 kit/）里每种写法出现几次，和 audit/kit_baseline.json 比：哪种变多就失败。
//   node audit/kit_ratchet.mjs           比基线
//   node audit/kit_ratchet.mjs --bless   变少以后记新基线
import { readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const ui = join(here, '../src/ui');
const BASE = join(here, 'kit_baseline.json');
// 每种写法：名字（部件）→ 认它的正则。只认类名写在字面量开头的那种，表达式里拼的也算。
const PATTERNS = {
  Button: /className=(?:"|\{')btn[ "']/g,
  PrimaryKey: /className=(?:"|\{')bar-go[ "']/g,
  MoreKey: /className=(?:"|\{')bar-plus[ "']/g,
  NavKey: /className=(?:"|\{')nav-key[ "']/g,
  RoundKey: /className=(?:"|\{')pill round[ "']/g,
  Card: /<div className=(?:"|\{')card[ "']/g,
  ListRow: /className=(?:"|\{')list-item[ "']/g,
  Chip: /<span className=(?:"|\{')chip (?:good|warn|bad|tiny)/g,
  Badge: /className=(?:"|\{')badge[ "']/g,
  Empty: /className="empty[ "]/g,
  Tabs: /className=(?:"|\{')work-tabs[ "']|role="tab(?:list)?"/g,
  Segmented: /className="seg"/g,
  Stepper: /className="stepper"/g,
};

const now = {};
for (const f of readdirSync(ui).filter((f) => f.endsWith('.tsx')).sort()) {
  const src = readFileSync(join(ui, f), 'utf8');
  for (const [k, re] of Object.entries(PATTERNS)) {
    const n = (src.match(re) ?? []).length;
    if (n) (now[k] ??= {})[f] = n;
  }
}
if (process.argv.includes('--bless')) {
  writeFileSync(BASE, JSON.stringify(now, null, 2) + '\n');
  console.log('记了新基线', BASE);
  process.exit(0);
}
const base = JSON.parse(readFileSync(BASE, 'utf8'));
let bad = 0;
let down = 0;
for (const k of Object.keys(PATTERNS)) {
  for (const f of new Set([...Object.keys(now[k] ?? {}), ...Object.keys(base[k] ?? {})])) {
    const a = base[k]?.[f] ?? 0;
    const b = now[k]?.[f] ?? 0;
    if (b > a) {
      bad++;
      console.log(`${f}：散写的 ${k} 从 ${a} 处变成 ${b} 处，用 web/src/ui/kit/ 里的 ${k}（docs/ui-kit.md）`);
    } else if (b < a) down++;
  }
}
if (down && !bad) console.log(`有 ${down} 处变少了，可以 node audit/kit_ratchet.mjs --bless 记新基线`);
process.exit(bad ? 1 : 0);
