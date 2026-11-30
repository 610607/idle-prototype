# 引擎分层

> 设计 v2 的引擎重构（实体、容器、效果句式）已经做完，过程和每一步的对照结果见 [design-v2-refactor.md](design-v2-refactor.md)，类型的设计见 [design-v2-engine-model.md](design-v2-engine-model.md)。本文写的是现在的代码。

规则引擎（`engine/src/`）分五层。每层只能用排在它前面的层，`engine/tests/layers.rs` 会拦往上引用的代码（测试模块除外）：

```
本地化 l10n → 引擎 kernel → 数据 data → 机制 mech → 客户端 client
```

| 层 | 目录 | 放什么 | 什么时候改 |
|---|---|---|---|
| 本地化 | `src/l10n/`、`locales/<语言>/` | 文字目录，`t!` / `txt!`，存档里的文字（key + 参数） | 改措辞、加语言 |
| 引擎 | `src/kernel/` | 不知道尺寸的方格几何（`kernel::geom::Grid`）、种子随机、离散事件时钟、存档信封、哈希、实体表和容器 | 几乎不改：它不认识任何游戏规则，也不知道棋盘多大 |
| 数据 | `src/data/`、`content/*.json` | 定义表（`data::defs`：每个东西带哪些接口块和类别标签）、效果句式（`data::sentence`）、数值表 `balance.json`（含棋盘尺寸和总部位置 `board`，经 `data::board` 读）、加载和交叉校验 | 加内容（只改 JSON）；句式表达不了时加一种结果或时机 |
| 机制 | `src/mech/` | 游戏状态和全部规则：战斗、经济、防守、路线、研究、一轮的结构、规章、玩家操作 | 加机制、改规则 |
| 客户端 | `src/client/` | `Engine` 门面（命令、预演、视图）、文字版、wasm 绑定 | 加了要给玩家看或预演的东西 |

网页（`web/`）和评估工具（`engine/evalkit/`）在引擎外面，只通过客户端层和公开的类型用引擎。

**棋盘**。几何分两半：引擎层的 `kernel::geom::Grid { w, h }` 只管下标和坐标互换、邻格、曼哈顿距离、相对某一格的环、标签，不知道多大、总部在哪；棋盘有多大（现在 15×15）、总部在哪一格（现在正中），是 `balance.json` 的 `board`，数据层 `data::board` 读它，并给出 `hq()`、`tiles()`、`ring()`（离总部几环）这些按这块棋盘算好的入口。机制层、客户端和评估工具都经 `data::board` 取几何；网页从 `game.balance.board` 读（`web/src/board.ts`）。现在全局一块棋盘，固定地图摆在它正中；以后要按地图给尺寸，让局面带一份 `Board`，`data::board` 的入口改成从局面取。`tests/layers.rs` 拦着 `src/kernel/` 里出现棋盘尺寸常数。

## 三样基本的东西

**实体**（`kernel::entity`）。局面里每个东西都是一张实体表里的一行：编号、定义 id、所在位置、状态。队员、候选人、小队、格子、街区、建筑、装备、学说都是。引擎层不知道它们是什么；状态的类型由机制层给（`mech::state::State`，按接口分块：队员数据 `persona`、可出战 `fighter`、小队 `squad`、地块 `ground` 等）。

**容器**（`kernel::entity` 的 `Container`、`Place`）。实体放在容器里：小队的队列、格子的建筑槽和驻守槽、队员的装备槽、板凳、候选池、仓库、学说栏、阵营的领地。容器有形状（一袋、若干槽、前后排），每个实体同一时刻只在一个位置。“谁在哪”只存这一份，其余都是查询（`mech::query`）。

一个东西能不能放进某个位置，只有一个判断：`Cycle::fits`。它看容器的用途和这个实体的**定义**带不带对应的接口块（比如队列要“可出战、上场”，建筑槽要“可放置到建筑槽”）。放（`place`）和换位置（`swap`）都走它。所以一个同时声明可出战和可放置的定义，不用改任何规则就能进小队也能进建筑槽（`tests/probe.rs`）。

