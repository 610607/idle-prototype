# 调试：场景文件、调试命令、战斗沙盘

> **2026-12-05 结构已改（#276）**：设计改成家、远征、任务三类图（[三类图的玩法](https://claude.ai/artifact/Trm1rwqZgaZp8hKqfnRpQd)，M9 #257–#269），旧的结束本轮、轮回、跨局成长先取消。本文写的是**现在代码里的行为**，代码仍有结束本轮和轮回，这些段落在 M9 改代码时随代码改写，在那之前照旧有效。

2026-11-30。起因：想看某个中期画面，只能按教学走法一条条发命令推进；想看“某个编队打某种敌人”要先玩到那里。现在可以直接用数据描述一个局面，让引擎搭出来；运行中也能用调试命令改局面、直接打一仗。

三样东西共用一套代码（机制层 `engine/src/mech/scene.rs`）：

- **场景文件**（`engine/scenes/<名字>.json`）：从新局开始，按一张改动清单把局面搭出来。
- **调试命令**（`mech/debug.rs`）：运行中改局面，用的是同一张改动清单，外加几样只在运行中有意义的。
- **战斗沙盘**（`mech/sandbox.rs`）：给定双方直接打一场，出战报和逐条日志，不改局面。

搭出来的局面走的都是正规入口（占格走 `territory::claim`，盖建筑走 `layout::build`，排人走 `Cycle::enlist`、`Cycle::place`，研究走 `doctrine::research`……），所以是合法局面：能存档、能读档、能接着正常玩。要花钱的步骤先把资源换成足够多，做完再换回来（不花钱）。

## 调试局

从场景搭出来的局面、用过调试命令的局面，存档里有一个标志（`GameState::debug`，存成 `"debug": true`；正常局不写这个字段）。

- 网页顶上有一条黄黑相间的“调试局”标签；文字版局面第一行是“!! 调试局 … !!”。
- 评估工具不收：`eval session` 遇到会话目录里的存档是调试局，直接报错；`agent_cli session` 不接着玩调试局的存档。
- 调试命令不是玩家命令：不走 `Engine::command`，不进命令记录（`Trace::Command`），不在 `mech/intent.rs` 的 `Command` 里，所以菜单、`textui::reach`、评估机器人都碰不到。
- 加这个标志时 `SAVE_VERSION` 从 26 加到 27，旧存档作废（快速迭代期不写迁移）。R5（条件式）加到 28，教学关第三章（建筑的钉子、编排的敌袭）再加到 29。

## 场景文件

放在 `engine/scenes/`，一个文件一个场景，文件名就是名字。内置场景编进引擎（`data/scene.rs` 的 `FILES`，加文件要在那里加一行，`tests/scenes.rs` 会查两边对得上）；手写或导出的场景文件也可以直接拿来搭（网页粘贴 JSON，文字版 `scene <文件>.json`）。

场景只放 id 和数字，不放文字（`_doc` 是给人看的英文说明）。**没写的字段就是新局的样子**，所以一个场景可以只有几行：

```json
{
  "seed": 0,
  "elapsed_hours": 10,
  "own": ["H7", "G8", "I8", "H9"],
  "build": { "H9": "archive" },
  "doctrines": ["react"],
  "research_offer": true
}
```

格子写棋盘标签（`"H7"`）或编号都行。资源、属性一律写成“名字 → 数值”的表。引用了不存在的 id、不在棋盘上的格子、读不懂的字段，搭的时候报错，说清是哪个字段的哪个值（`scene.crew.class 写了不存在的东西：nobody`）。

### 从哪一局开始

