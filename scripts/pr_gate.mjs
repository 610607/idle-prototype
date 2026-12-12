#!/usr/bin/env node
// 合并请求的自动关卡（docs/workflow.md）：关联了 issue、没越出 issue 的区域、没带编出来的 WebAssembly。
// 自动检查里跑（.github/workflows/check.yml 的 gate）：读 PR_BODY、BASE_SHA、HEAD_SHA、REPO，用 gh 读 issue。
// 本地试：PR_BODY='Refs #79' BASE_SHA=origin/main HEAD_SHA=HEAD REPO=610607/idle-prototype node scripts/pr_gate.mjs
import { execFileSync } from 'node:child_process';

const sh = (cmd, args) => execFileSync(cmd, args, { encoding: 'utf8' }).trim();
const { PR_BODY = '', BASE_SHA, HEAD_SHA, REPO } = process.env;

// 每个区域标签管哪些路径。一个 issue 可以带几个区域。
const AREAS = {
  '区域:引擎': ['engine/'],
  '区域:文字版': ['engine/src/client/', 'engine/examples/', 'engine/tests/'],
  '区域:评估': ['engine/eval/', 'engine/tests/', 'scripts/', '.github/', '.claude/', '.gitignore', 'web/audit/', 'web/scripts/'],
  '区域:网页': ['web/'],
  '区域:美术': ['art/', 'icons/', 'scripts/art.mjs', 'web/public/', 'web/src/assets/'],
  '区域:文档': ['docs/'],
  '区域:原型': ['prototypes/'],  // dungeon 分支上的原型（#620）
};
// 谁都会顺带动到的：文档、文字、参考轨迹和基线、根目录的说明、存档的旧代码（archive/，不编译）。
const SHARED = [/^docs\//, /^archive\//, /^locales\//, /^engine\/eval\//, /^web\/audit\/baseline\.json$/, /^art\/registry\.json$/, /^[^/]+\.md$/];

const problems = [];
const files = sh('git', ['diff', '--name-only', `${BASE_SHA}...${HEAD_SHA}`]).split('\n').filter(Boolean);

// 编出来的 WebAssembly 不进仓库（#391，.gitignore），强行加进来的也拦。
const added = sh('git', ['diff', '--name-only', '--diff-filter=d', `${BASE_SHA}...${HEAD_SHA}`]).split('\n').filter(Boolean);
const pkg = added.filter((f) => /^web\/src\/(engine|art)\/pkg\//.test(f));
if (pkg.length) problems.push('带了编出来的 WebAssembly（web/src/engine/pkg/、web/src/art/pkg/）：它们不进仓库，从分支里去掉。');

const nums = [...PR_BODY.matchAll(/\b(?:Refs|Closes|Fixes)\s+#(\d+)/gi)].map((m) => m[1]);
if (!nums.length) {
  problems.push('说明里没有关联 issue：写一行 `Refs #号`（玩家看得到的改动）或 `Closes #号`（纯内部的活）。没有 issue 的活先开一个。');
} else {
  const allowed = [];
  for (const n of new Set(nums)) {
    const issue = JSON.parse(sh('gh', ['api', `repos/${REPO}/issues/${n}`]));
    const labels = issue.labels.map((l) => l.name);
    if (issue.pull_request) problems.push(`#${n} 是合并请求，不是 issue。`);
    if (issue.state !== 'open') problems.push(`#${n} 已经关了：重新打开，或另开一个 issue。`);
    if (labels.includes('等设计者定')) problems.push(`#${n} 带“等设计者定”：设计者定之前不动代码。`);
    const areas = labels.filter((l) => l in AREAS);
    if (!areas.length) problems.push(`#${n} 没有“区域”标签：给它加上。`);
    for (const a of areas) allowed.push(...AREAS[a]);
  }
  const outside = files.filter(
    (f) => !/^web\/src\/(engine|art)\/pkg\//.test(f) && !SHARED.some((re) => re.test(f)) && !allowed.some((p) => f.startsWith(p)),
  );
  if (outside.length) {
    problems.push(
      `改动越出了 issue 的区域：\n${outside.map((f) => `    ${f}`).join('\n')}\n  确实要动的，给 issue 加上对应的区域标签（先看那个区域有没有别人在做）；顺手改的，拆出去另开 issue。`,
    );
  }
}

if (problems.length) {
  console.log('合并请求关卡没过：');
  for (const p of problems) console.log(`- ${p}`);
  process.exit(1);
}
console.log(`关卡通过：关联 #${[...new Set(nums)].join('、#')}，${files.length} 个文件都在区域内。`);
