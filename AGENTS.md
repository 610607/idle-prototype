# 项目约定

这份文件给所有在这个仓库里干活的代理看（`CLAUDE.md` 只是指到这里）。先读完“协作”一节再动手。状态怎么走、合并请求怎么分级、审查看什么，细则在 `docs/workflow.md`。

## 协作（多个代理同时干活）

- **活都在 GitHub 的 issue 里**，按里程碑排。开工前先认领：把 issue 指派给自己，或留一句“我在做”并写上分支名；已经有人认领的不碰。没有 issue 的活，先开一个 issue 再做。
- **带“等设计者定”标签的 issue 不动手**：可以在 issue 里写方案、列选项，但不改代码。玩法和界面上的决定归设计者（仓库所有者）；拿不准的在 issue 里问，不自己定。
- **一个区域同时只让一个代理改**：issue 上有“区域”标签（引擎、网页、文字版、评估、美术、文档）。认领前看一眼同一区域有没有别人正在做的 issue 或没合的合并请求；有就换一个，或在那边留言商量先后。引擎内部、网页内部最容易冲突。
- **在自己的分支上做，开合并请求**，不直接推 `main`。分支名 `<代理名>/<issue 号>-<短说明>`。合并请求里写：关联哪个 issue（玩家看得到的改动写 `Refs #号`，合并后 issue 进“待试玩”、设计者确认后才关；纯内部的活写 `Closes #号`）、改了什么、自己拿主意的地方、`scripts/check.sh` 的结果（最后几行，带“跑了：…”）、界面改动附手机宽度的截图。
- **合并由 grokbot 或 Claude Code 来做**。grokbot（Idle Bot）和 Claude Code 在这个仓库的工作流里权限最高，两人平级，不是上下级。现在值班的是 grokbot（见 `docs/workflow.md`“谁在值班”）。自动检查过了、审查过了才合。除这两人以外的代理不合并自己或别人的合并请求，不关 issue（合并时自动关），不改里程碑和别人的 issue。
- **编出来的 WebAssembly 不进仓库**（#391）：`web/src/engine/pkg/`、`web/src/art/pkg/`（`engine/artkit` 编的美术出图）都在 `.gitignore` 里，谁都不提交，合并后也不用重编提交。要看网页就自己编：`npm run wasm:check`（在 `web/`，快档，开发和检查用）或 `npm run wasm`（release，试玩页用；两个都会顺带编美术出图那份）。`scripts/check.sh` 的网页检查前会先编快档；`node scripts/trial.mjs` 自己编 release。
- **巡检基线**（`web/audit/baseline.json`）：有意改动后在自己的分支里重记并提交，合并请求里写明为什么变了。和别的分支冲突时由 grokbot 或 Claude Code 在合并时重记。
- **项目 skill**（#593、#597、#599）：常做的几类活写在 `.claude/skills/<名字>/SKILL.md`，开工时照做。现有：`merge-and-trial`（合并到试玩页）、`proposal`（方案和调研）、`zh-writing`（中文文字）、`incremental-proto`（增量原型）、`playtest`（试玩）、`art-assets`（美术出图）、`web-perf`（网页流畅度）、`tuning`（打磨机制和数值）。
- **仓库拆开了**（设计者 2026-12-13）：tower 在 `610607/dungeon-tower`，美术流程在 `610607/art-tools`（素材包和母图在 Google Drive `/game/art`），引擎的通用层在 `610607/engine`。这个仓库留作备份，什么都不删（设计者 2026-12-13）：`prototypes/dungeon-tower` 和 `engine/` 里的通用层都原样留着，但不再往里改，tower 的活去它自己的仓库开 issue，通用层的改动去引擎仓库。RPG 线（搁置）和地城卡包版 `prototypes/dungeon`（搁置）还在这里。截图、画稿、草图放项目文件夹，不进仓库。
- 一个合并请求只做一个 issue 的事，尽量小。顺手看到的别的问题另开 issue，不夹带。
- 设计决定以 `docs/` 里的设计文档为准（界面看 `docs/design-v2-ui.md`，美术看 `docs/art-style.md`，引用和元件看 `docs/ref-contract.md`）。issue 里的要求和文档冲突时，在 issue 里指出来，不自己挑一边。

