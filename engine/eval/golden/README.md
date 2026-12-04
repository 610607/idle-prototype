# 重构对照物

引擎重构（[docs/design-v2-refactor.md](../../../docs/design-v2-refactor.md)）期间，每一步都要和这里记下的东西逐字节相等。这个目录在第一步（A1）之前记下，记录时的主干是 `760611e`（2026-11-28），`SAVE_VERSION` 6。

下面的命令都在 `engine/` 里跑。

## 有哪些

| 对照物 | 存在哪 | 怎么查 | 怎么重记 |
|---|---|---|---|
| 战斗报告，109 场 | `tests/golden/battles.json` | `cargo test`（`tests/golden.rs`） | `GOLDEN_BLESS=1 cargo test --profile fast --test golden` |
| 局面轨迹，六个参考玩家各 24 小时 | 本目录 `trace-<玩家>.json` | `cargo run --profile fast --example eval -- golden`；`cargo test` 里查贪心的前 6 小时 | `cargo run --profile fast --example eval -- golden --bless` |
| 读数，六个参考玩家各 3 个种子、72 小时 | `eval/baseline-pre-refactor/<玩家>.json` | `eval run` 之后 `eval compare --exact`，见下 | 重跑 `eval run` 覆盖 |
| 会话重放 | `eval/sessions/*/*/final.json` 的 `view_sha` | `eval session DIR…`，见下 | `eval session DIR… --bless` |
| 文字快照 | 本目录 `text_snapshot.txt.xz` | 见下 | 重跑后重新压缩 |

重记只在有意改动玩法之后做。重构期间任何一样变了，都先查原因，不重记。

## 2026-11-29 全部重记（重构接着做之前）

A1 之后加了教学关、固定地图、解锁、推进目标（“指一个目标，小队自己推过去”），`SAVE_VERSION` 到了 12。重构从 B5 接着做之前，对照物按现在的玩法重记了一遍，记录时的主干是 `6558f86`。**从这里起到重构做完，下面这些都不许再动。**

- **战斗报告**：109 场没变，没有重记。
- **局面轨迹**：六个参考玩家的 24 小时轨迹没变（推进目标只在教学关的走法里用）。新加一条 `trace-tutorial.json`：教学关的走法（`evalkit::tutorial` 的那个机器人，种子 0、第 1 章），每 5 分钟一行，共 70 分钟。`eval golden` 一起查，`cargo test` 里也查。
- **读数**：`eval/baseline-pre-refactor/` 六份都重跑覆盖了（3 个种子、72 小时）。名字没改，仍然是“这一轮重构之前”的意思。
- **文字快照**：重记，sha256 见“文字快照”一节。
- **会话重放**：旧会话全部过期，这一项在这一轮重构里不用。
- **用时**：见“用时”一节的新表。

## 阶段 3 S4 重记（血量保留和医疗，2026-11-28）

S4 有意改了正式局的玩法（血量跨战斗保留、倒下读条取代“输了全队歇 30 分钟”、新资源医疗、治疗和用药线），`SAVE_VERSION` 7 → 8。

- **战斗报告**：109 场一场没变，没有重记。这些战斗都是满血开打（`UnitSpec::damage` 为 0 时不序列化，开打血量和以前一样）。
- **局面轨迹**：六个参考玩家都重记了（`eval golden --bless`）。从第 0 小时起局面数据就不同：多了血量、医疗、用药线这些字段，小队少了 `rest_until`。
- **文字快照**：重记了，sha256 见下面“文字快照”一节。
- **会话重放**：下面“会话重放”表里那 5 个会话是在 S4 之前玩的，现在重放都是过期（存档对不上，或者有命令被拒绝：`没有这名队员`），`eval session` 把它们标成 `session.stale`，只保留 `llm.feel.*`、`llm.score.*`。录像原样留着，不重记。
- **读数**：`baseline-pre-refactor/` 是重构前的玩法，S4 以后不再逐字相等，留作对照。

## 战斗报告