| 字段 | 意思 |
|---|---|
| `seed` | 新局的种子（开局队员、三张候选地图都从它来），默认 0 |
| `map` | 固定地图（`maps.json` 的 id，如 `tutorial`）；不写是随机地图 |
| `pick` | 随机地图：开局三张里选第几张，默认 0 |
| `map_seed`、`modifier` | 随机地图：直接用这个地图种子和气候（导出的场景用） |
| `elapsed_hours`、`elapsed_secs` | 这一轮已经开了多久。不模拟，只把开局时间往前挪（局面上“第几小时”跟着变） |
| `run_hours`、`run_secs` | 搭好以后照常往后玩多久（真模拟：出征、敌袭、结算、自动化都会发生）。搭好的局面时间正好是“现在” |
| `surge_soon` | `{"tile": "H7", "secs": 300}`：最后再照常玩到这一格下一次敌袭前 300 秒。敌袭按绝对时间排，所以这样搭的局面时间会比“现在”晚一些（网页用时钟偏移对上） |
| `promise` | 这个场景许诺的结果（说明里写的“下一仗就能打出第一次反应”这类），写成可以核对的样子：`[{"fight": "J7", "won": true, "reactions": 1, "kinds": 0, "reaction": ["lock_on"]}]`，照着打 `fight` 那一格（第一支有人的小队、满血，走战斗沙盘），应当打赢、我方至少打出几次反应、几种、这几种各至少一次。不改局面；`tests/scenes.rs` 的 `every_scene_keeps_its_promises` 逐个核对。教学关编排条目上的同名字段见 [教学关](design-v2-tutorial.md)“提示许诺的结果” |

### 改动清单

下面的字段场景和调试命令（`patch`）共用，按表里的顺序生效：

| 字段 | 意思 |
|---|---|
| `org_exp`、`cycles` | 组织经验、已经结束本轮过几轮。场景里在开局之前生效，开局的小队数、开局加成照算 |
| `unlock_all`、`unlock` | 打开全部解锁（固定地图也一样）、打开这几个解锁（`unlocks.json`） |
| `departments` | 建立这些部门（免费，照常开它给的解锁和自动化） |
| `done` | 玩家做过的事的次数（动作 → 次数，如 `{"dispatch": 5}`），解锁和部门的条件读它 |
| `rules` | 自动化开关（自动化 id → 开不开） |
| `med_line` | 自动治疗：`{"on": true, "below_pct": 50, "reserve": 20}`，写哪个改哪个 |
| `reveal_all` | 整张地图翻开 |
| `clear` | 这些格子的控制度打满（能占了，还没占） |
| `own` | 按顺序占下这些格子（和玩家占格同一个入口：住宅、居民、连片、研究池都照常） |
| `won` | 这些格子算打下过（固定地图的解锁、编排和章末读“打下过哪一格”，比如教学关章末要打下核心）；只在有解锁进度的固定地图上能写 |
| `warden` | 直接定控制度（格子 → 数值）；己方格子定成 0 就是告急 |
| `script` | 固定地图的编排走到哪一条（含这一条）：在占格之后，前面每一条都按顺序送出（建筑、候选人、条令、物资），不看条件。`own` 里后面章节才露出的格子（`behind`）先放着，编排把它铺出来以后、下一条送东西之前再占，所以送的建筑落在已经占下的地上 |
| `build` | 盖建筑：格子 → 设施 id（`housing` 是住宅），和玩家建造同一个入口 |
| `place` | 从库房摆出来：格子 → 设施 id（库房里要有这一种，编排送进库房的也算），和玩家摆回同一个入口 |
| `formal` | 设立街区：街区编号的列表（和玩家设立街区同一个入口，受正式街区的名额管） |
| `levels` | 建筑等级：格子 → 等级（2 是升过一次），不花钱、不看专精 |
| `pins` | 固定的格子（自动摆放不挪它们） |
| `policies` | 街区政策：街区编号 → 政策 id（不看信任） |
| `crew` | 队员名单：写了就整张换掉开局的队员（见下） |
| `recruits` | 再加几名队员（加在名单后面） |
| `squads` | 小队：`[{"anchors": ["H6"]}, {}]`，第几支循环出击走哪几个锚点（中间的格子引擎补）；不够的小队会补上。设了路线的小队照常马上出发。`"pending": [0, 3, 4]` 是设好路线以后再换人（名单上第几个人，从 0 数，`crew` 在前、`recruits` 在后，和玩家的“换小队成员”同一个入口）：小队这时在外，就排成“回来后生效”（`Squad::pending`，带着各人回来后站的格），在家就是直接换；留下的人站位不变，新人按默认摆法 |
| `candidates` | 候选池里再来几个人（写职业和稀有度） |
| `hire_all` | 候选池里的人全部招进来（免费；编排给的“加入小队”的照常进小队） |
| `guards` | 驻守：格子 → 职业，名单上这个职业的第一个人（先找不在小队里的）去驻守这一格；在 `hire_all` 之后，编排送来的人也能派 |
| `doctrines` | 手里的条令（加在已有的后面） |
| `items` | 仓库里的装备（加在后面） |
| `march` | 建筑随队：`[{"tile": "I7", "item": "carriage", "squad": 0, "slot": 5}]`，格子上的建筑先装上 `item`（有的话），再摆进第 `squad` 支小队的第 `slot` 格（和玩家的装备、摆位置同一个入口） |
| `armory` | 军械等级（`arms`、`armor`、`drills` → 等级） |
| `codex` | 反应图鉴：反应 id → 碰出过几次（组织的图鉴，跨轮；写 0 是删掉）。名字揭晓、出击预测里的已知反应、图鉴计数都读它 |
| `research_offer` | 弹出研究三选一（免费抽一次） |
| `resources` | 资源定成这些数（名字 → 数量，不受仓库上限） |
| `threat` | 威胁值。威胁按分数算，这里定的是让威胁现在正好是这个数的偏移（存在 `Cycle::core_cut`），之后照常随分数涨落 |
| `mission` | 最后出发做一个任务（#288）：`{"id": "rescue", "people": [1, 2], "enter": 1, "toward": [0]}`，带名单上第几个人，从第几个入口进门，再按顺序走向小地图的这几组 |

