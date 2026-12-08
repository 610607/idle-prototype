#!/usr/bin/env node
// scripts/check.sh 默认那一档的挑法（#214）：按改动了哪些文件，挑出要跑的检查。
// 改动 = 相对 CHECK_BASE（默认是和 origin/main 的分叉点）的全部改动，加上还没提交的改动和新文件。
// 输出四行：要跑的检查名（空格分开）、比较的基准提交（找不到就空着）、引擎测试挑哪几块、固定区的全部测试
// （快慢分区 #389）；挑的理由写到 stderr。
//   node scripts/check_plan.mjs                 本地：和 origin/main 比
//   CHECK_BASE=<提交> node scripts/check_plan.mjs  自动检查：和合并请求的目标比
//   node scripts/check_plan.mjs --github        另外把 rust、wasm、web、audit 要不要写进 $GITHUB_OUTPUT
//   node scripts/check_plan.mjs --files a b …   不读 git，直接用给的文件列表（自检用）
//   node scripts/check_plan.mjs --full          不看改动，整套（每日整套用）
// 评估冻结（#390，设计者 2026-12-07）：评估工具（evalkit）不进默认检查，不跑它的测试，只在它自己或评估数据改动时、
// 和每日整套里编一遍（evalkit 一步），保证编得过。玩法定型（最小环跑通）后再解冻。
// 输出第三行是引擎测试挑哪几块（见 testPlan），check.sh 按它跑。
// 规则：下面 RULES 从上往下找第一条匹配的；一条都不匹配的文件按“重大改动”跑整套。拿不准的路径宁可归整套。
import { execFileSync } from 'node:child_process';
import { appendFileSync, existsSync, readFileSync, readdirSync } from 'node:fs';

