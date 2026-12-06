# engine：v1 规则引擎

Rust 写的确定性规则引擎。客户端（网页、以后的 iOS）只做两件事：发 JSON 命令进来，拿视图 JSON 出去。

## 约定

- **整数**：百分比一律用万分比（bp），没有浮点。
- **确定性**：随机数只来自存档里的 SplitMix64 种子；只用 `BTreeMap`/`Vec`，不依赖哈希顺序。战斗本身不掷骰子，同样的输入一定打出同样的结果，所以战报可以随时重放。
- **内容编进二进制**：`content/*.json` 在编译时用 `include_str!` 嵌入，启动时校验一次（引用、标签原则）。
- **离线 = 在线**：`kernel::clock::advance` 是离散事件循环（机制层在 `mech::sim` 接入）（整点经济、敌袭、小队往返、自动化），离线多久都走同一条路径；测试保证在线逐秒推进和离线一次跳过的结果逐字节相同。

## 分层和模块

源码分六层，每层只用它前面的层（`tests/layers.rs` 检查）；每层放什么、游戏层内部怎么分组、加词条、加效果、加机制各改哪里，正本是 `docs/architecture.md`，这里只列个目录。

| 层 | 目录 | 内容 |
| --- | --- | --- |
| 本地化 `l10n` | `src/l10n/` | 文字目录（`locales/`）、`t!` / `txt!`、存档里的文字 |
| 引擎 `kernel` | `src/kernel/` | 不知道尺寸的方格几何（`geom`）、种子随机（`rng`）、离散事件时钟（`clock`，`Timeline`）、存档信封（`save`，`Saved`）、哈希（`hash`）、实体表和容器（`entity`） |
| 数据 `data` | `src/data/` | 通用部分 `data::grammar`（条件式、事件、动词登记表的格式）；这个游戏的词汇、定义表、效果句式（`sentence`）、数值表、棋盘（`board`）、固定地图和节奏（`maps`，`Pace`）、钩子（`hooks`）、场景格式（`scene`）、加载和交叉校验 |
| 规则 `rules` | `src/rules/` | 不认识任何游戏的规则件：事件总线、条件式的读法、动词执行表、“每隔多久”、容器的读写 |
| 游戏 `mech` | `src/mech/` | 这个游戏的状态（`state`，`SAVE_VERSION`）和全部规则，分 11 组（`tests/decouple.rs` 的 `GROUPS`）：战斗（`battle`、`effects`、`verbs`、`listen`）、经营（`economy`、`layout`、`zoning`）、守城（`field`、`defense`）、路线（`routes`：出发时预先打完整趟，按时间线记图鉴，回来时结算）、研究和图鉴（`doctrine`）、玩家操作（`territory`、`roster`、`squads`）、预测（`preview`、`impact`）、时钟和命令分发（`sim`、`commands`、`registry`）、调试（`scene`、`sandbox`、`debug`）等 |
| 客户端 `client` | `src/client/` | `Engine` 门面（`api`：命令、预测、战斗重放）、视图（`view`）、词条（`glossary`）、文字版和试玩会话（`textui`）、wasm 绑定（`wasm`） |

## 目录和命令

`engine/` 是一个工作区：规则引擎（本目录的 `src/`）和评估工具库 `evalkit/`（机器人、测量、评估者，见 `docs/balance-eval.md`）。在 `engine/` 下 `cargo test`、`cargo fmt` 两个都管；`cargo test` 也会把所有脚本编译一遍，所以脚本不会悄悄编不过，但探索脚本的输出没有测试。

```bash
cargo test --profile fast                    # 引擎和评估工具的全部测试（整套检查用仓库根目录的 scripts/check.sh）
```

**评估工具**（`evalkit/examples/eval.rs`，用法见 `docs/balance-eval.md`、`docs/eval-interface.md`）：

```bash
cargo run --profile fast --example eval -- run greedy --seeds 8 --hours 168 --out /tmp/g.json   # 参考机器人跑一批种子，记指标
cargo run --profile fast --example eval -- review /tmp/g.json      # 对照设计目标和基线出报告
cargo run --profile fast --example eval                           # 不带参数打印用法；子命令说明在 eval.rs 开头
```