## 分层（docs/architecture.md）

- 引擎源码分六层：本地化 `l10n` → 引擎 `kernel` → 数据 `data` → 规则 `rules` → 游戏 `mech` → 客户端 `client`，每层只用前面的层，`tests/layers.rs` 会拦。战斗在游戏层里自成一块（`mech/battle/`），只用自己和规则层以下：只管一场战斗（输入、规则书进，战报出），不认识局面和格子；回合骨架是规则层的 `rules::turns`（通用的回合制，不只给战斗用）。
- 引擎层、数据层的通用部分 `data/grammar/`（条件式、事件、动词登记表的格式）和规则层 `rules/`（事件总线、条件式的读法、动词执行表、“每隔多久”、容器的读写）不认识这个游戏，别的游戏能原样拿去用（`tests/minigame.rs` 就是一个）：这三块里不写这个游戏的内容 id、资源、属性、标签名和类型，`rules/`、`data/grammar/` 只用 `data::grammar`，不用数据层的其余部分；游戏要的东西给一个 trait 让游戏实现（量、事件、动词是游戏自己的枚举，实现 `data::grammar::Vocab`、`Kind`、`Verb`）。`tests/layers.rs` 会拦。
- 新内容只改数据层：`content/*.json` + `locales/`，效果用句式写（什么时候、条件、对谁、做什么、代价，`data/sentence.rs`）；句式表达不了才加一种时机、条件或结果（数据层枚举 + 游戏层执行它）。
- 游戏层没有特例：不写死内容 id（要按名字认的登记在 `data/hooks.rs`），不按 key 前缀或定义 id 判断“这是什么”，要区分就给定义加接口块或类别标签；`tests/layers.rs` 和 `tests/everything.rs` 会拦。
- 引擎层（时钟、存档信封、随机、几何、实体表和容器）尽量不动。局面里的东西都是实体，放在容器里；能不能放只走 `Cycle::fits`（位置空不空在 `rules::place`，容器收什么在 `mech/query.rs`），读写走 `mech/query.rs`。新的定时机制优先写成“每隔多久”的句式（`rules::sched` 定时刻，`mech/timed.rs` 执行；按时刻排的一件件事用 `rules::sched::Schedule`），不行再在系统自己的文件里写一个 `Beat`，登记到 `mech/registry.rs` 的 `BEATS`（`mech/sim.rs` 的 `Timeline` 实现只是按这张表折叠）。

## 文字和图像资源（docs/i18n.md）

- 写玩家看得到的文字（以及方案页、报告）先看 `docs/writing.md`：按 RPG 惯例说，只写效果，短，不要 AI 腔。
- 玩家看得到的文字只放在 `locales/<语言>/*.json`，代码里用 `t!("key", 参数 = 值)` 取；内容数据（`engine/content/*.json`）只放 id 和数字；图标只按 id 引用（`icons/pixel/<id>.txt`），图里不画字。
- 文字里不写数字：数值从 `engine/content/balance.json` 或内容数据当参数传（网页用 `game.balance`），代码里的这类常数也放进 `balance.json`。快慢分区（#389）以后拦这两条的测试（`runtime_text_quotes_no_numbers`、机制数字棘轮 `mechanics_numbers_only_go_down`）先停了（`#[ignore]`），规矩照旧，写的时候自己守。
- 存档不存渲染好的句子：要存的文字用 `txt!` 存 key 和参数，key 放 `events.json`；生成的名字存名字池下标。
- 快速迭代期不写存档迁移：存档结构或 `events.json` 的 key 名变了，就把 `SAVE_VERSION` 加一，旧存档直接作废。
- 挪文字前后各跑一次 `cargo run --profile fast --example text_snapshot -- <文件>`（网页是 `node scripts/text_dump.mjs <文件>`，在 `web/`），两次输出必须逐字一致。
- 网页用 `web/src/i18n.ts` 的 `t('key', { 参数 })` / `tn()`，文字放 `locales/<语言>/web.json`。
- 新代码不新增写死的文字。`cargo test` 里的 `i18n` 测试是棘轮：文件里的中文串变多会失败；挪走以后用 `I18N_BLESS=1 cargo test --profile fast --test i18n` 记下新基线。快慢分区（#389）以后棘轮只比固定区的文件。