### 一名队员

`crew`、`recruits` 里每一项（调试命令 `op` 的 `set` 也是这个格式，只是不能写 `class`）：

| 字段 | 意思 |
|---|---|
| `class` | 职业（`classes.json`），新建的必填 |
| `rarity` | 稀有度 0～3（N、R、SR、SSR） |
| `traits`、`exp_traits` | 特质、经历长出的特质（整张换掉） |
| `stats` | 属性（`str`、`con`、`siz`、`dex`、`app`、`int`、`pow`、`edu`、`luk` → 数值），没写的不动 |
| `counters` | 经历计数（名字 → 数值） |
| `item` | 身上的装备（物品 id，空字符串是卸下） |
| `hp_pct` | 当前血量占最大血量的百分比 |
| `down` | 倒下（到点自己起身） |
| `tags` | 带进下一仗的标签（标签 id → 层数，整张换掉） |
| `squad` | 编进第几支小队（从 0 数） |
| `at` | 在小队队列里站哪一格：`{"row": "back", "column": 0}`（两排三列，列从 0 数）。不写是默认摆法（职业的排，排在这一排已有的人后面）；格上有人就两人换位，和玩家的“摆位置”同一个入口。要在小队里 |
| `guard` | 驻守哪一格（要是己方格子） |
| `bench` | 下场回板凳（调试命令用） |
| `locked` | 锁定 |

没写 `squad` 也没写 `guard` 的人在板凳上。名字、来历照常按种子生成。

### 内置场景