`tests/golden.rs` 在一局固定的游戏（种子 20261128，选第 1 张地图）上用 `route_battle`、`surge_setup`、`operative::spec`、`militia_units` 造出 109 场战斗，每场带记录结算，把整份报告的 JSON 取摘要（`kernel::hash::fnv64`）。文件里一场一行：名字、结果、回合数、清掉几波、日志条数、摘要。对不上时失败信息里写场次名和两边的这一行。

| 组 | 场数 | 内容 |
|---|---|---|
| `enemy/<敌人>/ring<环>` | 60 | 20 种敌人 × 第 1、3、5 环，两只同种敌人对起始三人 |
| `class/<职业>` | 13 | 每个职业的起始队员（和开局造队员同一条路）加起始先锋，打一个第 2 环的格子 |
| `doctrine/<学说>`、`doctrine/none` | 21 | 每条学说单独带着打同一个第 3 环的格子，外加不带学说的一场作对照 |
| `armory/level3` | 1 | 三条军械各 3 级，同一个格子 |
| `surge/bare`、`surge/<设施>`、`surge/hq` | 7 | 占下总部旁的一格、起始先锋驻守、军械 4 级：不建设施一场；路障、瞭望塔、诊所、路灯、接地网各建在这一格并配满人手一场；总部自己的来潮一场 |
| `militia/1`、`2`、`3` | 3 | 只有民兵，分成 1、2、3 队 |
| `core` | 1 | 核心，对一支生命 6 倍、攻击 4 倍的起始三人（打 42 回合，清掉 2 波） |
| `wipe` | 1 | 起始三人打第 5 环，全灭 |
| `retreat/emergency`、`retreat/planned` | 2 | 紧急撤退（先锋生命低于六成就撤）；计划撤退（打完第一波就走） |

矩阵里的敌人、职业、学说、设施是从内容数据里列出来的，所以加了新词条这个测试会失败（文件里没有那一场），重记即可。测试里凡是直接改局面字段的地方都收在文件开头的几个小函数里，局面的结构变了只用改那几处，摘要不该变。

## 局面轨迹

`evalkit/src/golden.rs`。每个参考玩家（greedy、explorer、builder、turtle、scholar、tactician）种子 0、24 小时，走法和 `eval run` 一样（每小时开头机器人行动，然后每 5 分钟推进一次），所以轨迹的第 h 小时就是 `eval run` 里种子 0 的第 h 小时。每小时一行：

- `view`：局面数据（`Engine::view_json()`，网页拿到的那份）的摘要；
- `events`、`n`：这一小时里新写的事件的文字（一行一条）的摘要和条数。

第 0 行是开局设定之后、第一次行动之前。两样都不读存档，存档结构怎么变都不影响。`eval golden` 不带 `--bless` 时逐个比对，打印每个玩家第一处不同的小时和是哪一样不同，有不同就以非零状态退出。

环境变量 `BOT_NORESEARCH` 会改机器人的打法，跑对照时不要设。

### 重记过的

- #99 第 6b 步（邻格联动的给出，2026-12-04）：每座有归属类标签的设施多了一条给出，把它的标签给邻格（`{"space": "adjacent"}`），反应表 `adjacent` 行改读邻格给来的标签。七条参考轨迹、教学关、战斗对照、`dump_view` 的局面和开局都没变；变的只有内容数据（`dump_view content` 和文字快照第 2 行里设施多了 `gives`），文字快照除这一行外逐行相同，重新生成。

- #99 第 6a 步（守城半径改成“几格之内”的给出，2026-12-04）：诊所给守军的每回合回血从 `fixture.defender_effects` 挪成诊所自己的给出（`gives`，往哪传 `{"space": {"within": 1}}`），诊所不再有 `fixture`。七条参考轨迹、教学关、战斗对照（含 `surge/clinic`）、`dump_view` 的局面和开局都没变；变的只有内容数据：`dump_view content` 和文字快照的第 2 行（内容数据那一行）里，诊所多了 `gives`、少了 `fixture`，别的设施的 `fixture` 少了空的 `defender_effects`。文字快照除这一行外逐行相同，重新生成。

