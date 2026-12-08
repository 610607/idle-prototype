#!/usr/bin/env node
// 每日整套（#230，docs/workflow.md“每日整套”）：合并请求只跑按层挑出的检查，整套每天在 main 上跑一次兜底。
// 失败时在上一次这一部分通过的提交和现在之间，按合并逐个二分（main 上每个提交是一个合并），找出第一个让它
// 失败的合并，结果写进跟踪帖“每日整套检查”（每次一条评论），值班代理看帖处理。
//   node scripts/daily.mjs engine    只查引擎层（scripts/check.sh engine：格式、固定区的全部测试加冒烟、评估工具
//                                     编一遍）。设计者 2026-12-07“每日先只跑引擎层”：网页（WebAssembly、类型检查、
//                                     巡检）、随机走查、快速区的测试文件、24 小时参考轨迹都先不跑（快慢分区 #389）。
//                                     结果和机器无关，在 GitHub 的定时任务里跑（.github/workflows/daily.yml）。
//   node scripts/daily.mjs audit     网页巡检全检 + React 开发版各一遍。暂停中（同上）：每日定时的云端会话已停，
//                                     脚本留着，网页定型后再开。
//   --no-post      只打印，不写跟踪帖（本地试用）
//   --no-bisect    失败了也不二分
//   --since <提交>  二分的起点（默认从跟踪帖里找上一次这一部分通过的提交）
// 二分时逐个检出提交（git checkout --detach），跑完回到原来的提交；工作区要干净。
// 要 gh（GH_TOKEN）能读写 issue。退出码：通过 0，失败 1（二分结果在跟踪帖里）。
import { execFileSync, spawnSync } from 'node:child_process';
import { mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const REPO = process.env.REPO || '610607/idle-prototype';
const TITLE = '每日整套检查';
const args = process.argv.slice(2);
const part = args[0];
const has = (f) => args.includes(f);
const flag = (f) => {
  const i = args.indexOf(f);
  return i >= 0 ? args[i + 1] : null;
};
if (!['engine', 'audit'].includes(part)) {
  console.error('用法：node scripts/daily.mjs engine|audit [--no-post] [--no-bisect] [--since <提交>]');
  process.exit(2);
}
const root = execFileSync('git', ['rev-parse', '--show-toplevel'], { encoding: 'utf8' }).trim();
process.chdir(root);
const git = (...a) => execFileSync('git', a, { encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] }).trim();
const gh = (...a) => execFileSync('gh', ['api', ...a], { encoding: 'utf8', maxBuffer: 64 << 20 }).trim();

// 二分时逐项重跑失败的步骤。命令写在这里、不调 check.sh 的档：二分会检出这份脚本出现之前的旧提交。
// 和 scripts/check.sh 里同名步骤的命令保持一致。
const STEP = {
  art: 'node scripts/art.mjs check',
  docs: 'node scripts/doc_check.mjs --all',
  fmt: 'cd engine && cargo fmt --check',
  // 固定区的测试（和 scripts/check_plan.mjs 的 FIXED_TESTS、FIXED_LIB 一致）。二分会检出旧提交，没有的测试文件跳过。
  tests:
    'cd engine && a=(); for t in golden layers smoke minigame bridge_letter events market npc_town rules_parts plots tactics i18n; do ' +
    '[ -f tests/$t.rs ] && a+=(--test $t); done; cargo test --profile fast --workspace --exclude evalkit "${a[@]}" && ' +
    'cargo test --profile fast -p artkit && cargo test --profile fast -p idle_engine --lib -- data::grammar:: kernel:: l10n:: mech::battle:: rules::',
  // 旧评估工具 12-08 删了（#453）；二分检出更早的提交时还在，照旧编一遍。
  evalkit: 'cd engine && if [ -d evalkit ]; then cargo test --profile fast -p evalkit --no-run; fi',
  wasm: 'cd web && npm run -s wasm:check',
  tsc: 'cd web && npx tsc --noEmit -p .',
  'audit-coverage': 'cd web && node audit/coverage_test.mjs',
  // audit 那一部分（暂停中）：巡检全检和 React 开发版。WebAssembly 不进仓库（#391），先现编快档。
  audit: 'cd web && npm run -s wasm:check && node audit/run.mjs',
  'react-dev': 'cd web && npm run -s wasm:check && node audit/run.mjs --react-dev',
};
// 二分重跑不了的（只看提交本身、和别的提交无关的）：pkg、whitespace。
const BISECTABLE = (s) => s in STEP;