| 名字 | 局面 |
|---|---|
| `home_start` | 家地图开局（旧教学关第一章搬进来，#287），新玩家看到的样子（截图基线） |
| `chapter2_reaction` | 家开局（旧教学关）第二章刚开：门（H7）打下了，观测手入队，小队在家（反应本来就有，不用条令）；往东打 J7（曾是档案室，巡逻机傀带路灯人）就能打出第一次反应（许诺写在场景里，测试核对）。I7 只有一只巡逻机傀，防暴卫默认战术碰上两只以上的敌人才用带震荡的盾击，那一仗打不出反应（issue 5） |
| `chapter3_start` | 家开局（旧教学关）第三章刚开：信号幽灵的巢（K8）打下了，西边露出来（E9 曾是废料场、E8 曾是医院、E11 防空洞口），工坊这些建筑开放；下一步占 E9、成立规划部门 |
| `chapter3_eve` | 家开局（旧教学关）第三章章末前一刻：西街立了区（废材站在旧址、工坊挨着它、诊所在医院旧址上升了二级打了钉子、自动摆放摆好的集市、路障和哨所、夜间互助会），外伤医驻守 E10，第一次敌袭几秒后从 E11 打到 E10，预报守得住 |
| `midgame` | 随机地图第 30 小时：两支小队各有路线，第一圈全占，五座建筑，三条条令 |
| `reaction_squad` | 能连出三种反应（震荡+标记、震荡+侵蚀、标记+侵蚀）的编队，路线压在裂隙 I6 上。三种是对沙盘里手填的二级机傀加灰雾犬（`tests/debug.rs`）；I6 那一仗是两种（场景许诺写的是两种） |
| `low_medicine` | 医疗不够：自动治疗开着，库存低于药品保底，小队里两人低于自动治疗线，在家待命 |
| `research_pick` | 研究三选一正弹出：档案室建好，手里一条条令 |
| `surge_eve` | H7 五分钟后敌袭（这一刻只有它），防暴卫驻守在那里，旁边有路障 |
| `chapter4_heart` | 家开局（旧教学关）第四章核心前：第三章的敌袭守住了（搭的最后一分钟照常打完编排排着的那一次），北边玻璃厂 G6、H6、I6 占下，小队停在折光之心（H5）前过一次，所以三选一（超频供电那一组）正弹出、破盾器的零件也到了，F9 的工坊能造；甲队的循环路线压在 H5 上，一趟趟走到核心前回头；图鉴里有锁定、短路 |
| `chapter4_end` | 教学第四章章末：折光之心（H5）打下了，章末对话框开着（整张反应表、本轮成果），带走一人、封存一件还都没挑；第三章排着的那次敌袭在最后一分钟照常打完、守住 |
| `tide_entry` | 守城入场：H6 两分钟后敌袭，防暴卫驻守；H6 自己的档案室（学术）、G6 的路障（守备）、H7 的诊所（医疗）会入场，I7 的工坊不挨着它、不入场 |
| `workshop_stock` | 工坊造装备、拆装备：I7 有工坊，仓库里三件没人穿的装备（两面防暴盾、一瓶裂隙墨水），零件够造一件破盾器 |
| `squad_swap` | 在外换人：甲队正走 H6→G6，排着回来后生效的换人（板凳上的外伤医、突击手上阵，改装师、观测手下场） |
| `collapse_eve` | 结束本轮前一刻：第二轮，十几格领地、七座建筑、五条条令、装备和军械 |

### 导出

`Engine::export_scene`（网页调试面板“导出成场景”、文字版 `export`）把现在的局面写成场景文件，尽量还原：地图（随机地图记地图种子和气候）、开了多久、组织经验、编排走到哪、解锁、部门、动作次数、自动化、自动治疗、占的格子和控制度、建筑、队员（职业、稀有度、特质、属性、计数、装备、血量、标签、编队、驻守、锁定）、小队路线和排着的换人、条令、装备、军械、资源、威胁、反应图鉴。写不出来的见下面“还搭不出来的”；要原样保留请导出存档。

## 调试命令

JSON，`dbg` 说是哪一条：