**文字版和试玩**（`src/client/textui.rs`，`docs/llm-playtest.md`）：

```bash
cargo run --profile fast --example agent_cli -- new <存档> <种子>   # 局面 + 编号菜单，给 LLM 玩家用；不带参数看用法
cargo run --profile fast --example agent_cli -- do <存档> 1 3 --wait 4 --note "理由"
cargo run --profile fast --example agent_cli -- session new <目录> --seed 0  # 试玩会话（src/client/textui/session.rs，docs/eval-interface.md）：固定日程、菜单 id、感受和打分；obs / act / serve
cargo run --profile fast --example autoplay -- <存档> <种子> 72 4   # 同节奏的脚本玩家对照（BOT_NORESEARCH=1 关研究）
```

**开发小工具**：

```bash
cargo run --profile fast --example text_snapshot -- <文件>        # 挪文字前后各跑一次，输出要逐字一致（docs/i18n.md）
cargo run --profile fast --example web_fixtures                   # 网页文字快照用的存档（web/scripts/text_dump.mjs）
cargo run --profile fast --example midsave 1 60 $(date +%s)       # 自动玩家玩 60 小时，打印一份结束在此刻的存档（网页「从文本读档」）
cargo run --profile fast --example dump_view                 # 打印一份视图 JSON
cargo run --profile fast --example battle                    # 打一场示例战斗，打印因果链
```

**探索脚本**：一次性的玩法和数值研究，结论写在文档里。保留它们是为了能复现文档里的数字；游戏改过以后输出不保证和文档一致，要正式的读数用 `eval`。

```bash
cargo run --profile fast --example bot 3 72       # 自动玩家跑 3 个种子各 72 小时，打印资源和节奏表（docs/play-guide.md 的数据来源；正式读数用 eval run / eval timeline）
cargo run --profile fast --example militia        # 各圈层：民兵 / 单人驻守 / 三人小队的胜率（docs/gameplay-exploration.md）
cargo run --profile fast --example opening        # 开局总部第一次敌袭
cargo run --profile fast --example synergy        # 220 支三人队爬难度梯子：加法模型、两两交互（加 equip 看装备，loop 开闭环）
cargo run --profile fast --example doctrines      # 规则改写发给全队：单独、两两、成套（stack）、汇率（rate）
cargo run --profile fast --example fixtures       # 守城：驻守职业 × 设施固定物组合
cargo run --profile fast --example population     # 人口、岗位、闲置、人才和候选从哪来（docs/ideas.md）
cargo run --profile fast --example customize      # 定制新队员值多少：指定词条 / 稀有度保底（加 loop 开闭环）
cargo run --profile fast --example custcost       # 定制一单的代价：每个能下单的街区，下单和不下单各跑 24 小时比较
```

`population` 和 `custcost` 可以多给一个 JSON 参数临时改数值（`content::patch_balance`，只在内容第一次加载前有效），比如复现人口改稀缺之前的旧数值：

```bash
cargo run --profile fast --example custcost 6 '{"housing_capacity":40,"growth_bp":0,"homeless_leave_bp":0,"natives_base":12,"natives_per_ring":4,"natives_rand":10,"volunteer_div":1000,"score_pop_div":20}'
```

synergy、doctrines、fixtures 的结果和读法见 `docs/gameplay-exploration.md`，population、customize、custcost 见 `docs/ideas.md`。用到机器人的脚本和 `eval` 共用 `evalkit/src/bot/`，改机器人会改它们的输出。

## 数值现状

数值是临时的（设计文档里标了「待定」）。目前用上面几个例子调到「能玩」：

- 敌袭只带出源格 70% 的强度，深入路线抬高关注度后逐步回到满强度。
- 民兵按人数分成最多 3 个单位；住得下、又信任你的居民会出来当志愿民兵。
- 守线战两波之间回 15% 生命；[侵蚀] 每次结算后退一层。
- 第 1–2 圈单人驻守基本守得住，第 3 圈要驻守加民兵，第 4 圈起要好队员、装备和设施配合；三人小队走路线到第 5 圈仍有九成胜率。