- 美术素材先登记再使用：所有素材登记在 `art/registry.json`（工具 `node scripts/art.mjs check|todo|scan`，`scripts/check.sh` 会查）。缺图、借用了别的图、或用代码临时画了一个，在同一个改动里登记一条（状态 `missing` / `borrowed` / `placeholder`）；到位后改成 `ready`。画法和规格照 `docs/art-style.md`。

## 文字版（textui）跟着功能一起改

- 文字版是和网页并列的客户端，给 LLM 试玩用（docs/llm-playtest.md）：逻辑在 `engine/src/client/textui.rs`，文字在 `locales/<语言>/cli.json`，`engine/examples/agent_cli.rs` 只是命令行外壳。加了新命令、新的玩家可见信息或预测，同一个改动里也要让文字版看得到、做得到；网页上有、文字版没有的信息会让试玩结论失真。
- 新命令不改文字版编译不过：`textui::reach` 没有兜底分支，要决定它进菜单、只走 `--json`、自动做还是轮回之间；`textui::samples` 和 `cli.cmd.<命令>` 的说明由测试检查有没有漏。
- 改完跑一遍：`cargo run --profile fast --example agent_cli -- new /tmp/t.json 0`，再 `do /tmp/t.json 1 --wait 4`，确认新东西出现在局面或菜单里。

## 数值评估（暂无评估工具，#390、#453）

- 玩法没定型前不做评估（设计者 2026-12-07）。旧评估工具 `engine/evalkit`（参考机器人、指标、评估程序）跟着旧玩法删了（设计者 2026-12-08）；`engine/eval/` 只剩网页读的爽点分级 `payoff_classes.json`。
- 最小环（据点 + 小镇 + 地下城）跑通后，按新玩法重写设计目标，再按新玩法另做评估工具（旧的做法见 `docs/balance-eval.md`，已过时）。
- 价格测试 `engine/tests/eval_prices.rs` 已在快慢分区 #389 里去掉，新特质、装备、条令不用补价格。
- LLM 和其他模型试玩照旧走会话协议（`agent_cli session`，见 `docs/eval-interface.md`）。

## 子代理

- 同时运行的子代理最多 3 个，后台的也算，workflow 里的也算。要跑更多（比如多局 LLM 试玩），分批：一批全部结束再开下一批。
- 子代理的模型最高用 opus，不用比它更高一档的；简单的活用更低的档。

## 提交

- 走分支和合并请求，见最上面“协作”一节；不直接推 `main`。
- 提交说明用中文，说清做了什么、为什么。

## 检查