| 命令 | 例子 | 做什么 |
|---|---|---|
| `patch` | `{"dbg":"patch","patch":{"doctrines":["react"],"threat":300}}` | 套用一张改动清单（场景能写的都能写） |
| `give` | `{"dbg":"give","resources":{"scrap":100}}` | 加资源（可以是负数） |
| `op` | `{"dbg":"op","op":3,"set":{"hp_pct":25,"tags":{"shock":2},"item":"riot_shield"}}` | 改一名队员（字段同上面“一名队员”，不能改职业） |
| `skip` | `{"dbg":"skip","hours":1,"secs":30}` | 往后推时间（真模拟） |
| `clear` | `{"dbg":"clear","tile":"H6"}` | 一格的控制度打满 |
| `claim` | `{"dbg":"claim","tile":"H6"}` | 直接占下一格（免费） |
| `warden` | `{"dbg":"warden","tile":"H7","value":0}` | 直接定一格的控制度 |
| `surge` | `{"dbg":"surge","tile":"H7"}` | 这一格现在来一次潮，照常结算（守住、失守、告急） |
| `research` | `{"dbg":"research"}` | 弹出研究三选一（免费） |
| `fight` | 见“战斗沙盘” | 直接打一仗，只出战报，不改局面 |
| `scene` | `{"dbg":"scene","name":"midgame"}` | 整局换成一个内置场景，时间接着现在 |

调试命令在局面的副本上执行，做成了才换上去：一张清单做到一半出错，局面一点不动，回一句为什么。除了 `fight`，做成的命令都会把局面标成调试局。

## 战斗沙盘

```json
{"dbg":"fight","squad":4,"enemies":[["grey_hound","lamp_ghoul"],["rust_drone"]],"level":2,"full_hp":true}
{"dbg":"fight","tile":"G8"}
{"dbg":"fight","crew":[{"class":"technician"},{"class":"marksman"},{"class":"occultist"}],"enemies":[["rust_drone"]]}
```

| 字段 | 意思 |
|---|---|
| `squad` | 哪支小队出战（不写是第一支有人的）。倒下的人不上，除非 `full_hp` |
| `crew` | 手填队员（写了就不用小队），格式同场景里的队员。和小队一样照路线战斗的入场规则上场（`routes::entering`）：`hp_pct`、`down`、`item`、`tags` 都认，倒下的不上，带着伤和标签进场；`full_hp` 时只是伤和倒下不算，装备和标签照带 |
| `tile` | 打这一格的敌人（路线战斗的敌人和场合）；手填敌人时它只给场合，不写是总部 |
| `enemies`、`level`、`strength_bp` | 手填敌人：一波一行的敌人 id，层级（默认 1），强度（万分比，默认 10000） |
| `full_hp` | 满血出战 |

拼战斗走战场的正规入口（`field::stage`：气候、条令、军械都照算），打走 `battle::simulate`，所以和真打一样。结果是完整战报（含逐条因果日志和每一步的场面快照）：网页用战报页的回放器放（暂停、单步、拖动、1×/2×/4×），文字版逐条打印。

## 各入口

### 网页

- `?scene=<名字>`：用这个场景替换存档里的局（参数随后从地址里去掉，刷新接着玩它）。场景的时间比现在晚时（`surge_soon`），时钟偏移会自动补上。
- 调试面板：开发构建（`npm run dev`）和试玩构建（构建时带 `VITE_DEBUG_PANEL=1`，发给设计者的试玩页用这一档）里一直有；其余正式构建要在地址后面加一次 `?debug`（会丢掉查询参数的托管页面用 `#debug`；记在本机，面板里可以关掉）。左下角“调试”按钮打开，手机宽度下是整屏的侧页。里面有：
  - 场景：选一个内置场景搭；或粘贴场景 JSON（导出的也行）搭。
  - 调试命令：资源补到仓库上限、弹出研究、往后推一小时、翻开地图；在地图上选中一格后，可以对它“清掉 / 直接占下 / 来一次潮 / 和它打一仗”；任意调试命令 JSON。
  - 战斗沙盘：选小队、填敌人（逗号隔开，斜杠分波）、层级、满血，开打后打开战报回放。
  - 导出：导出成场景、导出存档。
