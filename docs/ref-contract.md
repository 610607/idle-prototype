# 引用契约

2026-12-02。起因：设计者要求同一个概念（标签、反应、建筑、敌人族、条令、资源、队员、街区、格子……）在网页、文字版、以后的 iOS 版里，出现在任何地方都是同一个元件，点开的行为一致。巡检（`docs/web-audit.md` 第 8 类）数出 1210 处“裸名字”，根因在引擎：视图里指向东西的字段大多只给一个名字字符串，引擎写好的句子里名字只是方括号括起来的字，客户端只能按名字回查，而且只认得标签。

这份契约是引擎这一侧的：视图里每个指向东西的地方给同一种结构（**引用**），句子里提到东西的地方给一份**分段表**，词条表按“种类 + 编号”查得到每一种东西的卡。网页怎么用是下一批的事；用法只需要一个入口：“引用 → 元件”。

## 一、引用长什么样

`client::refs::Ref`（网页 `types.ts` 的 `Ref`）：

```json
{"kind": "tag", "id": "shock", "term": "tag.shock", "name": "震荡", "icon": "tag-shock", "open": "card", "family": "state"}
{"kind": "tile", "id": "112", "term": "tile.112", "name": "H8", "open": "fly", "xy": [7, 7]}
{"kind": "district", "id": "3", "term": "district.3", "name": "南门菜场", "open": "panel", "color": 8}
{"kind": "op", "id": "17", "term": "op.17", "name": "林小满", "icon": "medic", "open": "panel"}
```

| 字段 | 意思 |
|---|---|
| `kind` | 种类，封闭的枚举（下表），没有兜底 |
| `id` | 种类里的编号（字符串；队员、候选人、小队、街区、格子是数字的十进制写法） |
| `term` | 词条 id，`<kind>.<id>`：词条表的键，也是网页元件的 `data-term` |
| `name` | 现在显示的名字（没碰出过的反应、反应牌写“？？？”，和词条卡一致） |
| `icon` | 图标 id（`icons/pixel/<id>.txt`），没有就不写 |
| `open` | 点了以后做什么：`card` 弹词条卡、`panel` 跳到它自己的面板、`fly` 镜头飞到那一格 |
| 附加 | 只给该种类要的最少信息：标签 `family`（牌子的颜色类别），街区 `color`（色板编号），格子 `xy`（列、行），反应 `at`（场合） |

种类表在数据层 `data::refs::RefKind`（加一种东西就在那里加一项，`id()`、`open()` 不写全编译不过）：

| 种类 | 是什么 | 编号 | 打开方式 |
|---|---|---|---|
| `tag` | 标签 | 标签 id | 卡片 |
| `reaction` | 反应表的一行 | 行 id | 卡片 |
| `facility` | 建筑 | 设施 id | 卡片 |
| `kin` | 敌人族 | 族 id | 卡片 |
| `enemy` | 一种敌人 | 敌人 id | 卡片 |
| `doctrine` | 条令 | 条令 id | 卡片 |
| `res` | 资源 | 资源 id | 卡片 |
| `equip` | 装备 | 装备 id | 卡片 |
| `trait` | 特质 | 特质 id | 卡片 |
| `skill` | 技能 | 技能 id | 卡片 |
| `class` | 职阶 | 职阶 id | 卡片 |
| `profession` | 居民的职业 | 职业 id | 卡片 |
| `policy` | 街区政策 | 政策 id | 卡片 |
| `special` | 特别队员 | 特别队员 id | 卡片 |
| `rule` | 自动化 | 自动化 id | 卡片 |
| `task` | 新手任务 | 任务 id | 卡片 |
| `armory` | 军械 | 军械 id | 卡片 |
| `modifier` | 局面修正 | 修正 id | 卡片 |
| `department` | 部门 | 部门 id | 卡片 |
| `unlock` | 解锁 | 解锁 id | 卡片 |
| `map` | 固定地图 | 地图 id | 卡片 |
| `mission` | 任务板上的任务（#259） | 任务 id | 卡片 |
| `rift` | 裂隙的一种 | 裂隙种类 id | 卡片 |
| `word` | 界面用语（告急、敌袭……） | 用语 id | 卡片 |
| `at` | 反应表的场合 | 场合 id | 卡片 |
| `family` | 标签的族 | 族 id | 卡片 |
| `op` | 一名队员 | 实体编号 | 面板（队员详情） |
| `candidate` | 一名候选人 | 候选人编号 | 面板（候选人详情） |
| `squad` | 一支小队 | 小队编号 | 面板（小队） |
| `district` | 一个街区 | 街区编号 | 面板（街区） |
| `tile` | 一格 | 格子下标 | 镜头飞到格子 |