function run(cmd, env = {}) {
  const t0 = Date.now();
  const r = spawnSync('bash', ['-c', cmd], { encoding: 'utf8', env: { ...process.env, ...env }, maxBuffer: 256 << 20 });
  const out = (r.stdout || '') + (r.stderr || '');
  return { ok: r.status === 0, out, secs: Math.round((Date.now() - t0) / 1000) };
}


// 跑一遍这一部分（only = 只跑这几项）；返回失败的项和输出尾巴。
function check(only) {
  let failed = [];
  let tail = '';
  let secs = 0;
  if (!only && part === 'engine') {
    const r = run('scripts/check.sh engine', { CHECK_SPOT: '0' });
    failed = [...r.out.matchAll(/^([a-z-]+)=(\d+) \(/gm)].filter((m) => m[2] !== '0').map((m) => m[1]);
    if (!r.ok && !failed.length) failed.push('check.sh');
    return { failed, tail: r.out.split('\n').slice(-60).join('\n'), secs: r.secs };
  }
  for (const name of only || ['audit', 'react-dev']) {
    const r = run(STEP[name], { INV_SCENE_STEPS: process.env.INV_SCENE_STEPS || '12' }); // 和 check.sh all 一样
    secs += r.secs;
    if (!r.ok) {
      failed.push(name);
      tail += `--- ${name}\n${r.out.split('\n').slice(-40).join('\n')}\n`;
    }
  }
  return { failed, tail, secs };
}

function trackingIssue() {
  const found = JSON.parse(gh('-X', 'GET', `repos/${REPO}/issues`, '-f', 'state=open', '-f', 'per_page=100', '-f', 'labels=区域:评估'))
    .find((i) => i.title === TITLE && !i.pull_request);
  if (found) return found.number;
  const body = [
    '每日整套的结果帖（#230，`scripts/daily.mjs`，`docs/workflow.md`“每日整套”）。每次跑完在这里回一条：',
    '通过的记下提交号（下一次二分的起点），失败的写哪几步失败、二分出的第一个坏合并。',
    '',
    '值班代理看到失败：找到那个合并的作者或接手修；有意改了玩法的，在新的合并请求里重记基线。',
  ].join('\n');
  return JSON.parse(gh(`repos/${REPO}/issues`, '-f', `title=${TITLE}`, '-f', `body=${body}`, '-f', 'labels[]=区域:评估')).number;
}

// 跟踪帖里上一次这一部分通过的提交（评论里的标记 <!-- daily:<部分>:ok <提交> -->）。
function lastGreen(issue) {
  let page = 1;
  let sha = null;
  for (;;) {
    const cs = JSON.parse(gh('-X', 'GET', `repos/${REPO}/issues/${issue}/comments`, '-f', 'per_page=100', '-f', `page=${page}`));
    for (const c of cs) {
      const m = c.body.match(new RegExp(`<!-- daily:${part}:ok ([0-9a-f]{40}) -->`));
      if (m) sha = m[1];
    }
    if (cs.length < 100) return sha;
    page++;
  }
}

// 第一个坏的合并：from（通过）到 head（失败）之间的提交，二分。每一步只跑失败的那几项。
function bisect(from, head, failed) {
  const list = git('rev-list', '--reverse', '--first-parent', `${from}..${head}`).split('\n').filter(Boolean);
  if (!list.length) return { list, bad: null };
  let lo = -1; // 已知通过的下标（-1 = from）
  let hi = list.length - 1; // 已知失败的下标
  const steps = [];
  try {
    while (hi - lo > 1) {
      const mid = (lo + hi) >> 1;
      git('checkout', '-q', '--detach', list[mid]);
      const r = check(failed);
      steps.push(`${list[mid].slice(0, 7)} ${r.failed.length ? '失败' : '通过'}（${r.secs} 秒）`);
      if (r.failed.length) hi = mid;
      else lo = mid;
    }
  } finally {
    if (branch) git('checkout', '-q', branch);
    else git('checkout', '-q', '--detach', head);
  }
  return { list, bad: list[hi], steps };
}

const head = git('rev-parse', 'HEAD');
let branch = '';
try {
  branch = git('symbolic-ref', '-q', '--short', 'HEAD');
} catch {}
if (git('status', '--porcelain', '--untracked-files=no')) {
  console.error('工作区有没提交的改动，每日整套要在干净的检出上跑。');
  process.exit(2);
}
const post = !has('--no-post');
const issue = post ? trackingIssue() : null;
const date = new Date().toISOString().slice(0, 10);
const first = check(null);
// 24 小时参考轨迹的读数停了（评估冻结 #390，每日只跑引擎层 #389）。
// 规则层的性能读数（底座线第 7 项，examples/rules_bench.rs）：只记下来，不设门槛。
function benchReading() {
  if (part !== 'engine') return '';
  const r = run('cd engine && cargo run -q --profile fast --example rules_bench -- --json');
  const line = r.out.trim().split('\n').pop();
  try {
    const ms = JSON.parse(line);
    return '性能读数（毫秒，255×255 图）：' + Object.entries(ms).map(([k, v]) => `${k} ${v}`).join('，') + '。';
  } catch {
    return '性能读数没跑出来。';
  }
}
const reading = benchReading();
let body;
if (!first.failed.length) {
  body = `${date} **${part}** 通过：\`${head.slice(0, 7)}\`（${first.secs} 秒）。${reading}\n\n<!-- daily:${part}:ok ${head} -->`;
} else {
  const lines = [`${date} **${part}** 失败：\`${head.slice(0, 7)}\`，失败的步骤：${first.failed.join('、')}（${first.secs} 秒）。`, ''];
  const given = flag('--since') || (issue ? lastGreen(issue) : null);
  const since = given ? git('rev-parse', given) : null;
  if (has('--no-bisect')) {
    lines.push('没有二分（--no-bisect）。');
  } else if (!since) {
    lines.push('跟踪帖里还没有这一部分通过的记录，没法二分；修好以后从这一次开始记。');
  } else {
    const redo = first.failed.filter(BISECTABLE);
    if (redo.length < first.failed.length) lines.push(`${first.failed.filter((f) => !BISECTABLE(f)).join('、')} 只看现在这个提交，不二分。`);
    const b = redo.length ? bisect(since, head, redo) : { list: [], bad: null };
    const subj = (c) => git('log', '-1', '--format=%h %s', c);
    lines.push(`上一次通过：\`${since.slice(0, 7)}\`；之后 ${b.list.length} 个合并：`);
    for (const c of b.list) lines.push(`- ${c === b.bad ? '**第一个坏的** ' : ''}${subj(c)}`);
    if (b.steps?.length) lines.push('', `二分：${b.steps.join('；')}`);
  }
  if (reading) lines.push(reading);
  lines.push('', '<details><summary>输出的最后几行</summary>', '', '```', first.tail.slice(-6000), '```', '</details>');
  body = lines.join('\n');
}
console.log(body);
if (post) {
  const f = join(mkdtempSync(join(tmpdir(), 'daily-')), 'body.md');
  writeFileSync(f, body);
  gh(`repos/${REPO}/issues/${issue}/comments`, '-F', `body=@${f}`, '--silent');
  console.error(`已写进 #${issue}`);
}
process.exit(first.failed.length ? 1 : 0);