// 整套检查的全部步骤，顺序就是 check.sh 跑的顺序。art、pkg、whitespace 很快，每档都跑。
const ALL = ['art', 'pkg', 'whitespace', 'docs', 'fmt', 'tests', 'evalkit', 'wasm', 'tsc', 'audit-coverage', 'audit'];
// docs 一步查全部文档的链接（不到一秒），代码改动挪了文件、文档还指着旧路径也能查出来。
const ALWAYS = ['art', 'pkg', 'whitespace', 'docs'];
const GROUPS = {
  engine: ['fmt', 'tests'], // 引擎的测试（会顺带编引擎的 examples；评估工具冻结，不编不跑，#390）
  eval: ['evalkit'], // 评估冻结（#390）：只把评估工具编一遍，保证编得过，不跑评估、不跑它的测试
  wasm: ['wasm'], // 检查用快档的 WebAssembly
  // 网页类型检查和巡检快检。编出来的 WebAssembly 不进仓库（#391），先编快档。
  web: ['wasm', 'tsc', 'audit-coverage', 'audit'],
};
// [匹配, 归到哪几组, 说明]。'full' = 重大改动，跑整套。
// 引擎源码按层挑（#230，docs/architecture.md）：改哪一层只跑那一层往上的接口测试——`cargo test` 里有
// 战斗报告 109 场逐字节（tests/golden.rs）、
// 小游戏（tests/minigame.rs）、分层（tests/layers.rs）和各系统的性质测试，表现变没变它们就拦得住。
// 评估冻结（#390）：评估工具和评估数据改动时只编评估工具；24 小时参考轨迹和家开局轨迹都不是检查，
// 24 小时轨迹只在每日整套里出读数、不算失败；
// 网页巡检只在网页读的东西（客户端层、场景、文字、图标、网页本身）变了时跑。剩下的交给每天一次的整套
// （scripts/daily.mjs）：失败时在上一次通过和现在之间按合并二分，找出是哪个合并。
const RULES = [
  // 检查自身改了，整套跑一遍才知道它没坏。
  [/^scripts\/(check\.sh|check_plan\.mjs|doc_check\.mjs)$/, 'full', '检查脚本'],
  [/^\.github\//, 'full', '自动检查的配置'],
  // 文档：docs/ 下的一切（包括 docs/prototypes/ 里的网页草图）和任何地方的 .md。
  [/^docs\//, [], '文档'],
  [/\.md$/, [], '文档'],
  // 引擎外围：实验程序和测试只影响 cargo test 编不编得过、过不过。
  [/^engine\/(examples|tests)\//, ['engine'], '引擎的实验程序和测试'],
  // 评估工具和评估数据：评估冻结（#390，设计者 2026-12-07），只编评估工具，加引擎测试里读评估数据的几个。
  [/^engine\/(evalkit|eval)\//, ['engine', 'eval'], '评估工具和评估数据（冻结，只编）'],
  // 引擎源码，按层（l10n → kernel → data → rules → mech → client）。
  // 美术出图（engine/artkit）：网页现算的人物图用它编的 WebAssembly；它的测试逐像素对照 art/out/ 预出的图。
  [/^engine\/artkit\//, ['engine', 'wasm', 'web'], '美术出图（artkit）'],
  [/^engine\/src\/(l10n|kernel|rules|data\/grammar)\//, ['engine'], '引擎的通用层（l10n、kernel、rules、data/grammar）'],
  [/^engine\/src\/(data|mech)\//, ['engine'], '数据层和游戏层（含战斗）的代码'],
  [/^engine\/src\/client\/textui(\.rs|\/)/, ['engine'], '文字版'],
  // 客户端层的其余部分（视图、门面、wasm 绑定）是网页读的接口：另编快档 WebAssembly、跑网页检查。
  [/^engine\/src\/client\//, ['engine', 'wasm', 'web'], '客户端层（网页读的视图和绑定）'],
  [/^engine\/src\/lib\.rs$/, ['engine', 'wasm'], '引擎入口'],
  [/^engine\/Cargo\.(toml|lock)$/, ['engine', 'wasm'], '引擎的依赖和编译档'],
  // 内容数据：快速区（#389），只跑接口测试和冒烟（挑法见 testPlan）；评估冻结（#390）。
  [/^engine\/content\//, ['engine'], '内容数据'],
  // 调试场景编进 WebAssembly，巡检逐个场景走。
  [/^engine\/scenes\//, ['engine', 'wasm', 'web'], '调试场景'],
  // 文字：文字版的只进引擎；网页的给网页（cargo test 的 i18n 也读它）；其余引擎文字编进 WebAssembly、网页也显示。
  [/^locales\/[^/]+\/cli\.json$/, ['engine'], '文字版的文字'],
  [/^locales\/[^/]+\/web\.json$/, ['engine', 'web'], '网页的文字'],
  [/^locales\//, ['engine', 'wasm', 'web'], '引擎的文字'],
  // 图标只有网页读（素材登记 art 一步每档都查）。
  [/^icons\//, ['web'], '图标'],
  // 网页（WebAssembly 不进仓库，#391：网页检查前先编快档）。
  [/^web\/(src|audit)\//, ['web'], '网页'],
  [/^web\/(index\.html|tsconfig\.json|vite\.config\.ts)$/, ['web'], '网页'],
  // 网页的依赖和编 WebAssembly 的脚本：也要确认快档 WebAssembly 编得过。
  [/^web\/(package\.json|pnpm-lock\.yaml|scripts\/)/, ['wasm', 'web'], '网页依赖和编译脚本'],
  // 美术：art/out/ 是网页直接引用的图，也是 artkit 测试对照的预出图；部件、配方、色板网页拿去现算人物图。
  // 其余（注册表、出图工具）只要 art 一步。
  [/^art\/out\//, ['engine', 'web'], '网页用的美术图'],
  [/^art\/(parts|recipes)\/|^art\/palette\.txt$/, ['engine', 'web'], '美术部件、配方和色板'],
  [/^art\//, [], '美术注册表和原稿'],
  [/^scripts\/art\.mjs$/, [], '美术工具'],
  // 只在自动检查或合并后用的脚本，本地检查里没有对应的步骤。
  [/^scripts\/(pr_gate|pr_shots|trial|daily)\.mjs$/, [], '合并请求、试玩页和每日整套的脚本'],
  // 代理的共享设置（权限白名单等，#317）：不编不跑，只影响代理会话。
  [/^\.claude\//, [], '代理的共享设置'],
  // 其余一律整套（没登记的新路径）。拿不准的路径宁可归整套。
];

// 引擎测试挑哪几块（#310 按模块挑；#389 快慢分区，设计者 2026-12-07）。先把整个工作区的测试都编一遍
// （`cargo test --no-run --workspace`，增量编译十秒上下，编不过的测试、实验程序都拦得住），再只跑挑出来的。
// 快慢分区：玩法没定型，只给“期望以后固定的部分”（固定区）写死测试，快速迭代的部分（快速区）只要编得过加冒烟。
//   - 固定区：引擎层 kernel、本地化 l10n、规则层 rules、数据层的通用部分 data/grammar、战斗 mech/battle、
//     美术出图 artkit。它们的测试见 FIXED_TESTS、FIXED_LIB。
//   - 快速区：游戏层的其余部分（mech/ 除了 battle）、数据层其余、客户端层（视图、门面、文字版）、内容数据、
//     调试场景、文字、网页界面。只跑接口测试 + 冒烟（tests/smoke.rs：开一局、走几个小时、出画面）。
//     快速区的测试文件（tests/ 里不在 FIXED_TESTS 的）还在、还要编得过，但默认不跑；改了哪个就跑哪个。
//   - 接口测试，每次都跑：战斗报告 109 场逐字节（tests/golden.rs）、分层（tests/layers.rs）、冒烟。评估工具冻结
//     （#390），不跑。
//   - 改了固定区 engine/src/<层>/<模块> 的：库里这个模块的单元测试（`--lib -- <层>::<模块>::`），加上固定区测试
//     文件里提到这个模块的。
//   - 整套（每日、检查脚本自己改了）只跑固定区的全部测试加冒烟（设计者 2026-12-07“每日先只跑引擎层”）：
//     随机走查（tests/invariants.rs）和快速区的测试文件都不跑。
// 没挑上的固定区测试进 check.sh 的抽查候选。
const CORE_TESTS = ['test:golden', 'test:layers', 'test:smoke'];
const FIXED_TESTS = [
  ...CORE_TESTS,
  'test:minigame', // 规则层原样拿给另一个小游戏用
  'test:bridge_letter',
  'test:events',
  'test:market',
  'test:npc_town',
  'test:rules_parts', // 规则层零件各自的性质测试
  'test:plots',
  'test:tactics',
  'test:i18n',
  'pkg:artkit',
];
const FIXED_LIB = ['data::grammar::', 'kernel::', 'l10n::', 'mech::battle::', 'rules::'];
const FIXED_SRC = /^engine\/src\/(l10n|kernel|rules|data\/grammar|mech\/battle)\//;
const fixedPlan = () => ({ all: false, picked: [...FIXED_TESTS].sort(), filters: [...FIXED_LIB] });
const OTHER_TESTS = [
  // [匹配, 要跑的测试, 说明]；没写在这里、也不是 engine/src、engine/tests 的引擎输入跑固定区全部。
  // 内容数据、文字、场景都是快速区：接口测试 + 冒烟就够；文字另跑 i18n（只查固定区的文字棘轮和 key 对不对得上）。
  [/^engine\/content\//, []],
  [/^locales\//, ['test:i18n']],
  [/^engine\/scenes\//, []],
  [/^engine\/examples\//, []],
  [/^engine\/(evalkit|eval)\//, []],
  [/^engine\/artkit\/|^art\//, ['pkg:artkit']],
  [/^engine\/tests\/(golden|overlay)\//, ['test:golden']],
];
let testFiles;
function testSources() {
  if (!testFiles) {
    testFiles = new Map();
    for (const f of readdirSync('engine/tests')) {
      if (f.endsWith('.rs')) testFiles.set(f.slice(0, -3), readFileSync(`engine/tests/${f}`, 'utf8'));
    }
  }
  return testFiles;
}
function testPlan(files) {
  const picked = new Set(CORE_TESTS);
  const filters = new Set();
  const fixedFiles = new Set(FIXED_TESTS.filter((t) => t.startsWith('test:')).map((t) => t.slice(5)));
  for (const f of files) {
    let m;
    if ((m = f.match(/^engine\/src\/(.+)\.rs$/))) {
      const segs = m[1].split('/').filter((x) => x !== 'mod');
      if (segs.length === 1 && segs[0] === 'lib') return fixedPlan();
      if (!FIXED_SRC.test(f)) continue; // 快速区：接口测试 + 冒烟
      const key = segs.slice(0, 2);
      filters.add(`${key.join('::')}::`);
      const leaf = key[key.length - 1];
      const re = new RegExp(`(::|\\{|,)\\s*${leaf}\\b|\\b${leaf}::`);
      for (const [name, src] of testSources()) {
        if (fixedFiles.has(name) && (name === leaf || re.test(src))) picked.add(`test:${name}`);
      }
    } else if ((m = f.match(/^engine\/tests\/([^/]+)\.rs$/))) {
      // 删掉的测试文件没有可跑的
      if (existsSync(f)) picked.add(`test:${m[1]}`);
    } else if (/^engine\//.test(f) || /^locales\//.test(f) || /^art\//.test(f)) {
      const rule = OTHER_TESTS.find(([re]) => re.test(f));
      if (!rule) return fixedPlan();
      for (const t of rule[1]) picked.add(t);
    }
  }
  return { all: false, picked: [...picked].sort(), filters: [...filters].sort() };
}
// 给 check.sh 的一行：all，或者空格分开的 test:<文件>、pkg:<包>、lib:<过滤>。
function testLine(t) {
  if (!t) return '';
  if (t.all) return 'all';
  return [...t.picked, ...t.filters.map((x) => `lib:${x}`)].join(' ');
}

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
  return { steps: ALL.filter((s) => want.has(s)), full, why, tests: want.has('tests') ? testPlan(files) : null };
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
  result = { steps: [...ALL], full: [], tests: fixedPlan() };
} else {
  result = plan(files);
  const head = `挑检查：相对 ${base ? base.slice(0, 7) : '给定列表'} 改了 ${files.length} 个文件`;
  if (result.full.length) result.tests = fixedPlan();
  if (result.full.length) {
    const shown = result.full.slice(0, 5).join('、') + (result.full.length > 5 ? ` 等 ${result.full.length} 个` : '');
    console.error(`${head}；${shown} 属于重大改动，跑整套。`);
  } else if (!files.length) {
    console.error(`${head}，只跑每档都有的几步。`);
  } else {
    const parts = [...result.why].map(([k, n]) => (n ? `${k} ${n} 个` : k)).join('，');
    console.error(`${head}（${parts}），跳过：${ALL.filter((s) => !result.steps.includes(s)).join(' ') || '无'}。`);
    if (result.tests && !result.tests.all) console.error(`  引擎测试只跑：${testLine(result.tests)}（固定区其余的进抽查候选）。`);
  }
}
console.log(result.steps.join(' '));
console.log(base || '');
console.log(testLine(result.tests));
// 第四行：固定区的全部测试（check.sh 的整套、引擎档按它跑，抽查从里面没挑上的抽）。
console.log(testLine(fixedPlan()));
if (args.includes('--github') && process.env.GITHUB_OUTPUT) {
  const has = (s) => (result.steps.includes(s) ? '1' : '');
  const out = {
    steps: result.steps.join(' '),
    rust: has('tests') || has('wasm'),
    wasm: has('wasm'),
    web: has('tsc') || has('audit'),
    audit: has('audit'),
    // 按改动跳过了检查、会抽查的：自动检查里也装上 Rust 和网页依赖，抽查才抽得到测试和类型检查（#310）。
    spot: result.steps.length > ALWAYS.length && result.steps.length < ALL.length ? '1' : '',
  };
  appendFileSync(process.env.GITHUB_OUTPUT, Object.entries(out).map(([k, v]) => `${k}=${v}\n`).join(''));
}