种类的中文名在 `locales/zh-CN/engine.json` 的 `ref.kind.<种类>`。

## 二、句子里的引用：分段表

引擎写好的句子（事件、待办条、每格的事、战报日志、诊断、词条卡里反应行的说法……）在 JSON 出口给两份：原来的纯文字字段不变，旁边多一个 `<字段>_segs`：

```json
{
  "text": "H8 告急：驻守撑不住了",
  "text_segs": [
    {"text": "H8", "ref": {"kind": "tile", "id": "112", "term": "tile.112", "name": "H8", "open": "fly", "xy": [7, 7]}},
    {"text": " 告急：驻守撑不住了"}
  ]
}
```

规矩：

- 每段 `{text, ref?}`。各段的 `text` 拼起来**逐字等于**旁边的纯文字（测试拴着）。
- 提到的东西写在一对括号里时（`〔〕` `「」` `[]` `【】`），括号算进这一段的 `text`；客户端画元件时可以丢掉括号。
- 字符串字段 `x` 旁边是 `x_segs: Seg[]`；字符串数组 `xs` 旁边是 `xs_segs: (Seg[] | null)[]`，和 `xs` 对齐，这一项没提到东西时为 `null`。没提到任何东西的句子不带 `_segs`。
- 数组里的元组也照原有位置对齐：如 `trust_factors` 的 `[名字, 数值]`，对应的分段项是 `[Seg[], null]`；名字没提到可打开的对象时整项是 `null`。
- 这条规矩是**通用的**：任何字段只要它的句子提到了东西，出口就自动加 `_segs`，不为哪个字段、哪种东西写特例。

### 怎么做到的（引擎内部）

- 本地化层（`l10n`，不认识任何种类）给一个线程内的开关 `with_refs`。开着时 `l10n::mark(种类, 编号, 名字)` 用三个私用区字符（U+E000、U+E001、U+E002）把名字包起来，里面带着种类和编号；关着时它就是名字本身。标记经得起后面任何 `t!`、`format!`、`join`。
- 写句子的地方把名字换成提及：`Tag::said()`、`Res::said()`、`SkillDef::said()`、`ReactionDef::said()`、`board::said(格子)`、`Squad::said()`、`District::said()`、`RefKind::X.mark(编号, 名字)`。开关关着时这些和原来的名字一模一样，所以**文字版、日志、评估工具、存档、参考轨迹里的纯文字一个字不变**。
- 只有 JSON 出口打开开关：`Engine::view_json`、`Engine::json(|e| …)`（网页的 `report`、`trip_battle`、`garrison_options`、`preview_surge`、`preview_sortie`、`routine`、`glossary`、`research_impact` 都走它）、`dry_run_json`、`debug_json`。出口在开关里算好值，写成 JSON，再由 `client::refs::attach` 把每个带标记的字符串换回纯文字、旁边加 `_segs`，标记里的“种类 + 编号”在这里换成完整的引用。出口之外留不下任何标记（测试检查 JSON 里没有剩下的标记）。缓存（敌袭表、整圈预测）在打开开关之前先算好，不会把标记存进去。
- 存档不存渲染好的句子这条规矩不变：事件是 `Text`（key + 参数），提及存成参数里的 `Arg::Ref {kind, id, shown}`（`RefKind::kept`、`board::mention`、`Squad::mention`、`District::mention`、`GameState::op_mention`）；内容名字本来就存成 `<种类>.<编号>.name` 这个 key（`l10n::name`），渲染时自动当成对那一样东西的提及。存档结构因此变了，`SAVE_VERSION` 38 → 39。
- 战报日志是例外：它本来就是战斗时写好的文字（留着要回放的战报存在存档里）。要留日志的战斗（`record`）整段在开关里跑，所以存下的日志文字带着标记；读它的地方取 `l10n::plain`（文字版的战报经 JSON 出口；`tests/golden.rs` 的摘要按去掉标记的文字算，所以战斗本身没变时摘要不变）。

## 三、词条表：按“种类 + 编号”查得到每一种

`client::glossary::Glossary`：