- #98 第 5c 步（拖架和塔，客户端，2026-12-04）：局面数据多了 `units`（不是人、能出战的我们的东西：小队里的，和格子上有装备槽的）和格子的 `kept_for`。turtle 第 3 小时起造了瞭望点，`units` 里就有它，`view` 摘要从那里起变了，`events` 逐小时相同，重记；其余六条没变。把 `units` 临时不输出再比，七条轨迹都和上一步逐小时相同。文字快照重新生成：和上一步（`472e0fcb…`）比，把菜单编号归一、局面数据行剔掉以后，只多了“随队建筑”那一行和菜单里“给瞭望点装上某件装备”的几项（各带预演段），没有一行被删或改。

- #98 第 5c 步（拖架和塔，引擎和数据，2026-12-04）：新装备拖架（`carriage`，稀有度 0 不掉落）进了工坊的可造列表，瞭望点多了一个装备槽，`SAVE_VERSION` 47。五条参考轨迹（turtle 和教学关除外）从造出工坊那一小时起只有 `view` 摘要变了（局面数据的工坊可造列表多了拖架），`events` 摘要和条数逐小时相同，重记；`eval tutorial --check` 没变（教学关没有工坊）。先把这三处数据（工坊配方、拖架、瞭望点的槽）去掉再比：七条轨迹、文字快照（仍是 `5f325b16…`）、`dump_view` 的三份输出都和这一步之前逐字节相同，所以引擎这边的改动没有改玩法。只去掉工坊配方、留下拖架和瞭望点的槽：七条轨迹也逐小时相同，变化全来自可造列表。文字快照重新生成：和去掉新数据的那份比，把菜单编号归一、局面数据行剔掉以后，只多了每个种子 27 处的“工坊能造”里的拖架、菜单里“在工坊造拖架”一项和它的预演段。战斗对照没变（`tests/golden.rs` 没有新场次）。

- #94 第 4c 步（灯蛾，2026-12-03）：新职业灯蛾（`lantern_moth`，能出战又能装配）进了正式局的候选组合（`professions.json` 的 `mixed`），街区定制的职业选项和抽候选的组合里多了它（抽候选的随机结果跟着变），六条参考轨迹从第 2～7 小时起 `view` 和 `events` 摘要都变了（greedy、tactician 第 4 小时，explorer、builder 第 2 小时，turtle 第 3 小时，scholar 第 7 小时），重记；24 小时里没有一个参考玩家招到灯蛾（轨迹里查不到它）。把这一条候选组合去掉再比，七条轨迹逐小时相同；教学关轨迹没变（教学关不出灯蛾），`eval tutorial --check` 没变。局面数据这一步新加的字段（队员的 `riders`、`fittable`，来源的 `cat_name`，战报里的 `host`）在没有灯蛾的局面里都不写。战斗对照里已有的各场没变，`tests/golden.rs` 的职业矩阵多出 `class/lantern_moth` 一行，要 `GOLDEN_BLESS=1` 补记。文字快照同时重新生成（连跑两次 sha256 相同）：和上一份（`b22009fc…`，3d）比，分两步看。先把灯蛾那条候选组合去掉生成一份：只多了 4b 的 `fit` 命令（每个种子“拒绝的命令”一段多了 `fit` 和它的几条拒绝理由，命令参考多了一行）和内容数据那一行（多了灯蛾职业、`filter_erosion` 技能），其余逐行相同。再放回候选组合：和去掉的那份比，文字一行没变，只有 36 行局面数据不同，都是街区定制选项的职业列表里多了灯蛾。

- #96 第 3d 步（来源显示，2026-12-03）：局面数据的队员多了 `given`（别处给的、实际带着的标签和被动，各带来源，`mech::carry`），持有条令以后队员身上就有，六条参考轨迹从第 3、4 小时起（教学关从第 10 行起）`view` 摘要变了，重记。把这个字段剔掉再比（视图里临时不输出它），七条轨迹逐小时相同。文字快照同时重新生成：和上一份（`f9c70f68…`）比，删掉新加的“别处给的”行、剔掉局面数据里的 `given` 以后逐行相同。战斗对照没变。