- **快慢分区**（#389，设计者 2026-12-07）：玩法没定型，只给期望以后固定的部分写死测试。**固定区** = 引擎层 `kernel`、本地化 `l10n`、规则层 `rules`、数据层通用部分 `data/grammar`、战斗 `mech/battle`、美术出图 `artkit`（加存档信封，在 `kernel` 里）；测试是 `scripts/check_plan.mjs` 的 `FIXED_TESTS`、`FIXED_LIB`。**快速区** = 游戏层其余、数据层其余、客户端层（含文字版）、内容数据、调试场景、文字、网页界面：只要编得过加冒烟（`tests/smoke.rs`：开一局、走几个小时、出画面、存读档）。快速区的测试文件留着、要编得过，默认不跑，改了哪个跑哪个；快速区新功能不用补测试。棘轮只管固定区。
- 检查一条命令：`scripts/check.sh`。它按改动挑检查（和 `origin/main` 的分叉点比，含没提交的改动；对应表在 `scripts/check_plan.mjs`），**引擎测试按模块挑**（#230、#310）：先把全部测试和实验程序做一遍类型检查（`cargo check`，编不过照样拦），再只编、只跑接口测试（109 场战斗报告逐字节、分层、冒烟，改动前后表现变没变它们拦得住）和改动的固定区模块相关的测试（库里这个模块的单元测试、提到这个模块的固定区测试文件）；快速区的改动只跑接口测试；随机走查（`tests/invariants.rs`）先不跑。不跑网页巡检。各路径挑什么：引擎的通用层（`l10n`、`kernel`、`rules`、`data/grammar`）、数据层和游戏层的代码、文字版、实验程序和测试只跑格式和测试；客户端层的其余部分（视图、门面、wasm 绑定）、调试场景、引擎文字另编快档 WebAssembly、跑类型检查和巡检快检；只动了网页只跑类型检查和巡检快检；只动了文档只查链接和格式；检查脚本自身、自动检查配置和表里没有的路径跑整套。按改动跳过的检查里（含没挑上的固定区测试），最后再随机抽几小块跑，总用时封顶在整套的一成，自动检查里也抽（抽到的先编好再计时）。检查用的 WebAssembly 编到 `engine/target/web`，和引擎测试同时编；自动检查缓存整个引擎编译结果（#412）；抽查失败时按打印的 `CHECK_SEED=…` 重跑同样的抽法，再把漏的依赖补进表里。**每天在 `main` 上只跑一次引擎层兜底**（`scripts/check.sh engine`：格式、固定区全部测试加冒烟；`scripts/daily.mjs`，见 `docs/workflow.md`“每日整套”；设计者 2026-12-07“每日先只跑引擎层”，网页检查、巡检、随机走查先不跑）：失败时按合并二分，找出是哪个合并。`scripts/check.sh all` 强制全部步骤（引擎测试也只跑固定区）。开合并请求前、往合并请求里追加提交前必须过一次，子代理也用它，不要自己拼一套代替它，也不要为了少跑而手选档（`web`、`docs` 两档还在，按改动本该多跑时会提醒）。合并请求说明里贴的最后几行带“跑了：…”，审查的人据此看跑了哪几步。
- **前后表现一致怎么算**：不改玩法的改动（重构、提速、算子化），`cargo test` 里的战斗报告逐字节对照过了就算前后一致，可以合；文字快照、巡检全检暂时没人跑（每日只跑引擎层），改文字、改网页的自己按上面的办法对照。每日整套查出变了，按二分找到的合并回头修（不是有意的就修回去；是有意的，在新的合并请求里重记并写明原因）。有意改玩法的，在自己的分支里重记战斗报告（变了的话）；评估冻结期间参考轨迹都不用重记。
- 改的过程中只跑和改动相关的那一小块，不用每次都跑整套：引擎 `cargo test --profile fast --test <文件>`（在 `engine/`）；网页 `npx tsc --noEmit -p .` 加 `node audit/run.mjs --scenes <场景> --vp phone`（在 `web/`，一个场景约半分钟）。每个合并请求会自动跑一遍（`.github/workflows/check.yml`）；自动检查里网页巡检那一步只作参考（机器上的字体不同，结果可能有出入），以本地和审查时跑的为准。
- 测试一律用 `--profile fast` 编译和运行（`cargo test --profile fast`）；`--release` 那一档是给 WebAssembly 的，单线程做全程序优化，编一次要几分钟。两档算出来的结果相同。
- 引擎：`cargo fmt`、`cargo test`（在 `engine/`）。
- 改了引擎要重编 WebAssembly，网页才看得到：`npm run wasm:check`（在 `web/`，检查用的快档，`scripts/check.sh` 也编这一档）。`pkg/` 不进仓库（#391），`npm run dev` 前没有它会提示先编。
- 网页：`npx tsc --noEmit -p .`（在 `web/`）。
- 网页巡检（docs/web-audit.md）：`node audit/run.mjs`（在 `web/`）逐个场景、页面、宽度查对比度、遮挡、裁切、棋盘点格、层级、报错、弹层、词条元件；`scripts/check.sh` 在改动碰到网页时跑它的快检（`--quick`，桌面宽度和点格子只在几个代表场景里做），问题比 `web/audit/baseline.json` 多就失败，修好后 `node audit/run.mjs --bless` 记新基线。巡检页面里用 React 生产版；React 开发期警告（缺 key 等）由 `node audit/run.mjs --react-dev` 单独收。巡检全检（不带 `--quick`）和 `--react-dev` 不在合并时跑；每日的那一遍（`node scripts/daily.mjs audit`）暂停中（#389），要时手动跑。
- 文档用中文写。