- `terms`：原来的几种（标签、反应、场合、族、用语、这一局开了的建筑、敌人族），样子不变。
- `more`：引用契约补上的种类。网页现在按老种类表读 `terms`，迁到引用契约之前先分开放，免得旧代码查出不认识的种类。
  - 内容里的东西各一张说明卡：资源（是什么；从哪来：哪些建筑产出、裂隙、出击打赢；用在哪：招募、研究、治疗、哪些建筑要它、工坊造什么要它，都从内容和数值表读，不认资源 id）、条令、敌人（族、规则、会挂的标签）、装备、特质、技能、职阶（有哪些技能）、职业（练出来是什么职阶）、政策、特别队员、自动化、新手任务、军械、局面修正、部门、解锁、地图、裂隙，以及这一局还没开的建筑。
  - 局面里的东西各一张指路的卡（名字、图标和引用一样，`open` 是 `panel` 或 `fly`，说明写“点开是队员详情”之类）：每名队员、候选人、小队、街区，和棋盘上每一格。
- 每张卡多了 `open`（打开方式），`kind` 是 `RefKind`。
- 查：`Glossary::lookup(种类, 编号)`、`get("<种类>.<编号>")` 两边都查；`named(名字)` 给出叫这个名字的全部卡（跨种类重名时不止一张）；`find` 是原来的按名字/去前缀的 id 找，有歧义取第一张。

## 四、文字版

- `agent_cli term <存档> <种类>.<编号>`（或 `<种类> <编号>`）按种类和编号查，例如 `term tag.medical`、`term facility clinic`、`term tile 112`（格子转到原来的地块详情）。
- 按名字查而名字跨种类重名时，先一行列出每一种的“种类.编号”，再把每一张卡都印出来（不再悄悄取第一张）。
- 什么都没查到时，列出卡片类的词条，再列出能用的种类。
- `agent_cli term <存档> <词> --json`：查到的卡（重名时几张）各带它的引用，卡里的句子按上面的规矩分段。
- `agent_cli show <存档> --json`：视图 JSON（`Engine::view_json`），带引用和句子分段。
- 普通文字输出不变（开关关着，句子里没有标记）。

## 五、视图里的旧字段 → 新字段

视图和预测的展示信息读引用，不再传重复的名称、图标、坐标名等旧字段。命令、索引和判断仍需要的编号（如 `id`、`tile`、`op`）照留；非实体状态保留独立字段，实体使用引用。句子原文仍保留，搭配分段表使用。