- wasm 接口（`client/wasm.rs`）：`WasmEngine.scene(name, now, device)`、`scene_json(json, now, device)`、`scenes()`、`debug(json)`、`export_scene()`；网页包装在 `web/src/engine/client.ts`（`Game.fromScene`、`loadScene`、`debug`、`exportScene`）。

### 文字版

```bash
cargo run --profile fast --example agent_cli -- scenes                              # 列出内置场景
cargo run --profile fast --example agent_cli -- scene midgame /tmp/m.json           # 搭场景存成存档，打印局面和菜单
cargo run --profile fast --example agent_cli -- scene my_scene.json /tmp/m.json     # 搭一个场景文件
cargo run --profile fast --example agent_cli -- debug /tmp/m.json '{"dbg":"give","resources":{"scrap":100}}' '{"dbg":"skip","hours":1}'
cargo run --profile fast --example agent_cli -- export /tmp/m.json > my_scene.json  # 局面写成场景
cargo run --profile fast --example agent_cli -- fight /tmp/m.json '{"enemies":[["rust_drone"]],"full_hp":true}'
```

搭好的存档照常用 `show`、`do` 玩。文字在 `locales/zh-CN/cli.json`（`cli.debug.*`）。

### 测试和评估工具

- Rust 里：`Engine::scene(name, now, device)`、`Engine::scene_from_json(json, now, device)`、`Engine::debug(&DebugCmd)` / `debug_json(json)`、`Engine::export_scene()`；机制层直接用 `mech::scene::build` / `build_named` / `apply`、`mech::debug::debug`、`mech::sandbox::fight`。
- `tests/scenes.rs`：每个内置场景都搭得出来、存读档往返不变、读回来的副本和原来的往后推三“小时”逐字节一样；场景说的东西真搭出来了；坏场景报得出错在哪；导出的场景搭回来，格子、队员（职业、特质、属性、位置）、条令、资源都一样。
- `tests/debug.rs`：正常局不带标记、场景带；调试命令改得动局面并标成调试局；没做成的命令说清为什么、局面一点不动；战斗沙盘出战报、不改局面，`reaction_squad` 打得出三种反应。

### 截图脚本

```bash
cd web
npm run wasm                                                  # 引擎改过才要
node scripts/scene_shots.mjs /tmp/shots                       # 每个内置场景一张，390×844
node scripts/scene_shots.mjs /tmp/shots midgame surge_eve --size 1280x800 --debug --port 5344
node scripts/scene_shots.mjs /tmp/shots research_pick --click ".dock >> text=研究" --suffix _tab
node scripts/scene_shots.mjs /tmp/shots reaction_squad --debug --fill ".debug-input=rust_drone, grey_hound" --click "text=开打" --suffix _fight
```

`--click <选择器>` 点一下、`--fill <选择器>=<文字>` 填一个输入框，按写的顺序在截图前做（Playwright 的选择器），`--suffix` 加在文件名后面，同一个场景可以截好几张。

脚本自己起 vite，每个场景开一个干净的页面打开 `?scene=<名字>`，等界面出来后截图；页面报错或控制台报错会打印出来，退出码为 1。`--debug` 截图前打开调试面板。

## 还搭不出来的