**句式**（`data::sentence`）。所有效果是同一种句子：**什么时候**（`when`）、**条件**（`if`，通用的条件式，见下）、**对谁**（`who`）、**做什么**（`do`，一串动词，见下）、**代价**（`cost`）。技能是一条句式加卡面信息；特质、装备、学说的 `effects` 是句式列表；反应表每行是一条“这两个标签碰上时”的句式；设施和街区政策守城时给的东西写在 `defence` 句式里（进战斗输入的 `scene`，像单位身上的句式一样听事件）；战术规则读进来是“指令”（条件 + 用哪个技能 + 打谁）。内容文件里直接这样写：

```json
{"when": "tag_consumed", "if": {"event": {"tag": "shock"}}, "who": "event", "do": [{"verb": "convert", "to": "mark", "n": 1}]}
```

JSON 里写了没有的时机、条件或动词，或者动词的参数多了、少了、搭配不对，加载时就报错。

**动词**（`data::verb`，R6）。`do` 里每一步是一个动词加参数，`{"verb": "add", "q": "stacks", "tag": "shock", "n": 2}`。动词登记表 `data::verb::VERBS` 分两半：通用动词（`add` 给一个量加减，量是条件式的量 `Qty`；`set`、`convert`、`hurt`、`heal`、`emit`，常驻的 `modify` 修正和 `switch` 开关）和游戏层登记的（`damage` 走命中防御的一击、`guard`、`extra_action`、`spread`、`amplify`、`leave`、`swap`）。战斗里的执行都在 `mech/verbs.rs`：按动词的下标取执行函数（`RUN`），日志措辞随场合（主动技能、反应、反应表、入场……）；常驻的修正和开关不执行，由用到它的规则读。清单和每种旧结果改成了什么见 [design-v2-decouple.md](design-v2-decouple.md)“R6 记录”。

**条件式**（`data::condition`，R5）。句式的条件、解锁、部门、固定地图的编排和结局、见习任务、特别队员的出现都写成同一种条件式：`"always"`/`"never"`，组合 `all`/`any`/`not`，读一个量（`{"read": "tiles_owned", "at_least": 4}`，量的清单是 `data::condition::Qty`），某种事件这一轮发生过几次（`{"count": "dispatched", "at_least": 5}`，由事件总线记），眼前这件事（战斗里：`{"event": {"tag": "shock"}}`）。地图上的量在 `mech/measure.rs` 读，战斗里的在 `mech/effects.rs` 读；句式的条件读入时翻一次，认得出的写法走战斗里的快速路径（`sentence::Check`）。写法和量的清单见 [unlocks.md](unlocks.md)“条件”和 [design-v2-decouple.md](design-v2-decouple.md)“R5 记录”。

## 各层的边界

**引擎层**只提供机制层要接的口子：

- `kernel::clock::Timeline`：时钟问“下一件事什么时候发生”“这一刻有没有事”“这一刻发生什么”，循环本身（`clock::advance`）不变。离线一次跳过和在线逐秒推进走同一条路径。机制层在 `mech/sim.rs` 里为 `GameState` 实现它。
- `kernel::save::Saved`：存档信封（格式、版本、修订号、校验和）不管状态里装什么，机制层为 `GameState` 实现它，版本号是 `mech::state::SAVE_VERSION`。
- `kernel::entity`：上面说的实体表和容器。

引擎层可以用本地化层的 `t!`，因为存档读不了要给玩家报错。

**数据层**定义“有什么”，机制层决定“怎么算”。内容 JSON 只放 id、数字和句式，文字放 `locales/`，图标按 id 引用。职业、敌人、设施、装备、学说、政策和守军读入时各转一份 `EntityDef`，进一张按 id 查的表（`Content::defs`）。一份定义由这些部分组成，有哪块就能做哪件事：