| 结构（`types.ts`） | 旧字段 | 新字段 |
|---|---|---|
| `TraitView` | `id` `name` `icon` | `ref`（trait） |
| `SkillView` | `id` `name` `icon` | `ref`（skill） |
| `GrowingView` | `id` `name` | `ref`（trait） |
| `ItemView` | `id` `name` `icon` | `ref`（equip） |
| `CraftsView.recipes[]` | `facility`（名字） | `facility_ref` |
| `OpView` | `id` `name` `icon` | `ref`（op） |
| `OpView` | `class` `class_name` | `class_ref` |
| `OpView` | `special` | `special_ref` |
| `OpView` | `status`（句子） | `status_segs` |
| `HealthView.carried[]` | `id` `name` `icon` | `ref`（tag） |
| `CandidateView` | `id`（和 `op.name`） | `ref`（candidate） |
| `RiftView` | `kind` `name` | `ref`（rift） |
| `TileView` | `i` `label` | `ref`（tile） |
| `TileView` | `district` | `district_ref` |
| `TileView` | `usage` | 设施用 `usage_ref`；民居和空地是状态，分别用 `usage_state: "housing"` 和 `usage_state: "none"` |
| `TileView` | `garrison` | `garrison_ref` |
| `TileView` | `former` | 设施旧址用 `former_ref`；曾是民居用 `former_housing: true`，不造民居词条 |
| `TileView.links[]` | `near`；`category`（名字） | `near_ref`；`category_ref` |
| `TileView.matters[]`（`MatterView`） | `op` `candidate` `district` `squad` `facility`；`text` | `op_ref` `candidate_ref` `district_ref` `squad_ref` `facility_ref`；`text_segs` |
| `DefendRowView` | `id` `term` `name`；`tag` | `ref`；`tag_ref`；`effects_segs` |
| `MusterView` | `tile` `label`；`facility` `name` `icon` | `tile_ref`；`facility_ref` |
| `HoldView` | `tile` `label` | `tile_ref` |
| `EnemyBrief` | `id` `name` `icon`；`kin` `kin_name` | `ref`；`kin_ref` |
| `TalentView` | `prof` `name` `icon` | `ref`（profession） |
| `PolicyOption` | `id` `name` | `ref` |
| `DistrictView` | `id` `name` | `ref`（带 `color`） |
| `DistrictView` | `policy` | `policy_ref` |
| `DistrictView.specialty[]` | `id` `name` | `ref`（tag） |
| `CustomizeOption` | `prof` `prof_name` `prof_icon` | `prof_ref` |
| `CustomizeClass` | `id` `name` `icon` | `ref`（class） |
| `TripView` | `drops`（装备 id） | `drops_refs` |
| `TripView.results[]`、`stopped` | `tile` `label` | `tile_ref` |
| `PassedView` | `tile` `label`；`id` `name` | `tile_ref`；`ref`（reaction） |
| `SquadView` | `id` `name` | `ref` |
| `WaitView` | `op`；`text` | `op_ref`；`text_segs` |
| `DepartmentView` | `id` `name` | `ref` |
| `FacilityOption` | `id` `name` `icon`；`category`（名字）；`profession` | `ref`；`category_ref`；`profession_ref` |
| `TideView` | `tile` `label`；`source` | `tile_ref`；`source_ref` |
| `PendingView` | `tile` `op` `candidate` `district`；`text` | `tile_ref` `op_ref` `candidate_ref` `district_ref`；`text_segs` |
| `GameEvent`（`view.events[]`） | `text` | `text_segs` |
| `SpecialView` | `id` `name` | `ref` |
| `OrgView.rules[]` | `id` `name` | `ref` |
| `OrgView.history[]` | `modifier_name` | `modifier_ref` |
| `OrgView.carry` | `op` `name`；`traits` `trait_names` | `op_ref`；`trait_refs` |
| `PreviewView` | `modifier` `modifier_name` | `modifier_ref` |
| `View` | `modifier`（三元组） | `modifier_ref`（名字与编号）；`modifier_desc`（说明，画面和文字不变） |
| `View` | `depot`（建筑 id） | `depot_refs` |
| `NextUnlock`（`view.next[]`） | `id` `name` | `ref`（unlock） |
| `TaskView` | `id` `name` | `ref` |
| `DoctrineView` | `id` `name` `icon`；`links_held`（名字） | `ref`；`links_held_refs` |
| `CodexEntry` | `id` `name` | `ref`（reaction） |
| `TagChip` | `id` `name` `icon` | `ref` |
| `ArmoryView` | `id` `name` `icon` | `ref` |
| `GarrisonOption` | `op` `name` `icon`；`busy` | 队员的名字和图标由 `op_ref` 提供；民兵仍为 `op: null`，不带引用，网页使用本地化文案和现有民兵图标；`busy_segs` |
| `RouteStep` | `tile` `label` | `tile_ref` |
| `PassStep` | `id` `term` `name`；`tag`；`gives.tag` | `ref`；`tag_ref`；`gives.tag_ref`；`effects_segs` |
| `ReactionHint` | `id` `term` `name`（见过的） | 见过的反应用 `ref`；未发现用 `known: false`，不露引用、编号或名字 |
| `SortiePreview.locks[]` | `tile` `label`；`squad` `name` | `tile_ref`；`squad_ref` |
| `Diagnosis` | `tile` `label`；`tag`；`text` `body` | `tile_ref`；`tag_ref`；`text_segs` `body_segs` |
| `LogEntry`（战报日志） | `text` | `text_segs` |
| `GlossaryRow`（词条卡里反应表的行） | `when` `line` `effects` | `when_segs` `line_segs` `effects_segs` |

迁移前盘点了 79 处名称或编号（`view.rs` 64、`api.rs` 10、`matters.rs` 5）；并非 79 处都要删除：用于寻址的编号仍保留，并为同一实体提供引用；句子则使用分段表。

Rust 视图结构体直接定义输出字段。评估会话协议升到 4，旧会话不能重放；新会话仍精确比较 `view_sha` 和 `save_sha`。

## 六、接了分段的句子 / 还没接的

接了（提到的东西都带引用）：

- 事件（`view.events[].text`）：格子、小队、队员、街区（事件参数里的 `Arg::Ref`），以及存成 `<种类>.<编号>.name` 的内容名字（自动化、职业、条令、反应、装备、任务、解锁、部门、军械、局面修正……）。
- 待办条（`pending[].text`）和每格的事（`tiles[].matters[].text`）：格子、小队、街区、队员、候选人、建筑、装备。
- 战报日志（`LogEntry.text`）：出手和挨打的单位（队员、敌人、建筑；民兵、守卫没有种类，留纯名字）、标签、反应、技能、来源（特质、装备、条令、建筑、敌人族）。
- 战报诊断（`Diagnosis.text/body`）：格子、标签、见过的反应。
- 队员状态（`OpView.status`）、小队在等（`WaitView.text`）、驻守候选的“忙”（`GarrisonOption.busy`）：小队、格子、队员。
- 词条卡里反应表的行（`when`、`effects`、`line`）、敌人规则、族的“惯用”：标签。