- #94 第 2d 步（玩家摆位置，2026-12-03）：局面数据的小队多了 `cells`（六格各是谁）和在外时的 `pending_cells`，七条轨迹的 `view` 摘要从第 0 小时起都变了，重记。把这两个字段剔掉再比（视图里临时不输出它们），七条轨迹逐小时相同（`view` 和 `events` 都相同），机器人的新规则（`tactician` 的摆位置）开着关着都一样；所以默认摆法下正式局和教学关的玩法没变。战斗对照（`tests/golden.rs`）没变、没有重记。文字快照同时重新生成（存着的那份是 2026-11-29 的，此前已经和主干对不上）：和这一步之前的主干（sha256 `2cf3293a…`）比，删掉新加的站位行、摆位置的菜单项和它们的预演段、拒绝命令里的 `arrange` 段、命令参考里 `arrange` 和改了说明的 `set_squad` 两行，再把局面数据里的 `cells`、`pending_cells` 剔掉，其余逐行相同。

- 阶段 3 S5（亲手派遣、部门）：局面数据多了 `departments` 一块，六条轨迹的 `view` 摘要从第 0 小时起都变了，重记。去掉这一块再比，六条轨迹逐小时相同（`view` 和 `events` 都相同）；greedy 3 个种子 72 小时 `compare --exact` 也相同。所以 S5 没改正式局的玩法。另外修了一处存档前后不一致：路线停在同一面墙前时复用停下原因的战报编号，原来只在战报还在内存里时复用（战报不存档，读档以后会另取一个编号），现在一律复用，内存里没有就按原编号放回去。

- 阶段 3 S6（越占越贵）：改正式局玩法，六条轨迹重记。战斗对照没变（`tests/golden.rs` 的 `held_tile` 占格以后把废材补回 10000：库存算进威胁，不补回来守城战会变）。

- 阶段 3 S4 和 S5、S6 合并（2026-11-28）：`SAVE_VERSION` 9；涨价改成只在教学关（`balance.json` 的 `costs` 是中性的，随机地图占格不要钱、建筑倍数 1），所以随机地图又回到 S6 以前的玩法，再加上 S4 的血量。六条轨迹重记，战斗对照没变、没有重记。greedy 3 个种子 72 小时：占地 74/70/73（S6 以前 74/67/74），成果 966/920/918。

## 读数

```bash
cargo run -q --profile fast --example eval -- run greedy --seeds 3 --hours 72 --out /tmp/x.json
cargo run -q --profile fast --example eval -- compare eval/baseline-pre-refactor/greedy.json /tmp/x.json --exact
```

六个玩家都这样跑一遍。`--exact`：每个指标的每个种子、每个命令的次数都相等才算过，否则列出不同的 key 并以非零状态退出。

2026-11-28 在 `760611e` 上重跑了 greedy，和存着的 `baseline-pre-refactor/greedy.json` 逐字节相同（连跑两次也相同），所以六份基线没有重记。

## 会话重放

`final.json` 多了可选字段 `view_sha`（终局局面数据的摘要，见 [docs/eval-interface.md](../../../docs/eval-interface.md)）。重放时有这个字段就比。

```bash
cargo run -q --profile fast --example eval -- session eval/sessions/2026-11-28-m1b/haiku-casual-s0
cargo run -q --profile fast --example eval -- session eval/sessions/*/*/ --bless
```

`--bless` 只凭一个还对得上的指纹重记另一个：存档对得上就补 `view_sha`；`view_sha` 对得上而存档对不上（`SAVE_VERSION` 加一之后）就重记 `save_sha` 和 save.json。其余的不动并列出来。

2026-11-28 补 `view_sha` 的结果：21 个会话里 5 个存档指纹还对得上，已补上；16 个在这之前就已经过期（是在更早的版本上玩的），原样没动。