| 部分 | 意思 |
|---|---|
| 类别标签 `tags` | 它算哪一类（队员、敌人、设施、住宅、民兵……），也可以是内容自己起的 |
| 可出战 `fighter` | 基础数值、技能、默认指令、出战方式（上场，或只支援） |
| 可放置 `placeable` | 能放进哪种槽 |
| 可装配 `fitting` | 能装到带什么标签的宿主的什么槽 |
| 转换 `converter` | 岗位、产出、消耗 |
| 槽位 `slots`、计分 `scoring` 等 | 它自己带的槽、算威胁时怎么计 |
| 效果 `effects` | 它带的句式 |

**机制层**里和这三样东西直接有关的文件：

| 文件 | 管什么 |
|---|---|
| `mech/query.rs` | 局面的读写入口：谁在哪、`fits` / `place` / `swap`、小队和格子的各种查询 |
| `mech/attrs.rs` | 属性流水线：定义 → 自身状态 → 自身效果 → 装备 → 场合 → 学说 → 军械，按固定顺序算出一个单位的数值 |
| `mech/field.rs` | 战场：把我方队列、对面队列和场合（进攻一格，或守一格）拼成一场战斗的输入；预演只有一个入口 `field::preview` |
| `mech/battle.rs` | 战斗的调度：回合、行动顺序、按指令选技能和目标、日志 |
| `mech/effects.rs` | 战斗里的规则：命中和伤害的算法、标签的挂和消耗、反应、跳动；在事情发生的地方发事件、建执行的场合 |
| `mech/verbs.rs` | 动词在战斗里的执行（`battle.rs` 的子模块）：每个动词一个函数，按登记表的下标查 |
| `mech/bus.rs` | 事件总线：事件种类的订阅表（`Subs`）；地图上的事件（时钟、队员的经历）分发给“每隔多久”的句式和经历计数 |
| `mech/listen.rs` | 战斗里的事件分发（`battle.rs` 的子模块）：谁听、按什么顺序、条件成立没有 |
| `mech/timed.rs` | “每隔多久”的句式在地图上的执行，由时钟事件按整点格子触发 |
| `mech/measure.rs` | 地图上的量：条件式（解锁、部门、编排、任务、特别队员）在局面上怎么读 |

战斗是纯函数：同样的输入给出同样的报告和日志。

**本地化层**最底层，只按 key 查文字，不认识游戏。内容加载时会把语言锁住（`l10n::freeze`）：内容名字按当时的语言填进去，之后不能再换。

## 加一个新内容（特质、装备、学说、技能、敌人、设施……）

效果用现有的句式词汇就能写出来时，只动数据层和本地化层：

1. 在 `engine/content/<类别>.json` 里加一项：id、数字、句式、图标 id。
2. 在 `locales/<语言>/content.json` 里加它的名字和说明。
3. 图标：用已有的，或按 `icons/README.md` 新画一个。
4. 战斗内容（特质、装备、学说）测价：`cargo run --release --example eval -- price --bless`，把 `engine/eval/prices.json` 一起提交（`eval_prices` 测试会拦）。
5. `cargo test`：内容交叉校验、文字齐全、价格齐全。

不用改任何 Rust 代码。

## 句式表达不了的时候

先想能不能用现有的时机、条件、结果拼出来。确实不行，再加词汇：

