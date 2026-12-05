#!/usr/bin/env node
// scripts/check.sh 默认那一档的挑法（#214）：按改动了哪些文件，挑出要跑的检查。
// 改动 = 相对 CHECK_BASE（默认是和 origin/main 的分叉点）的全部改动，加上还没提交的改动和新文件。
// 输出两行：要跑的检查名（空格分开）、比较的基准提交（找不到就空着）；挑的理由写到 stderr。
//   node scripts/check_plan.mjs                 本地：和 origin/main 比
//   CHECK_BASE=<提交> node scripts/check_plan.mjs  自动检查：和合并请求的目标比
//   node scripts/check_plan.mjs --github        另外把 rust、wasm、web、audit 要不要写进 $GITHUB_OUTPUT
//   node scripts/check_plan.mjs --files a b …   不读 git，直接用给的文件列表（自检用）
//   node scripts/check_plan.mjs --full          不看改动，整套（main 上的推送用）
// 规则：下面 RULES 从上往下找第一条匹配的；一条都不匹配的文件按“重大改动”跑整套。拿不准的路径宁可归整套。
import { execFileSync } from 'node:child_process';
import { appendFileSync } from 'node:fs';

// 整套检查的全部步骤，顺序就是 check.sh 跑的顺序。art、pkg、whitespace 很快，每档都跑。
const ALL = ['art', 'pkg', 'whitespace', 'docs', 'fmt', 'tests', 'golden', 'tutorial', 'wasm', 'tsc', 'audit-coverage', 'audit'];
// docs 一步查全部文档的链接（不到一秒），代码改动挪了文件、文档还指着旧路径也能查出来。
const ALWAYS = ['art', 'pkg', 'whitespace', 'docs'];
const GROUPS = {
  engine: ['fmt', 'tests'], // 引擎和评估工具的测试（会顺带编所有 examples）
  eval: ['golden', 'tutorial'], // 参考轨迹和教学关的评估
  wasm: ['wasm'], // 检查用快档的 WebAssembly
  web: ['tsc', 'audit-coverage', 'audit'], // 网页类型检查和巡检快检（用提交里的 WebAssembly）
};
// [匹配, 归到哪几组, 说明]。'full' = 重大改动，跑整套。
const RULES = [
  // 检查自身改了，整套跑一遍才知道它没坏。
  [/^scripts\/(check\.sh|check_plan\.mjs|doc_check\.mjs)$/, 'full', '检查脚本'],
  [/^\.github\//, 'full', '自动检查的配置'],
  // 文档：docs/ 下的一切（包括 docs/prototypes/ 里的网页草图）和任何地方的 .md。
  [/^docs\//, [], '文档'],
  [/\.md$/, [], '文档'],
  // 引擎外围：实验程序和测试只影响 cargo test 编不编得过、过不过。
  [/^engine\/(examples|tests)\//, ['engine'], '引擎的实验程序和测试'],
  // 评估工具和评估数据（参考轨迹、价格、目标）：测试 + 参考轨迹 + 教学关评估。
  [/^engine\/(evalkit|eval)\//, ['engine', 'eval'], '评估工具和评估数据'],
  // 网页：编出来的 WebAssembly 不重编，巡检用提交里的那份。
  [/^web\/src\/engine\/pkg\//, ['web'], '提交的 WebAssembly'],
  [/^web\/(src|audit)\//, ['web'], '网页'],
  [/^web\/(index\.html|tsconfig\.json|vite\.config\.ts)$/, ['web'], '网页'],
  // 网页的依赖和编 WebAssembly 的脚本：也要确认快档 WebAssembly 编得过。
  [/^web\/(package\.json|pnpm-lock\.yaml|scripts\/)/, ['wasm', 'web'], '网页依赖和编译脚本'],
  // 美术：art/out/ 是网页直接引用的图；其余（注册表、原稿）只要 art 一步。
  [/^art\/out\//, ['web'], '网页用的美术图'],
  [/^art\//, [], '美术注册表和原稿'],
  [/^scripts\/art\.mjs$/, [], '美术工具'],
  // 只在自动检查或合并后用的脚本，本地检查里没有对应的步骤。
  [/^scripts\/(pr_gate|pr_shots|trial)\.mjs$/, [], '合并请求和试玩页的脚本'],
  // 其余一律整套：引擎源码 engine/src/、内容数据 engine/content/、场景 engine/scenes/、Cargo 配置、
  // 文字 locales/（引擎和网页都读）、图标 icons/（引擎和网页都读），以及没登记的新路径。
];

const sh = (args) => execFileSync('git', args, { encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] }).trim();
const lines = (s) => s.split('\n').filter(Boolean);

function changedFiles() {
  let base = process.env.CHECK_BASE;
  if (!base) {
    for (const ref of ['origin/main', 'main']) {
      try {
        base = sh(['merge-base', 'HEAD', ref]);
        break;
      } catch {}
    }
  }
  if (!base) return { base: null, files: null };
  try {
    // 和 base 比的工作区（含已提交和没提交的），再加没被忽略的新文件。
    const files = new Set([...lines(sh(['diff', '--name-only', base])), ...lines(sh(['ls-files', '--others', '--exclude-standard']))]);
    return { base, files: [...files].sort() };
  } catch {
    return { base, files: null };
  }
}

function plan(files) {
  const groups = new Set();
  const why = new Map(); // 说明 -> 文件数
  const full = [];
  for (const f of files) {
    const rule = RULES.find(([re]) => re.test(f));
    if (!rule || rule[1] === 'full') {
      full.push(f);
      continue;
    }
    for (const g of rule[1]) groups.add(g);
    why.set(rule[2], (why.get(rule[2]) || 0) + 1);
  }
  if (full.length) return { steps: [...ALL], full };
  const want = new Set([...ALWAYS, ...[...groups].flatMap((g) => GROUPS[g])]);
  return { steps: ALL.filter((s) => want.has(s)), full, why };
}

const args = process.argv.slice(2);
const fi = args.indexOf('--files');
let files, base;
if (args.includes('--full')) {
  files = null;
  console.error('挑检查：指定了整套。');
} else if (fi >= 0) {
  files = args.slice(fi + 1);
} else {
  ({ base, files } = changedFiles());
}
let result;
if (!files) {
  if (!args.includes('--full')) console.error('挑检查：找不到比较的基准（origin/main 或 CHECK_BASE），跑整套。');
  result = { steps: [...ALL], full: [] };
} else {
  result = plan(files);
  const head = `挑检查：相对 ${base ? base.slice(0, 7) : '给定列表'} 改了 ${files.length} 个文件`;
  if (result.full.length) {
    const shown = result.full.slice(0, 5).join('、') + (result.full.length > 5 ? ` 等 ${result.full.length} 个` : '');
    console.error(`${head}；${shown} 属于重大改动，跑整套。`);
  } else if (!files.length) {
    console.error(`${head}，只跑每档都有的几步。`);
  } else {
    const parts = [...result.why].map(([k, n]) => `${k} ${n} 个`).join('，');
    console.error(`${head}（${parts}），跳过：${ALL.filter((s) => !result.steps.includes(s)).join(' ') || '无'}。`);
  }
}
console.log(result.steps.join(' '));
console.log(base || '');
if (args.includes('--github') && process.env.GITHUB_OUTPUT) {
  const has = (s) => (result.steps.includes(s) ? '1' : '');
  const out = {
    steps: result.steps.join(' '),
    rust: has('tests') || has('wasm'),
    wasm: has('wasm'),
    web: has('tsc') || has('audit'),
    audit: has('audit'),
  };
  appendFileSync(process.env.GITHUB_OUTPUT, Object.entries(out).map(([k, v]) => `${k}=${v}\n`).join(''));
}