- 提示和章末（`hint.text`、`chapter_end.text`）：模板以 `{种类.编号.name}` 引入内容名称，短名可用 `.short`，同一句话写进事件时也走同一个模板。内容中反应牌和它的反应同名，模板用 `{tag.编号.name|reaction.编号.name}` 指向反应牌，同时只翻译一次名字。
- 试运行（`Delta.label`、格子清单）、联动（`Carrier.line`、`Links.verdict`、`TileRow.line`）、本局套路和研究影响的句子。
- 命令被拒的原因（`command_json.error`）和文字版会话的观察正文（`agent_cli session … --json` 的 `text`）；会话只加可选字段，`protocol` 不变。
- `view.trust_factors`（目前能引用的因子是告急，由产出因子的地方给出：`economy::TrustFactor::mentions`，视图只照着标；其他泛称保留纯文字）和 `RiftView.resident`（裂隙定义指定的职阶）。

## 七、客户端怎么接

1. 一个元件：`<RefChip ref={r} />`（名字 + 图标 + 该种类的样式，标签按 `family` 上色、街区按 `color`）。点了按 `open`：`card` → 按 `r.term` 在 `glossary.terms` 和 `glossary.more` 里找卡；`panel` → 跳到 `kind` 对应的面板，编号是 `r.id`；`fly` → 镜头飞到 `r.xy`。
2. 一个句子元件：`<Said text={x} segs={x_segs} />`：有 `segs` 就逐段画（有 `ref` 的段画成 `RefChip`，括号可以丢掉），没有就画纯文字。
3. 字段迁移：凡是现在拿 `name`/`label` 画字的地方，换成拿旁边的 `ref`；名字字段在网页不再读以后删掉（见上表）。

### 网页元件尺寸与留白

- 坐标、建筑、标签、反应、资源和其他引用牌共用 **24px** 边框盒；紧凑牌统一 **22px**，分别留 **20px / 18px** 的图标槽。边框 **2px**，文字行高 **1**，内容在盒内居中。棋盘远景色点不是牌，操作按钮也不按牌的高度缩小触区。
- 正文 `Said` 保持正常的文字换行，牌以文字中线对齐；文字和牌、相邻两张牌之间留 **4px**。左括号后、右括号前，以及牌后紧跟「。，、；：！？」时留 **2px**，不改句子的原文。结构化元件行默认间距 **6px**，按各元素的盒子中线居中（造价、标签读写、路过、守城等）。
- 有牌的正文行在牌上下各留 **4px**，完整牌至少占 **32px** 行高、紧凑牌至少占 **30px**；相邻行的牌边框之间至少留 **8px**。结构化元件行换行及建造选项各组之间也留 **8px**；普通无牌段落沿用原行高。
- 建造选项的正文、牌和说明词，以及造价、标签读写、路过和守城行中的牌和说明词，统一用 **12px**。嵌入其他正文的牌随所在段落的字号、字重和文字颜色，用淡边框和淡底色融入正文，不缩小牌盒或点击区。结构化牌保留原色，说明词可用颜色区分。
- 底栏的坐标、建筑、等级、分隔点各占一项，都在同一条中线上。标题空间不足时建筑名可省略，坐标和等级不拆行。

## 八、测试

`engine/src/client/refs.rs` 的测试：

- (a) 每个内置场景和三局随机地图（开局后推六小时），视图、词条表、存下的战报的 JSON 里，每一个引用的 `term` 都在词条表里查得到；句子里每一个提及都解析得到。
- (b) 同一种类里（内容的卡）名字不重复（没碰出过的“？？？”不算）；跨种类重名的列出来（`cargo test --profile fast --lib names_are_unique -- --nocapture`）。
- (c) 每个 `_segs` 的各段拼起来逐字等于旁边的纯文字；JSON 出口的全部文字（去掉引用和分段字段）和不开开关的视图逐字一致；JSON 里不剩标记。
- 文字版按“种类 + 编号”查得到每一种，重名时列出每一种。

## 九、跨种类重名（2026-12-02，`midgame` 场景，交设计者定是否改名）

| 名字 | 种类 |
|---|---|
| 威胁 | 解锁、用语 |
| 工坊 | 标签（类别）、建筑 |
| 自动治疗 | 自动化、解锁、用语 |
| 研究队列 | 自动化、解锁 |
| 接线员、老邮差、雾中人 | 职阶、特别队员 |

另外：反应牌（标签）和它的反应同名，这是设计（牌和反应是一回事）；标签“医疗”和建筑类别“医疗”是同一个标签（建筑的类别就是它带的归属类标签），资源已改名“药品”。名字不再是区分的依据：引用和文字版都按“种类 + 编号”。