| 补上了 | |
|---|---|
| `2026-11-28-m1/` | `haiku-casual-s0`、`haiku-conqueror-s2` |
| `2026-11-28-m1b/` | `haiku-casual-s0`、`haiku-conqueror-s2`、`haiku-planner-s1` |

| 没动 | 原因 |
|---|---|
| `2026-11-27/haiku-collector-s0` | 重放出的存档和 `save_sha` 不同 |
| `2026-11-27/haiku-conqueror-s0`、`sonnet-planner-s0` | 重放时有命令被拒绝 |
| `2026-11-28-m1/haiku-planner-s1` | 重放出的存档和 `save_sha` 不同 |
| `2026-11-28/haiku-casual-s0`、`haiku-conqueror-s0`、`haiku-planner-s0` | 重放出的存档和 `save_sha` 不同 |
| `2026-11-28/` 其余 9 个 | 重放时有命令被拒绝 |

所以重构期间会话重放这一项能用的是上面 5 个。**阶段 3 S4 起这 5 个也过期了**（S4 之前录的，见上面“阶段 3 S4 重记”），重放只读体感和打分。

**这 5 个都是 S4 以前的录像**（阶段 3 S4 起血量保留，S5 起局面数据多了 `departments`，合并后 `SAVE_VERSION` 9），现在重放全部报 stale（`eval session` 只给警告、只留 `llm.feel.*` 和 `llm.score.*`，不算失败），录像原样留着，不重记。`cargo test` 里没有重放这几个目录的测试（`tests/session.rs` 只用当场生成的会话），所以不用改测试。

## 文字快照

```bash
cargo run -q --profile fast --example text_snapshot -- /tmp/snap.txt
sha256sum /tmp/snap.txt     # 应为 5ad4f0adb266faa85d5fc3faa59741c82a96a1083d5d36853bfb6ee0c00c5668（2026-12-04 #99 6b 重新生成）
xz -dc eval/golden/text_snapshot.txt.xz | diff - /tmp/snap.txt | head     # 不同时看是哪一段
```

输出是确定的（连跑两次逐字节相同），但有 45 MB、13173 行，所以存的是 `xz -9` 压过的（370 KB）。阶段 3 S4～S6 合并后重新生成过：S4 加了血量、医疗、用药线，S5 加了“[部门]”和派遣菜单；S6 的涨价现在只在教学关，随机地图又能占满，所以快照回到 S4 的大小。先比 sha256，不同再解压找是哪一段（每段以 `## ` 开头，写着种子和小时）。

阶段 3 S7 重新生成过（13263 行，连跑两次 sha256 相同）：和 S4～S6 合并后的快照比，唯一的不同是每个种子的“拒绝的命令”一段多了新命令 `leave_map`（“这一章还没打完”）；随机地图的局面和菜单一个字没变。S7 的局面轨迹（`eval golden`）六条都对得上，没有重记：新加的局面块在随机地图上都不写。

## 用时

记录时的机器是 4 核。重构每一步之后 `eval run greedy --seeds 3 --hours 72` 不超过基线的 1.5 倍，超了先查原因。

| 命令 | 用时 |
|---|---|
| `cargo run -q --release --example eval -- run greedy --seeds 3 --hours 72 --out /tmp/x.json` | 115 秒、121 秒（连跑两次，已编译好） |
| `cargo run -q --release --example eval -- golden` | 9 秒 |
| `cargo run -q --release --example text_snapshot -- <文件>` | 约 165 秒 |
| `cargo test`（调试构建，已编译好） | 约 25 秒，其中战斗对照 0.4 秒 |

1.5 倍的线是 180 秒（按两次里慢的那次算）。换机器要先在 `760611e` 上重新量一次基线。

2026-11-29 重记时重新量了一次（同一台 4 核机器，单独跑）：`6558f86` 上 greedy 3 个种子 72 小时 115 秒，和上表一样，所以 1.5 倍的线仍按 180 秒算。六个玩家三个一批同时跑时，每个要 300 到 550 秒（explorer、turtle 最慢），这是抢核的结果，不拿来比。