| 东西 | 为什么 |
|---|---|
| 正在路上的一趟（走到第几格、带着什么伤） | 一趟是出发时规划好的（战斗在出发时就打完了），场景里只能设路线让它马上出发，或用 `run_hours` 真模拟一段 |
| 两轮之间（选图页） | 场景总是开好一轮；要看选图页，搭好以后用正常命令 `collapse` |
| 候选池里具体的人、街区的人口、信任、人才、旋钮 | 改动清单里还没有这些字段；要的话加字段即可（政策、建筑等级、钉子、设立街区第三章已经加了） |
| 特别队员、带走的人、旧人重逢池、知识库、封存、档案（records）、往期记录、新手任务完成情况、本轮统计（含本轮反应次数、守住几次敌袭） | 同上，还没有字段；导出场景时也写不出来。反应图鉴的次数有了（`codex`，2026-12-02） |
| 单次出击（`sortie` 的 `repeat: false`）、强攻（`assault`）的状态 | 同上；搭好以后发正常命令 |
| 威胁的精确来源 | 威胁按分数算，场景只能定一个偏移让它现在等于某个数 |
| 名字 | 名字池按种子生成，场景不改名字 |

## 自动治疗：派不出去的那个问题（用 `low_medicine` 复现）

现象：小队里有人低于自动治疗线、医疗不够治，下推进令以后小队停下待命；`set_med_line on:false` 之后仍然不出发。

复现（2026-11-30）：

```bash
agent_cli scene low_medicine /tmp/lm.json
agent_cli do /tmp/lm.json --json '{"cmd":"advance","squad":4,"tile":"H6"}' --wait 1
#   推进 H6：停下待命，杨小雨的血量低于自动治疗线（50%），先治疗（重新下令接着推进，或者取消）
agent_cli do /tmp/lm.json --json '{"cmd":"set_med_line","on":false,"below_pct":50,"reserve":20}' --wait 1
#   仍然停着
agent_cli do /tmp/lm.json --json '{"cmd":"advance","squad":4,"tile":"H6"}' --wait 1
#   重新下令，仍然停着（同样的理由）
agent_cli do /tmp/lm.json --json '{"cmd":"set_med_line","on":false,"below_pct":10,"reserve":20}' --json '{"cmd":"advance","squad":4,"tile":"H6"}' --wait 1
#   把线压到 10% 再下令，出发了，打下 H6
```

（推进令 `advance` 和 `mech/advance.rs` 后来删掉了，这一节只留作记录。）

结论：是真问题，只出在推进令上。`mech/advance.rs` 的 `check` 不管自动治疗这条自动化开没开，都拿 `MedLine::below_pct` 判断“有人受伤，先治疗”；所以关掉自动治疗不解除这道闸，只有把线压低（或者把人治好）才行。另外推进令停下以后不会自己再试（`Advance::stop` 一直留着，要重新下令）。常设路线和单次派遣不看自动治疗，有伤照样出发。这一轮没有修。

## 2026-12-02 补的场景和字段

- 新功能各补了一个能直接跳到的内置场景：第四章核心前（`chapter4_heart`）、守城入场（`tide_entry`）、工坊造装备和拆装备（`workshop_stock`）、在外换人（`squad_swap`）。网页调试面板的场景列表和文字版 `scenes` 都是从引擎的内置场景表读的，加进 `data/scene.rs` 的 `FILES` 就两边都能选。
- 补的字段：小队的 `pending`（在外换人，存档里的 `Squad::pending` 原来场景设不了，导出也丢）、`codex`（反应图鉴次数：原来教学第三、四章和结束本轮前的场景搭出来图鉴是空的，和真玩到那里对不上）。`chapter3_start`、`chapter3_eve`、`collapse_eve` 也补上了图鉴（前两个有锁定、短路，结束本轮前四种）。
- 第四章场景有一处照实留着：场景的 `script` 不看条件把前面的编排条目都送一遍，第三章 `tide_warning` 排的那一次敌袭也在里面；所以场景多玩最后一分钟（`run_secs`），让这次敌袭照常打完、守住，局面上“守住 1 次”才和 `tide_held` 已经送过对得上。
- `tests/scenes.rs` 查这四个场景说的东西真搭出来了（三选一、守住的敌袭、图鉴、工坊能造；两分钟内 H6 敌袭；仓库三件；在外、排着换人、回来就换上），导出再搭回来时排着的换人和图鉴也一样。