1. 数据层：先试着用通用动词（`add` 改一个量、`modify` 修正、`switch` 开关……）写；不行再在 `data::verb` 加一个动词（`Outcome` 加一个变体、`VERBS` 加一行，`problems` 写参数的规矩），或在修正 `Modifier`、开关 `Switch` 加一种；时机 `When`、对象 `Who` 在 `data::sentence`。加变体时，写清楚字段的单位（数值用整数，百分比用万分比）。条件先试着用条件式拼；要读一个新的数，在量的登记表 `data::condition::Qty` 加一项，在读它的地方（战斗里 `mech/effects.rs` 的 `measure`，地图上 `mech/measure.rs`）写怎么读。
2. 机制层：新动词在 `mech/verbs.rs` 写执行函数、填进 `RUN` 的同一个下标（测试拦着漏填）；定时的在 `mech/timed.rs`；修正和地图上的开关在用到它的规则里读（`sentence::modified`、`operative::has_map_effect`）。新的时机是一种事件：`data::event::EventKind` 加一种、`When::event` 接上，在事情发生的地方发它（`Event::new(EventKind::…)`，战斗里交给 `listen.rs` 分发，地图上交给 `bus::emit`），再把发出点登记到 `tests/events.rs` 的 `EMITTERS`（没有发出点的种类测试不过）。
3. 再按上一节加内容。

新的结果不要认具体的内容 id，也不要认“这是队员还是建筑”：要区分就给定义加接口块或类别标签。

## 加一个新机制

1. 机制层新开一个文件（`mech/<机制>.rs`）。要存的东西优先做成实体和容器（新的容器用途加在 `mech::query::role`，`fits` 里写清它收什么）；确实不是“某个东西在某处”的，再加进 `mech/state.rs`。存档结构变了就把 `SAVE_VERSION` 加一（快速迭代期不写迁移）。
2. 有定时发生的事：能写成“每隔多久”的句式就写成句式；否则在 `mech/sim.rs` 的 `Timeline` 实现里加上它的下一次时间、“这一刻有没有事”的判断和这一刻要做的事。时钟循环不用改。
3. 有玩家操作：在 `mech/commands.rs` 的 `Command` 加一项，规则写在机制层；在 `Command::system` 里归到一个命令组，并在 `content/unlocks.json` 里由某个解锁管着（见 [unlocks.md](unlocks.md)，不归类编译不过）。
4. 有可调的数：放进 `content/balance.json`；有新的定义：放进 `content/` 和数据层。
5. 客户端：视图（`client/view.rs`）、预演（`client/api.rs`）、文字版（`client/textui.rs`，新命令不接上编译不过）、网页。
6. 评估：按 `docs/balance-eval.md`“新系统怎么接入”补指标、机器人规则、合格区间和模型系数；新事件 key 在 `engine/eval/payoff_classes.json` 归类。

## 没有特例

机制层不为某一种东西单独开路。`engine/tests/layers.rs` 扫机制层的源码，拦这几种写法：

- 直接写内容 id 的字面量（要点名的登记在 `data::hooks`）。
- 按 key 的前缀认身份（`starts_with("op:")` 之类）。
- 拿定义 id 和某个名字比来判断“这是什么”（要问定义有没有某个接口块、带不带某个类别标签）。
- 单位上的 `fixture` 开关（只支援不上场，看定义的出战方式）。
- 长度写死成标签个数的数组（按标签存的数用 `data::Stacks`）。

`engine/tests/everything.rs` 再从运行上查一遍：内容里每个声明可出战的定义都拉出来打几场（放在我方、放在对面、自己打自己），每个声明可放置的都盖到格子上再让游戏往下走，不许崩。两个探针（`tests/probe.rs`、`tests/probe_b.rs`）用测试专用的叠加内容验证“规则里没点名的新东西照样能用”。

## 钩子：代码按名字认的内容

少数内容 id 背后有专门的代码，比如规章 `auto_claim` 是一段代码、住宅是代码造的定义。这类 id 集中登记在 `data::hooks`（`src/data/hooks.rs`），每一项旁边写了为什么留着；机制层只通过那里引用它们。改名或删掉这些内容时，校验会报出哪段代码还在用它。能用数据说清的不算钩子：谁是民兵看职业的 `defends`，守军的强度从哪来看定义的 `backing`，什么算住宅看类别标签，诊所的反击加成看设施的 `medical`。开局配置（开局的队员、研究起点、兜底职业、教学地图、解锁档案、没人驻守时的守军）是数据，写在 `content/start.json`，机制层通过 `data::start::start()` 拿，读内容时校验这些 id 都存在。
