# 设计 v2：机制层内部解耦的方案和护栏

> **2026-12-05 结构已改（#276）**：游戏不再是“一局一局 + 结束本轮 / 轮回”，改成三类图：家（永久大地图）、远征（临时大地图）、任务（只有小地图），见 [三类图的玩法](https://claude.ai/artifact/Trm1rwqZgaZp8hKqfnRpQd)、issue #273 和 M9 里程碑（#257–#269）。设计者 12-05 定：旧的结束本轮、轮回、组织经验、跨局成长**先取消**；教学关结束后留在家里，不再“带走一人一物”（#267）。本文讲这些的段落【已被取代】，保留作记录；其余内容（战斗、标签、城市规则等）不受影响。

2026-11-30，方案稿，待设计者确认（文末“要设计者定的”）。这一轮只出方案和护栏（`engine/tests/decouple.rs`），不搬代码。

上一轮重构（[design-v2-refactor.md](design-v2-refactor.md)）把引擎分成五层，层与层之间单向引用，`tests/layers.rs` 拦着。这一轮管的是**机制层内部**和**客户端里混进去的规则计算**。做法沿用上一轮：一步只搬一样东西，玩法一点不变，每一步对照物逐字节相等才提交。

文里的行号、数字是 2026-11-30 主干（`3eac092`）上的，动手前以代码为准。

## 一句话

- 现在：机制层 30 个文件互相引用 156 处，除了战斗的子文件以外 29 个文件全在一个环里，谁都能绕回谁。加一个系统通常要同时改 `state.rs`、`sim.rs`、`actions.rs`、`commands.rs` 里的两三个：最近 57 个改机制层的提交里，34 个同时动了其中至少两个。
- 改成：机制层分 10 组，从“局面”到“编排”，只许往下引用；系统把自己的命令、定时步骤、自动化**登记**到一张按顺序写好的表里，不再往 `sim.rs`、`actions.rs` 的中心分支里加分支；客户端里的预测和派生数值搬进机制层（主要是新的 `mech/preview.rs`），客户端只取数、翻成文字和视图。
- 分 13 步，前 3 步是“把东西往下挪”，第 4 到 7 步把客户端里的规则搬走，第 8 到 11 步做登记，最后收尾。每步单独提交，对照物逐字节不变。
- 护栏已经加上：往上引用现在 21 处、客户端里直接跑规则的地方 15 处，各列一张清单，只许变短。

## 为什么要做

上一轮之后，“加一个新内容”已经只动数据（JSON 和文字）。但“加一个新机制”还是要动很多地方（`docs/architecture.md`“加一个新机制”那 6 条）：

1. 存的东西加进 `state.rs` 的 `Cycle` 或 `Org`。这两个结构现在有 24 和 17 个字段，研究、军械、解锁、编排、医疗、部门、旧人……每个系统都在里面占几个。
2. 定时发生的事要在 `sim.rs` 的 `Timeline` 实现里三处各加一行（下一次什么时候、这一刻有没有、这一刻做什么），并且插进 `process_instant` 的固定顺序里。
3. 玩家操作要在 `commands.rs` 的 `Command` 加一项、在 `apply` 的大 `match` 里加一支，规则多半写进 `actions.rs`（900 行，管占格、建造、招人、编队、派遣、装备、政策……）。
4. 要预测的，客户端里写一段（`client/api.rs`、`client/view.rs`），它自己复制一份局面、自己调机制层的函数把规则跑一遍。

后果：

- 两个功能同时开发几乎一定在这四个文件上撞车。
- 系统之间没有方向，`sim` 调 `routes`，`routes` 又回头调 `sim`；改一个系统时说不清会牵动谁。
- 客户端里的规则计算没有对照物罩着（局面轨迹只看最终的局面数据），文字版和网页各自再算一遍时容易对不上；评估工具也拿不到这些计算，只能通过 `Engine` 绕。

## 现状（量出来的）

数字由 `cargo test --release --test decouple -- --ignored --nocapture census` 打印，只算非测试代码。

### 机制层文件之间谁引用谁

| 文件 | 行数 | 引用别人 | 被引用 | 引用了谁 |
|---|---|---|---|---|
| `sim` | 1321 | **20** | 6 | actions battle cost defense doctrine economy field mapgen medic operative pace pressure query routes score script state timed unlocks world |
| `routes` | 1070 | 13 | 4 | actions advance battle cost doctrine field medic operative pace pressure sim state world |
| `actions` | 909 | 13 | 8 | battle cost defense doctrine economy medic operative pressure routes sim state world zoning |
| `field` | 351 | 12 | 3 | actions armory battle defense doctrine economy medic pressure query routes state world |
| `commands` | 359 | 12 | 2 | actions advance armory doctrine layout medic script sim state tasks unlocks zoning |
| `defense` | 403 | 9 | 3 | attrs battle doctrine economy field medic sim specialty state |
| `medic` | 508 | 8 | 8 | actions armory battle doctrine operative pace query state |
| `economy` | 741 | 7 | 6 | layout operative pace query sim specialty state |
| `state` | 1023 | 6 | **27** | armory battle commands economy script unlocks |
| `doctrine` | 366 | 6 | 7 | actions attrs battle pressure sim state |
| `unlocks` | 797 | 5 | 4 | battle commands medic query state |
| `script` | 180 | 5 | 3 | economy mapgen operative state unlocks |
| `battle` | 1477 | 1 | **14** | attrs |
| `operative` | 361 | 3 | 9 | attrs battle state |
| 其余 15 个 | | 0 到 4 | | |

- **环**：除了 `effects`（`battle` 的子文件），29 个文件全在同一个强连通块里。互相直接引用的有 20 对，例如 `routes ↔ sim`、`actions ↔ sim`、`field ↔ routes`、`state ↔ unlocks`、`commands ↔ state`、`attrs ↔ battle`。
- **把一切连成一个环的是 `state`**：它是最底下的东西（27 个文件用它），却为了几个存档里的类型去引用 `battle`（战报）、`armory`（军械进度）、`commands`（命令记录）、`economy`（资源种数）、`script`、`unlocks`。只要底下的东西往上指一下，整层就成了一个环。
- **枢纽**：往外引用最多的是 `sim`（20）、`routes`、`actions`（13）、`field`、`commands`（12）；被引用最多的是 `state`（27）、`battle`（14）、`operative`（9）、`medic`、`actions`（8）。
- **往上指的“小工具”**：好几个系统为了一个小函数回头引用编排或操作：`sim::org_level`（组织等级）、`sim::bump_counter` / `apply_battle_counters`（经历计数）被 5 个文件用；`actions::ActResult`、`actions::spend`、`actions::receive_item` 被 5 个文件用。

### 四个枢纽各管什么

**`sim.rs`（1321 行）**：

| 段 | 行 | 内容 |
|---|---|---|
| 小工具 | 23–88 | 组织等级、经历计数（各系统都在用） |
| 开局和换轮 | 91–500 | 新游戏、选图、固定地图开局、本轮成果、离开固定地图、结束本轮防线、带走的人 |
| 时钟 | 509–667 | `Timeline` 实现：下一件事、这一刻有没有事、这一刻按固定顺序做哪些（起身 → 回城 → 敌袭 → 结算 → 自动化 → 特别队员 → 出发 → 定时句式 → 解锁 → 编排） |
| 防线自给 | 670–718 | 巡逻率、自给判断 |
| 自动化 | 720–856 | 五条自动规则的全部规则代码（用药、研究、占格、招人、反击） |
| 特别队员 | 858–950 | 出现条件和进度 |
| 敌袭预报 | 957–965 | 在副本上往后推 |

加一个定时系统要改“时钟”那段的三个函数和顺序；加一条自动化要在“自动化”那段加一支；加一种开局时要做的事要改“开局”那段两条路（随机地图、固定地图，先后不一样）。

**`actions.rs`（909 行）**：至少六个系统的玩家操作放在一起——领地（占格、弃守、反击、连通）、城市（建造、旋钮、政策、优先）、人员（招募、定制、解雇、退役、锁定、带走、战术）、小队（驻守、编队、路线、派遣、强攻）、装备（得到、装备、封存）——外加几个各系统共用的小工具（`spend`、`ActResult`、`claimable_tiles`）。

**`commands.rs`（359 行）**：`Command` 枚举（42 种命令，这是对外的协议）、`apply`（一个大 `match`，分到 13 个文件，成功后再调解锁和编排）、`system()`（命令归哪个解锁组）。

**`state.rs`（1023 行）**：所有存档里的类型。各系统存的字段都长在 `Cycle`（24 个字段）和 `Org`（17 个字段）上。这一份本身问题不大（存档就该在一处），问题是它为了几个类型往上引用了 6 个系统文件。

### 客户端里的规则计算

客户端（`client/`，约 7000 行）该做的是“取数、翻译成文字和视图”。下面这些是在客户端里算规则：

| 文件 | 函数 | 行 | 做什么 | 用到机制层的 |
|---|---|---|---|---|
| `api.rs` | `verdict` | 217–238（22） | 一趟出征的总评（全清、有人倒下、受阻、血不够、输） | `Trip` 的字段 |
| `api.rs` | `laps_ahead` | 240–365（126） | 整圈连算：复制局面，一圈一圈地出发、回城、用药、等人起身，算每小时净产出 | **复制局面**、`actions::set_route`、`routes::try_start`、`routes::commit_trip`、`medic::med_line`、`medic::stand_up`、`medic::health` |
| `api.rs` | `med_short` | 367–391（25） | 药够跑几圈 | `economy::calc`、`balance.lap_med_warn` |
| `api.rs` | `Engine::metrics` | 571–609（39） | 试运行要比的读数 | `economy::calc`、`world::border_tiles`、`actions::alert_tiles`、`actions::claimable_tiles`、`sim::self_sufficient` |
| `api.rs` | `Engine::deltas` | 611–795（185） | 试运行前后对比，**每一项“变好还是变坏”的判断** | 上面的读数 |
| `api.rs` | `Engine::dry_run` | 797–835（39） | 复制局面、执行命令、往后推敌袭预报 | **复制局面**、`commands::apply`、`sim::forecast` |
| `api.rs` | `Engine::garrison_options` | 852–948（97） | 每个候选守军各打一遍下一次敌袭，按守不守得住排序 | `field::preview` |
| `api.rs` | `Engine::trip_battle` | 972–984（13） | 重放一场出征战斗 | `battle::simulate` |
| `api.rs` | `Engine::preview_route` | 986–1050（65） | 试走一条路线，整理成每格一行 | `field::preview` |
| `api.rs` | `Engine::preview_advance` | 1061–1093（33） | 推进令的路、第一趟、能不能走 | `advance::order`、`trip_route`、`next_fight`、`check` |
| `view.rs` | `building_level` | 298–334（37） | 建筑升级的产出加成百分比：**照抄了** `layout::grade_bp` 的查表 | `balance.building_upgrade` |
| `view.rs` | `customize_view` | 473–540（68） | 定制候选人能不能做、缺什么：**照抄了** `actions::customize` 的条件 | `balance.customize_base` |
| `view.rs` | `research_view` 的 `reroll_ok` | 966–969 | 能不能换一批：**照抄了** `doctrine::reroll` 的条件 | `doctrine::pool`、`reroll_cost` |
| `view.rs` | `op_view` 的 `growing` | 1466–1491（26） | 经历特质的进度 | 内容里的 `exp_traits` |
| `view.rs` | `health_view` | 1564–1619（56） | 治疗的档位和“药够治到多少”（二分） | `medic::cost_to`、`balance.heal_step_pct` |
| `view.rs` | `build` 里的待办 | 2198–2243 | 每个能占的格子预判“占了守不守得住” | `field::preview` |
| `view.rs` | `build` 里的街区 | 2026–2045、2259–2270 | 人才进度和预计几小时、政策可选的条件（照抄了 `trust_policy` 的判断） | `balance` |
| `textui.rs` | `dispatch_options` | 2148–2228（81） | 能派遣去哪：**照抄了** `actions::dispatch` 的三条条件（有人站着、挨着没告急的己方格、路线不经过能占的格） | `routes::passes_claimable` |
| `textui.rs` | `goal_tiles` | 2333–2353（21） | 固定地图的目标格（读编排的条件） | 地图的 `script`、`ending` |
| `textui.rs` | `menu` 里的反击 | 2476–2490 | 复制整个 `Engine` 试一下反击能不能解除告急 | **复制局面**、`Engine::command` |

不算规则计算、留在客户端的：缓存（`tide`、`squad_laps` 按修订号缓存）、把战报和出征整理成视图、文字版挑哪几个目标放进菜单（`route_options`、`advance_options` 是菜单策略，它们调的预测走 `Engine`）、所有 `t!` 文字。

## 分组

机制层的文件分成 10 组，从下往上。**一个文件只能引用同组或更低组的文件。** 组内不限（组内的环先不管）。

| # | 组 | 文件 | 放什么 | 怎么判断一个新文件归这里 |
|---|---|---|---|---|
| 0 | 局面 | `state` `query` `pace` `ledger`（资源账本，#275；将来加 `report` `intent` `wiring`） | 存档里的全部类型、读写入口、这一局的节奏、登记用的类型 | 只是类型和读写，不做任何规则 |
| 1 | 规则件 | `attrs` `battle` `effects` `operative` `unit` `armory` `cost` `pressure` `score` `world` `specialty` `mapgen` `timed` | 属性管线、战斗、队员、价格、难度、领地查询、计分、地图生成、定时句式 | 不认识任何“系统”：换掉任何一个系统它都照样成立 |
| 2 | 城市 | `economy` `layout` `zoning` | 经营：居民、岗位、产出、建筑摆放和升级、街区 | |
| 3 | 战斗支撑 | `medic` `doctrine` `routine` | 系统交给战斗的东西：血量和医疗、条令；按这些推导的本局套路（只读，`routine`） | 战场要从它这里拿东西 |
| 4 | 战场 | `field` `defense` | 一场战斗的输入怎么拼、守城和敌袭 | |
| 5 | 出征 | `routes` `advance` `skirmish` | 路线、推进、小地图战斗（#288） | |
| 6 | 进度 | `unlocks` `tasks` `script` | 解锁、新手任务、固定地图的编排 | |
| 7 | 操作 | `actions`（第 8 步拆开） | 跨系统的玩家操作 | |
| 8 | 预测 | （第 4 步新建 `preview`；后来加了 `impact`） | 在局面副本上试一遍：试走路线、整圈连算、占格以后守不守得住、守军候选；研究三选一每张牌对现在各小队的影响（`impact`，学了和没学各打一场比） | 复制局面、跑别的系统的规则 |
| 9 | 编排 | `sim` `commands`（将来加 `registry` `outlook`） | 时钟、命令分发、登记表、试运行 | 只把各系统按顺序串起来，自己不写规则 |

几点说明：

- **为什么军械在“规则件”**：属性管线的第 7 段（军械加成）要它的数；它的“升级”命令只是花钱加一级，不需要认识别的系统。条令不一样：研究要读组织等级和研究池，所以在“战斗支撑”。
- **“战斗支撑”在“城市”之上**：现在医疗和条令都不用城市，城市也不用它们，放上面放下面都行；放上面是给“医疗以后要读诊所”留位置。
- **“预测”在“操作”和“编排”之间**：预测要在副本上执行操作（试走路线要先设路线，占格预判要先占格），所以在操作之上；自动化（编排）里的“自动反击”要先预测，所以在编排之下。
- **敌袭预报（`sim::forecast`）和试运行留在编排**：它们要跑时钟。
- 组只管方向，不管组内。组内现在的环（`attrs ↔ battle ↔ operative ↔ armory`、`field ↔ defense`、`routes ↔ advance`）这次不拆。

按这个分组，现在往上引用的有 **21 处**（文件 → 被引用的文件），全部能归到四类原因，每类一步消掉：

| 原因 | 几处 | 例子 | 哪一步消掉 |
|---|---|---|---|
| 存档里的类型长在系统文件里 | 8 | `state → battle`（战报）、`state → commands`（命令记录）、`unlocks → commands`、`query → battle` | 第 1 步 |
| 编排里放着各系统共用的小工具 | 6 | `routes → sim`（经历计数）、`doctrine → sim`（组织等级）、`query → operative` | 第 2 步 |
| 操作里放着各系统共用的小工具 | 5 | `medic → actions`（`ActResult`）、`routes → actions`（得到装备） | 第 3 步 |
| 预测放在战场里 | 2 | `field → actions`、`field → routes` | 第 4 步 |

## 系统怎么登记自己

目标：加一个系统 = 新开一个文件 + 在登记表（`mech/registry.rs`）里按位置加一行。不再改 `sim.rs` 的时钟和自动化、`actions.rs`、`commands.rs` 的大 `match`。

### 不许用的写法

“登记”在别的项目里常见的做法会改行为或顺序，这里都不用：

- **不用 trait 对象**（`Box<dyn System>`、`Vec<Box<dyn …>>`）。不是它本身有问题，而是一旦有“系统对象”，就会有人往里放状态、按注册先后排顺序。登记只登记**函数**。
- **不用链接期自动收集**（`inventory`、`linkme`、`ctor` 这类 crate）：收集到的先后由链接器决定，不保证、wasm 上也不一定能用。
- **不用 `HashMap`** 存登记表：遍历顺序不定。
- 登记表是 `const` 数组，顺序就是写出来的顺序；同一瞬间的先后顺序就写在这张表上，一眼能看到、改了能在 diff 里看到。

### 登记用的类型（`mech/wiring.rs`，局面组）

```rust
// mech/wiring.rs —— 只有类型，没有规则
use crate::data::maps::Pace;
use crate::mech::intent::Command;
use crate::mech::state::GameState;

pub type ActResult = Result<(), String>;

/// 这一刻固定不变的东西（现在 `Timeline::Frame` 的那两样）。
pub struct Frame {
    pub border: Vec<Cell>,
    pub pace: Pace,
}

/// 一个定时步骤。`next` / `due` / `step` 三个函数的内容从 `sim.rs` 原样搬过来。
pub struct Beat {
    pub name: &'static str,
    /// 严格晚于 `t` 的下一次；没有就 None（“每一刻都做一下”的步骤也是 None）。
    pub next: fn(&GameState, &Frame, i64) -> Option<i64>,
    /// 这一刻 `t` 有没有它的事（和现在 `due` 里它那一项一模一样，不从 `next` 推）。
    pub due: fn(&GameState, &Frame, i64) -> bool,
    /// 这一刻要做的事；“是不是我的时间”在函数里自己判断，和现在一样。
    pub step: fn(&mut GameState, &Frame, i64),
}

/// 一条命令的处理：不是它的命令就返回 None，并且返回 None 之前不许碰局面。
pub type CommandFn = fn(&mut GameState, &Command) -> Option<ActResult>;

/// 一条自动化：开着时每一刻跑一次。`id` 是 `data::hooks` 里的那个名字。
pub struct Rule {
    pub id: &'static str,
    pub run: fn(&mut GameState),
}
```

函数指针放在 `const` 数组里是确定的：没有分配，没有虚表，调用顺序就是数组顺序。wasm 上一样。

### 命令

`Command` 枚举**保持一个扁平的枚举**，JSON 的样子（`{"cmd": "set_route", …}`）一点不变。它从 `commands.rs` 挪到局面组的 `mech/intent.rs`（连同 `system()`、`changes_shape()`），`commands.rs` 留一行 `pub use` 让外面的路径不变。

每个系统文件写自己的处理函数，`match` 只认自己的命令，其余返回 `None`：

```rust
// mech/advance.rs
pub fn command(state: &mut GameState, cmd: &Command) -> Option<ActResult> {
    Some(match cmd {
        Command::Advance { squad, tile } => advance(state, *squad, *tile),
        Command::StopAdvance { squad } => stop_advance(state, *squad),
        _ => return None,
    })
}
```

登记表和分发：

```rust
// mech/registry.rs（编排组）
pub const COMMANDS: &[CommandFn] = &[
    sim::command,        // ChooseMap、Collapse、LeaveMap
    territory::command,  // Claim、Abandon、Counter
    // ……每个系统一行
    advance::command,
];

/// 命令执行完以后，按这个顺序（和现在 commands::apply 末尾一样）。
pub const AFTER_COMMAND: &[fn(&mut GameState, &Command)] = &[
    unlocks::after_command,
    script::refresh_after,   // 现在的 script::refresh，套一层接上签名
];

// mech/commands.rs
pub fn apply(state: &mut GameState, cmd: &Command) -> ActResult {
    // 阶段检查、解锁检查：原样
    let r = COMMANDS.iter().find_map(|h| h(state, cmd)).expect("每条命令都有人处理");
    if r.is_ok() {
        state.revision += 1;
        for f in AFTER_COMMAND { f(state, cmd) }
    }
    r
}
```

- 每条命令恰好一个系统处理，所以 `COMMANDS` 的顺序不影响结果。测试：`textui::samples()` 里的每条命令（它已经被测试要求覆盖全部命令），在局面副本上逐个问 `COMMANDS` 里的函数，**恰好一个**返回 `Some`。
- 加一条命令仍然要改 `Command` 枚举（这是对外协议，必须集中）、`system()` 和文字版的 `reach` / `samples`（不改编译不过，这是好事）。不用再改的是 `commands::apply` 和 `actions.rs`。

### 定时步骤（时钟）

`sim.rs` 的 `Timeline` 实现变成对登记表的折叠，`process_instant` 变成按表顺序调 `step`：

```rust
// mech/registry.rs
/// 同一瞬间的先后就是这张表的顺序（和 2026-11-30 的 process_instant 一样）。
pub const BEATS: &[Beat] = &[
    medic::STAND_UP,      // 0. 倒下的人到点起身
    routes::RETURN,       // 1. 出征回城（按小队顺序）
    defense::SURGE,       // 2. 敌袭（按格子顺序，边境在这一刻固定）
    economy::SETTLE,      // 3. 结算
    sim::SELF_SUFFICIENT, //    整点：防线自给计时
    medic::REST,          //    整点：休养
    registry::RULES_BEAT, // 4. 自动化
    specials::ARRIVE,     //    特别队员
    routes::DEPART,       //    空闲的小队出发（按小队顺序）
    timed::EVERY,         // 5. 每隔多久的句式
    unlocks::REFRESH,     //    解锁
    script::REFRESH,      //    编排
];

// mech/sim.rs
impl Timeline for GameState {
    type Frame = Frame;
    fn next_event(&self, f: &Frame) -> i64 {
        BEATS.iter().filter_map(|b| (b.next)(self, f, self.time)).min().unwrap()
    }
    fn due(&self, f: &Frame, t: i64) -> bool {
        BEATS.iter().any(|b| (b.due)(self, f, t))
    }
    fn instant(&mut self, f: &Frame, t: i64) {
        for b in BEATS { (b.step)(self, f, t) }
    }
    // now、set_now、running、begin、frame：原样
}
```

要逐条核对、写进那一步的测试的地方：

- **`next` 和 `due` 各自照搬，不互相推。** 现在的 `next_event` 和 `due` 并不总是对称（比如出征是 `trip.end.max(t + 1)` 和 `x.end == t`），推出来就可能差一拍。
- **结算的时间格永远有下一次**，所以 `min()` 不会落空；写成 `unwrap()` 并在测试里断言。
- **敌袭用的经济数**现在是在回城之后、敌袭之前算一次（`economy::calc`）。搬进 `defense::SURGE` 的 `step` 开头，位置不变；它不改局面，没有敌袭的那一刻不算也一样。
- **“出发”用的小队名单**现在是这一刻开始时取的（`ids`），搬过去以后在 `DEPART` 里重取。一瞬之内小队不会增减（只在开局时建），测试里断言这一点。
- 原来的整点结算是一支 `if` 里连着做三件事（结算、防线自给、休养），拆成三个步骤，各自带同样的条件，先后不变。
- 自动化、特别队员、出发三件事每一刻都做（不管有没有到点），它们的 `next` 是 None、`due` 是 false，和现在一样不会让时钟停下来。
- 加一条测试，把 `BEATS` 的名字按顺序列出来和一份写死的单子比：改顺序必须同时改这份单子，在 diff 里看得见。

开局（`begin`）、敌袭预报、离线跳过（`skip`）不在这次登记的范围里，原样留在 `sim.rs`。

### 自动化

`sim::run_rules` 里五段规则代码搬回各自的系统，`sim` 只留一张表：

```rust
// mech/registry.rs
pub const RULES: &[Rule] = &[
    Rule { id: hooks::RULE_AUTO_MEDICATE, run: medic::auto_medicate },
    Rule { id: hooks::RULE_AUTO_RESEARCH, run: doctrine::auto_research },
    Rule { id: hooks::RULE_AUTO_CLAIM,    run: territory::auto_claim },
    Rule { id: hooks::RULE_AUTO_RECRUIT,  run: roster::auto_recruit },
    Rule { id: hooks::RULE_AUTO_COUNTER,  run: defense::auto_counter },
];

pub fn run_rules(state: &mut GameState) {
    let on = state.org.rules.clone();   // 现在就是先复制一份再逐条看，照搬
    for r in RULES {
        if on.get(r.id).copied().unwrap_or(false) { (r.run)(state) }
    }
}
```

“自动研究”还要看自动化是否解锁（`unlocks::rule_open`），这个判断留在 `doctrine::auto_research` 里面，不提到表上。“自动反击”要先预测一场敌袭：这一种预测（只在当前局面上打一场，不先执行别的操作）留在战场组的 `field`，所以守城组能直接用，不需要往上引用预测组。

### 不做成登记的

- **战后记账**（条令记下反应、医疗写回血量、队员的经历计数）：三处调用（出征、守城、反击）的先后不一样，中间还夹着别的逻辑。只把这几个函数挪到够低的组（第 2 步），调用处不动。
- **开局和换轮**：随机地图和固定地图两条开局路的先后不一样（固定地图先装解锁和编排再铺格子，随机地图在最后才装部门）。做成钩子表要么两张表、要么改顺序。先不做，列在“要设计者定的”里。
- **局面结构**（`Cycle`、`Org`）：各系统的字段仍然长在这两个结构上。拆成“每个系统一块”会改存档的样子，收益是少改一个文件，不值得在这一轮做。

## 客户端里的规则搬到哪

原则：机制层给**数和判断**，客户端给**文字和排版**。搬的时候类型和 JSON 的样子不变：类型挪进机制层，客户端用 `pub use` 留原来的路径，网页、评估工具一行不改。

| 现在 | 搬到 | 客户端剩下 |
|---|---|---|
| `api::verdict`、`laps_ahead`、`med_short`，以及 `Lap`、`LapsPreview`、`Verdict` 类型 | `mech/preview.rs`：`preview::laps(state, squad, route) -> Option<LapsPreview>`、`preview::verdict(&Trip)` | `Engine::preview_laps` 和 `squad_laps` 的缓存 |
| `field::preview` 的“试走路线”“占格以后” | `preview::route(state, squad, route) -> Result<Trip, String>`、`preview::claim(state, tile) -> ClaimForecast` | `preview_route` 把 `Trip` 整理成每格一行 |
| `field::preview` 的“守一次敌袭” | 留在 `field`：`field::surge(state, tile, op, record)`（自动化要用） | `preview_surge` 一行转调 |
| `Engine::garrison_options` 的预测和排序 | `preview::garrison(state, tile) -> Vec<GarrisonForecast>`（谁、守不守得住、第几波失守、回合、剩血、控制度，已排好序） | 名字、图标、“在忙”的文字 |
| `Engine::trip_battle` | `routes::replay(state, squad, tile) -> Option<BattleReport>` | 一行转调 |
| `Engine::preview_advance` 的组合 | `preview::advance(state, squad, tile) -> AdvanceForecast`（路、第一趟路线、下一战、停下的原因） | 停下原因翻成视图、调 `preview_route` |
| `Engine::metrics`、`deltas` 里的判断、`dry_run` | `mech/outlook.rs`（编排组）：`outlook::dry_run(state, cmd) -> Outlook`，里面是前后两份读数和每一项的 `(种类, 前, 后, 变好)` | 每一项的名字和数的格式（`t!`、`fmt_rate`） |
| `view::health_view` 的治疗档位和二分 | `medic::heal_plan(state, &Health) -> HealPlan` | 拼视图 |
| `view::building_level` 的加成百分比 | `layout::level_bp(level)`（`grade_bp` 也改用它） | 换算成百分数 |
| `view::customize_view` 的条件 | `economy::customize_blockers(...)`，第 8 步 `roster` 的定制命令也改用它，两份条件合成一份 | 原因的文字 |
| `research_view` 的 `reroll_ok` | `doctrine::can_reroll(state)`，`reroll` 也用它 | |
| `op_view` 的 `growing` | `operative::growth(op) -> Vec<(特质, 有, 要)>` | |
| `build` 里的人才进度、预计小时、政策可选 | `economy` 里各加一个小函数 | |
| `textui::dispatch_options` 的三条条件 | `routes::dispatch_ready(state, squad, tile) -> Result<(), String>`，`actions::dispatch` 也改用它 | 挑哪几个、怎么排 |
| `textui::goal_tiles` | `script::goal_tiles(state)` | |
| `textui::menu` 里复制 `Engine` 试反击 | 改用 `Engine::dry_run` 或 `defense` 的判断 | |

## 步骤

每步写：动哪些文件、怎么验、大约多少行（搬动的行，不是新增）。所有步骤存档版本都不动：挪类型不改 JSON 的样子，存档要是变了说明搬错了。

| 步 | 做什么 | 动哪些文件 | 约多少行 | 能否并行 |
|---|---|---|---|---|
| 0 | 开工前在当时的主干上重记一次对照物（只重记，不改玩法）；之后到第 13 步都不许动 | `engine/eval/golden/`、`tests/golden/` | 0 | 先做 |
| 1 | **存档里的类型下沉**：战斗的输入输出类型（`UnitSpec` 到 `BattleReport`，约 330 行）挪到 `battle/report.rs`；`armory::Track`、`script::Script`、`unlocks::Unlocks` 的结构体、`economy::RES_N`/`RES_KEYS` 挪进 `state.rs`；`Command` 连同 `system()` 挪到 `mech/intent.rs`。原文件留 `pub use`，外面的路径都不变 | `state` `battle` `report`(新) `armory` `script` `unlocks` `economy` `commands` `intent`(新) `query` `mod` | 约 600 | 串行 |
| 2 | **编排里的小工具下沉**：`org_level` 变成 `Org::level()`；`bump_counter`、`apply_battle_counters` 挪到 `operative`；`Cycle::fielded` 挪到 `operative::fielded`。`sim` 留 `pub use` | `sim` `operative` `query` `actions` `defense` `doctrine` `economy` `routes` | 约 90 | 串行（和 1 同碰 `query`、`economy`） |
| 3 | **操作里的小工具下沉**：`ActResult` 挪到 `mech/wiring.rs`（新，局面组）；`spend` 挪到 `cost`；`receive_item` 挪到 `mech/stash.rs`（新，规则件组） | `actions` `cost` `wiring`(新) `stash`(新) `armory` `doctrine` `medic` `tasks` `routes` `advance` `layout` `zoning` `mod` | 约 60 | 串行（和 2 同碰 `actions`、`doctrine`、`routes`） |
| 4 | **预测并成一处**：新建 `mech/preview.rs`；`field::preview` 的路线和占格两种搬过去，守城那种改名 `field::surge` 留下；`api.rs` 的 `verdict`、`laps_ahead`、`med_short` 和三个类型搬过去；守军候选、推进预测、重放一场搬进机制层 | `field` `preview`(新) `routes` `sim`(自动化里一处调用) `defense`(测试) `mod`、`client/api.rs` `client/view.rs` | 约 400 | 串行（碰 `sim`、`routes`） |
| 5 | **试运行下沉**：新建 `mech/outlook.rs`，读数、对比的判断、`dry_run` 搬过去；客户端只拼每一项的文字 | `outlook`(新) `mod`、`client/api.rs` | 约 250 | 和 6、7 并行 |
| 6 | **视图里的规则算式下沉**：治疗档位、建筑升级加成、定制条件、换一批的条件、经历进度、人才进度、政策可选 | `client/view.rs`、`medic` `layout` `economy` `doctrine` `operative` | 约 150 | 和 5、7 并行 |
| 7 | **文字版里的规则下沉**：派遣条件、目标格、反击试跑 | `client/textui.rs`、`routes` `script` `actions`(派遣改用新函数) | 约 80 | 和 5、6 并行 |
| 8 | **拆 `actions.rs`**：领地（`territory`）、人员（`roster`）、小队（`squads`）、装备并进 `stash`、政策和建造并进 `economy`/`layout`；查询类（能占的格、告急的格、占后边境）挪到 `world`。`actions.rs` 先留 `pub use` 转发，第 13 步删。新文件在 `tests/decouple.rs` 里归组 | `actions` 和新文件、`world` `sim` `commands` `mod`、`tests/decouple.rs` | 约 900 | 串行 |
| 9 | **命令登记**：`mech/registry.rs`（新）的 `COMMANDS`、`AFTER_COMMAND`；每个系统加 `command()`；`commands::apply` 改成查表 | `commands` `registry`(新) `wiring` 和每个有命令的系统文件 | 约 250 | 串行 |
| 10 | **时钟登记**：`Beat` 和 `BEATS`；`sim.rs` 的时钟三处和 `process_instant` 改成查表；特别队员从 `sim` 挪到 `mech/specials.rs` | `sim` `registry` `wiring` `routes` `defense` `economy` `medic` `timed` `unlocks` `script` `specials`(新) | 约 250 | 串行 |
| 11 | **自动化登记**：五段规则代码搬回各系统，`sim` 只留 `RULES` 表 | `sim` `registry` `medic` `doctrine` `territory` `roster` `defense` | 约 150 | 串行 |
| 12 | （可选，等设计者定）开局和换轮的钩子表 | `sim` `registry` 等 | 约 150 | 串行 |
| 13 | **收尾**：删掉第 1、2、3、8 步留下的 `pub use` 转发，调用处改成新路径（含评估工具）；`docs/architecture.md` 加“机制层内部的分组”一节，“加一个新机制”的清单改成“在哪组开文件、在登记表哪个位置加一行”；`CLAUDE.md` 对应改；`tests/decouple.rs` 的两张清单应该已经是空的 | 全部调用处、`evalkit/`、文档 | 约 200 | 最后 |

并行的说明：5、6、7 三步动的文件互不相同（只有第 5 步加一行 `mod.rs`），可以同时交给三个代理（CLAUDE.md 的上限正好是 3）。其余步骤都动到上一步碰过的文件，串行。第 1 到 3 步每步都小，合起来也可以作为一个代理连着做的三次提交。

## 每一步怎么验

沿用上一轮的检查单（命令都在 `engine/` 里跑）：

```
cargo fmt && cargo test                       （战斗对照 109 场、短轨迹、分层、这两条棘轮、文字棘轮）
cargo run --release --example eval -- golden  （七条局面轨迹，含教学关）
文字快照比对                                    （engine/eval/golden/README.md“文字快照”）
```

动了客户端的步（4 到 7）再加：

```
npm run wasm、npx tsc --noEmit -p .（在 web/）
cargo run --release --example agent_cli -- new /tmp/t.json 0
cargo run --release --example agent_cli -- do /tmp/t.json 1 --wait 4
```

动了时钟、命令、自动化顺序的步（9 到 11）再加：

```
六个参考玩家各 3 个种子 72 小时 eval run，eval compare --exact 对基线
贪心 3×72 小时的用时，和上一步比不超过一成
```

- 每一步提交前，`tests/decouple.rs` 里对应的清单行要删掉（不删测试会失败，提示删哪几行）；新开的文件要在 `GROUPS` 里归组。
- 有的 shell 会拦带 `eval` 字样的命令：把命令写进暂存目录里的脚本再执行。
- 对照物不相等时：先用战斗对照和轨迹找到第一处不同；查不出就回退这一步、拆小再来。**不改对照物。**

## 护栏

`engine/tests/decouple.rs`，`cargo test` 里每次都跑：

| 测试 | 查什么 | 清单 | 现在几条 |
|---|---|---|---|
| `every_mech_file_is_in_a_group` | 机制层每个文件都在 `GROUPS` 里归了组，`GROUPS` 里没有不存在的文件 | — | — |
| `mech_groups_only_reach_down` | 只许引用同组或更低组的文件（`crate::mech::x`、分组的 `use`、`crate::{mech::…}` 都算；测试模块、注释、字符串不算） | `UPWARD`（文件 → 被引用的文件） | 21 |
| `client_runs_no_rules` | 客户端里不直接跑规则：不调会改局面的机制层函数（参数里有 `&mut GameState` 或 `&mut Cycle`，自动从源码认出来，现在 79 个）、不调战斗模拟和预测内核（`battle::simulate`、`field::preview`、`field::stage`、`sim::forecast`）、不复制整份局面（`state.clone()`）。`Engine` 的三个入口（执行命令、推进时钟、取敌袭预报）不算 | `CLIENT_RUNS`（文件、所在函数、调了什么） | 15 |
| `census`（`#[ignore]`） | 打印上面“现状”里的数 | — | — |

两张清单的规矩一样：**多一条就失败**（提示把计算放到更低的组或机制层，不要加清单）；**少一条也失败**（提示把那一行删掉）。所以清单只会越来越短，每一步的提交里都能看到它缩了几行。

顺手修了 `tests/layers.rs` 的一处：它判断“测试代码从哪开始”用的是文件里第一个 `#[cfg(test)]`，而 `mech/cost.rs` 第 12 行有一个只挂在一条 `use` 上的 `#[cfg(test)]`，结果这个文件从第 12 行往下（约 100 行规则代码）都没被“没有特例”那几条检查扫到。改成“`#[cfg(test)]` 后面紧跟 `mod` 才算测试模块”，修完以后那几条检查照样全过。

这两条棘轮管不到的：`view.rs` 里不调机制层、只拿 `balance()` 的数自己算的那些（治疗档位、人才进度、定制条件），扫源码认不准，靠上面“客户端里的规则搬到哪”那张表逐条做。

## 这次不做的

| 不做 | 为什么 |
|---|---|
| 改任何玩法、数值、存档结构 | 这是搬家，对照物逐字节不变 |
| 把 `Command` 拆成按系统的几个枚举 | 要么改 JSON 的样子，要么用 `untagged` 让坏命令的报错文字变掉；评估工具、网页、文字版里构造命令的地方几百处 |
| `Cycle`、`Org` 按系统拆块 | 改存档的样子，收益小 |
| 组内的环（`attrs ↔ battle ↔ operative ↔ armory`、`field ↔ defense`、`routes ↔ advance`） | 组内不限方向；以后真要拆再细分组 |
| 战后记账做成钩子 | 三处调用的先后不一样 |
| 开局和换轮的钩子 | 两条开局路的先后不一样，见第 12 步 |
| 动 `kernel`、`data` | 层与层之间已经解耦 |
| 评估工具（`evalkit/`）里的规则计算 | 它在引擎外面；这一轮靠 `pub use` 让它一行不改，第 13 步只改路径 |
| 网页 | 拿到的 JSON 不变，网页不用改；只在第 4 到 7 步之后重编 wasm |

## 加一个新系统，做完以后是什么样

1. 在合适的组里新开 `mech/<系统>.rs`，在 `tests/decouple.rs` 的 `GROUPS` 里归组。它只能用更低组的东西；要用更高组的，说明东西放错了组或该登记。
2. 存的东西：实体和容器优先；否则在 `state.rs` 的 `Cycle` 或 `Org` 上加字段（这一处仍然要改）。
3. 玩家操作：`Command` 加一项、`system()` 归组、文字版的 `reach` / `samples` 归类（编译器会逼你）；规则写在自己文件的 `command()` 里；在 `registry::COMMANDS` 加一行。
4. 定时的事：能写成“每隔多久”的句式就写句式；否则在自己文件里写一个 `Beat`，在 `registry::BEATS` 里按“同一瞬间它该排在谁后面”插一行，同时改顺序测试里的那份单子。
5. 自动化：写一个 `fn(&mut GameState)` 和它的 `wake`（订阅，#275 第 3 步），在 `registry::RULES` 加一行。
6. 要预测的：预测写在 `mech/preview.rs`（或自己文件里一个纯函数），客户端只调它、翻成文字。

不用再改：`sim.rs`、`actions.rs`、`commands::apply`。

## 要设计者定的

1. **分组和顺序**：表里的 10 组，特别是“军械在规则件、条令在战斗支撑”“战斗支撑在城市之上”这两处，是按现在的引用关系定的，也可以反过来。定了以后护栏照着查。
2. **命令仍然是一个扁平的大枚举**：加命令仍然要改 `Command`（对外协议），只是不用再改 `apply` 和 `actions.rs`。可以接受吗？
3. **开局和换轮要不要做成钩子表**（第 12 步）：要做就得决定随机地图和固定地图开局时各系统的先后是否统一成一种（统一就是玩法改动，要重记对照物）。
4. **试运行里“变好还是变坏”的判断**（比如“边境变少算变好”）算规则还是算展示？方案里算规则，搬进机制层，网页和文字版共用。
5. **文字版挑菜单目标的策略**（`route_options`、`advance_options` 挑哪几格、怎么排）算客户端的事还是机制层的“建议目标”？方案里留在客户端；如果网页以后也要给建议，再挪进 `mech/preview.rs`。
6. **棘轮清单“少了一条也失败”**：好处是清单永远准确，坏处是别人顺手消掉一处违规时会被测试拦一下（提示很明确：删掉那一行）。也可以改成只提示不失败。
7. **第 0 步重记对照物**：上一轮的对照物在 2026-11-29 重记过，之后加过旧人重逢、带走一人等玩法（`SAVE_VERSION` 已到 25），开工前需要按当时的主干再重记一次。

## 进度

| 步 | 状态 |
|---|---|
| 量现状、方案、护栏 | 完成（本文、`engine/tests/decouple.rs`；顺手修了 `tests/layers.rs` 认测试模块的写法） |
| 0 | 不用做（对照物在开工时的主干上已经是最新的） |
| 1 | 完成：新文件 `report.rs`、`intent.rs`；`Track`、`Script`、`Unlocks`、`RES_N`/`RES_KEYS` 挪进 `state.rs`。`UPWARD` 少 8 行 |
| 2 | 完成：`Org::level()`；`bump_counter`、`apply_battle_counters`、`fielded` 挪到 `operative`。`UPWARD` 少 6 行 |
| 3 | 完成：新文件 `wiring.rs`（`ActResult`）、`stash.rs`（`receive_item`）；`spend` 挪到 `cost`。`UPWARD` 少 5 行，剩第 4 步的 2 行 |
| 4 | 完成：新文件 `preview.rs`（预测组）：`route`（试走路线）、`claim`（占格以后）、`garrison`（守军候选，排好序）、`advance`（推进令）、`laps`（整圈连算）、`verdict` 和 `Verdict`/`Lap`/`LapsPreview`；守一次敌袭改名 `field::surge` 留在战场组（自动化和 `preview_surge` 用）；重放一场是 `routes::replay`。`field::preview`、`Ask`、`Forecast` 删掉；`claim` 的测试从 `defense` 挪到 `preview`。`view.rs` 只改了待办里的一处调用（`preview::claim`）。`UPWARD` 清零，`CLIENT_RUNS` 少 11 行，`RUNS` 去掉已经不存在的 `field::preview` |
| 5 | 完成：新文件 `outlook.rs`（编排组）：读数 `Metrics`/`metrics`、逐项判断 `changes`（每项是 `Change { kind, before, after, better }`）、`dry_run`（复制局面、执行命令、往后推敌袭预报）。`api.rs` 留 `pub use outlook::Metrics`，`Engine::dry_run` 只给每一项起名字、排数的格式（`t!`、`fmt_rate`）；现在往后的敌袭预报仍由客户端的缓存传进去。`CLIENT_RUNS` 少 3 行，剩第 7 步的 1 行 |
| 6 | 完成：治疗档位 `medic::heal_plan`（`HealView`/`HealStep` 挪进 `medic`，`view` 留 `pub use`）；建筑升级加成 `layout::level_bp(cy, level)`（`grade_bp` 改用它）；定制条件 `economy::customize_enough(dc, 职业)`（`actions::customize` 的两处判断也改用它；按表本该叫 `customize_blockers`，但视图和命令要的都只是“这个职业人手够不够”，一个布尔够用）；换一批 `doctrine::can_reroll`（`reroll` 改用它，视图只多一个“局在进行”）；经历进度 `operative::growth`；人才进度 `economy::talent_progress`（连同 `talent_threshold`、`rift_talent_threshold`、`rift_talent_pct`，`hour_step` 也改用前两个）；政策可选 `economy::policy_open`（视图里两处共用；`trust_policy`、`policy_offered` 从 `actions` 挪进 `economy`，`actions` 留 `pub use`）。没搬：总部状态里的 `sealed_slots`（和 `actions` 里封存的判断是同一条算式，不在表里，留给第 8 步拆 `actions` 时一起放）。文字快照、文字版输出、`eval golden` 前后一致，清单不变 |
| 7 | 完成：派遣的三条条件（挨着没告急的己方格、不是该占的格、有人站着）合成 `routes::dispatch_ready`，`actions::dispatch` 在路线检查之后调它，文字版 `dispatch_options` 用它筛候选（挑哪几个、怎么排留在客户端）；目标格是 `script::goal_tiles`；菜单里的反击试跑改成 `outlook::counter_lifts`（编排组：副本上执行反击命令，看这一格还告不告急），客户端不再复制局面。`CLIENT_RUNS` 清空 |
| 8 | 完成：`actions.rs` 按系统拆开，只剩 `pub use` 转发（第 13 步删）。新文件 `territory.rs`（占格、弃格、反击、裂隙档位，连同连片检查）、`roster.rs`（招募、定制、辞退候选、退役、驻守、带走一人、锁定、战术、候选池上限）、`squads.rs`（编队、设路线、派遣、强攻），三个都归“操作”组（它们要用出征组的 `routes`、战场组的 `defense`）；穿戴、封存并进 `stash`，封存格数是新函数 `stash::sealed_slots`，总部视图的 `sealed_slots` 改用它（两处算式合成一处）；政策（`policy_check`、`set_policy`）和岗位优先（`set_priority`）并进 `economy`；建造 `build` 并进 `layout`；能占的格、告急的格、占后边境、地标判断挪到 `world`。`commands.rs` 和 `sim.rs`（自动化）改用新路径，其余调用处（评估工具、客户端、测试、`preview`/`outlook`/`scene`）仍走 `actions` 的转发。函数体逐字搬，没改先后。`UPWARD` 仍是空的，`GROUPS` 的“操作”组多了三个文件。文字快照、文字版输出、`eval golden` 前后一致 |
| 9 | 完成：新文件 `registry.rs`（编排组）：`COMMANDS`（每个有命令的系统一行，15 行）、`AFTER_COMMAND`（`unlocks::after_command`、`script::refresh_after`）；`wiring.rs` 加 `CommandFn`。`sim`、`territory`、`roster`、`squads`、`layout`、`economy`、`stash`、`doctrine`、`tasks`、`armory`、`medic`、`advance`、`zoning`、`unlocks` 各加一个 `command()`（放在 `use` 后面，只 `match` 自己的命令）；自动化开关 `SetRule` 归 `registry::command`（自动化表也在这里）。`commands::apply` 只剩阶段检查、解锁检查、查表、收尾（108 → 35 行）。新测试 `tests/registry.rs`：`textui::samples()` 的每条命令在局面副本上恰好一个系统接，不接的不碰局面。文字快照、文字版输出、`eval golden` 前后一致，六个参考玩家 3 种子 72 小时 `eval compare --exact` 一致 |
| 10 | 完成：`wiring.rs` 加 `Frame`（边境、节奏，原来的二元组）和 `Beat`（`next`/`due`/`step` 三个函数指针，`Beat::each_instant` 给“每一刻都做、不定时刻”的步骤）；`registry::BEATS` 十二行，`sim` 的 `Timeline` 实现变成对表的折叠（`next_event` 取各步 `next` 的最小值，结算总有下一次，`expect`；`due` 任一；`instant` 按表顺序调 `step`），`process_instant` 删掉。各步的 `next`/`due` 从原来的 `next_event`/`due` 逐项照搬，不互相推。步骤放在各自的系统：`medic::STAND_UP`、`REST`，`routes::RETURN`、`DEPART`（小队名单各取一次），`economy::SETTLE`，`timed::EVERY`（发时钟事件的地方改名 `timed::clock`，`tests/events.rs` 跟着改），`unlocks::REFRESH`，`script::REFRESH`，`specials::ARRIVE`；`sim` 留 `SURGE`、`SELF_SUFFICIENT`、`RULES`（第 11 步挪走）。和设计不一样：敌袭那一步放在 `sim::SURGE`，没有放进 `defense`——地图自己的敌袭和固定地图编排的敌袭（`script::tides`）共用回城之后算一次的经济数，编排在“进度”组、比战场高，`defense` 够不着它；`defense` 只出三个小函数（`surge_next`、`surge_due`、`surges`）。自动化那一步的名字是 `standing_rules`（`rules` 撞了内容 id，`tests/layers.rs` 拦）。特别队员从 `sim` 挪到新文件 `specials.rs`（“进度”组），`special_progress` 改名 `specials::progress`，视图里一处调用跟着改。新测试（`tests/registry.rs`）：`BEATS` 的名字按顺序和写死的单子比；随机地图 24 小时、教学关 2 小时一刻一刻地走时钟，断言一瞬之内小队名单不变、下一刻总能找到。文字快照、文字版输出、`eval golden` 前后一致，六个参考玩家 `eval compare --exact` 一致 |
| 11 | 完成：`wiring.rs` 加 `Rule`；`registry::RULES` 五行（用药、研究、占格、招人、反击，顺序不变），`registry::run_rules`（开关先复制一份再逐条看，照搬）和时钟那一步 `registry::RULES_BEAT`；`sim::run_rules` 和 `sim::RULES` 删掉。规则代码逐字搬回系统：自动治疗就是原来的 `medic::med_line`，直接登记；`doctrine::auto_research`、`territory::auto_claim`、`roster::auto_recruit`、`territory::auto_counter`。和设计不一样两处：自动反击放在 `territory`，没放 `defense`——第 8 步以后反击命令在“操作”组的 `territory`，`defense`（战场组）够不着；研究队列要先看自动化解锁没有（`unlocks::rule_open`，“进度”组），条令（战斗支撑组）够不着，所以这一查放在 `registry` 里一个小包装函数里（先查解锁再查有没有待挑的三张，两个都是只读，先后对结果没影响）。`cost` 的测试改调 `registry::run_rules`。新测试：`RULES` 的顺序单子。文字快照、文字版输出、`eval golden` 前后一致，六个参考玩家 `eval compare --exact` 一致 |
| 12 | 不做（设计者定） |
| 13 | 完成：删掉转发——`actions.rs` 整个文件（`GROUPS` 的“操作”组去掉它）、`commands` 的 `pub use Command`、`sim::org_level` 和 `sim` 转发的经历计数、`armory::Track`/`script::Script`/`unlocks::Unlocks`、`battle` 转发的战报类型（`battle.rs` 自己改成私有 `use`）。调用处（机制层、客户端、`preview`/`outlook`/`scene`、测试、示例、`evalkit`）改成新路径：`intent::Command`、`report::…`、`state::Track`、`Org::level()`、`territory`/`roster`/`squads`/`stash`/`economy`/`layout`/`world`/`cost`/`wiring` 里的函数，只改路径。客户端里第 5、6 步留下的 `pub use`（`api::Metrics`、`Lap`、`LapsPreview`、`Verdict`，`view::HealView`、`HealStep`）是给网页和评估工具保持类型名的，不在第 1、2、3、8 步之列，没动。`docs/architecture.md` 加“机制层内部的分组”（组表和登记表），“加一个新机制”改成“在哪组开文件、在哪张登记表加一行”；`CLAUDE.md` 里定时机制那句改成登记 `Beat`。`sim.rs` 1321 → 1016 行（剩开局和换轮、时钟的折叠、离线跳过、防线自给、敌袭那一步、敌袭预报），`commands.rs` 359 → 35 行。`UPWARD`、`CLIENT_RUNS` 都是空的。文字快照、文字版输出、`eval golden` 前后一致 |

## 第二阶段：引擎层、数据层、规则层可以拿去做别的游戏（2026-11-30 定）

### 目标

换一个游戏时，**引擎层、数据层、规则层原样用**，重写的只有内容文件、游戏层和客户端。不追求“整个机制层通用”：路线、敌袭、街区、结束本轮就是这个游戏本身，硬做成通用只会变成一堆开关。也不嵌脚本语言：跨平台逐字节一致难保证，评估工具要读得懂每条效果才能定价。

### 六层

```
本地化 → 引擎层 → 数据层 → 规则层 → 游戏层 → 客户端
          └──────── 可复用 ────────┘    └ 每个游戏重写 ┘
```

| 层 | 放什么 | 认识什么 |
|---|---|---|
| 引擎层 `kernel` | 时钟、存档、随机、实体和容器、网格 | 只认识编号、时间、随机数、位置；不依赖数据层 |
| 数据层 `data` | 定义表、句式的格式、数值表、加载和校验 | 内容长什么样 |
| 规则层（新，`rules`） | 量的登记表、事件总线、句式解释器、属性管线、标签、资源账本、定时 | 定义、量、事件、动词；不认识“血量”“感电”“废材”这些词 |
| 游戏层（现在的 `mech` 剩下的） | 战斗的回合结构、路线、敌袭、街区、结束本轮，以及它们登记的量、事件、动词 | 这个游戏 |

引擎层和规则层不合并：合并后时钟、存档这些最底层的东西会被内容格式牵连。

### 规则层的四样东西

1. **量**：任何能读出一个整数的东西，按名字读写。
   - 数据定义的：资源、属性、标签层数、计数。各是一张数据表，加一种不写代码。
   - 游戏层登记的：当前血量、护盾、场上敌人数、是否在守城……每个是一小段“怎么读”的代码。
2. **事件**：某件事发生了，带着“谁、对谁、和哪个量有关、数值多少”。现有的时机（进场、回合开始、被打、标签落下、标签被消耗、护盾破裂、每隔多久……）全部是事件名。游戏层在该发生的地方发事件，规则层找出在等它的句式，按固定顺序执行。
3. **条件**：一个通用比较式，取代专用条件。`read` 是量的名字，`of` 是对谁读（自己、目标、事件里的单位、我方、敌方）；组合只有全部成立、任一成立、不成立。

   ```json
   { "all": [
       { "read": "stacks", "of": "target", "tag": "mark", "at_least": 1 },
       { "read": "hp_pct", "of": "self", "below": 50 }
   ] }
   ```
4. **动词**：通用的只留五个，其余由游戏层登记。

   | 通用动词 | 取代现在的 |
   |---|---|
   | 改一个量（加、减、设为，可按另一个量的比例） | 治疗、护盾、自伤、回能量、按最大生命的爆发 |
   | 挂标签、消标签、转成另一个标签 | 加标签、扩散、增幅、转化 |
   | 发一个事件 | 连锁、反应触发 |
   | 移动实体到某个容器 | 装备入库、队员入队 |
   | 开关一条规则 | 吸收、接地这类开关 |

   游戏层登记的专用动词：造成伤害（走命中、防御、增伤的管线）、再行动一次、替队友挡刀。

一条句式的样子（“标记碰上震荡：额外伤害并锁定”）：

```json
{
  "when": "tag_landed",
  "if": { "all": [
    { "read": "stacks", "of": "event_unit", "tag": "mark",  "at_least": 1 },
    { "read": "stacks", "of": "event_unit", "tag": "shock", "at_least": 1 }
  ] },
  "do": [
    { "verb": "damage",  "to": "event_unit", "power": 120 },
    { "verb": "add_tag", "to": "event_unit", "tag": "lock", "stacks": 1 }
  ]
}
```

### 硬约束

- **顺序固定**：同一个事件有多条句式在等时，先后按“定义表里的顺序 + 实体编号”排，不用哈希表。
- **读入时翻译一次**：名字在读内容时换成下标，热循环里不做字符串查找；每步量耗时（贪心 3 局 × 72 小时），不许明显变慢。
- **旧写法无损翻译**：现有句式先由翻译器自动转成新写法，对照轨迹原样通过后，再把内容文件改写成新写法。
- **评估工具读得懂**：不引入任意表达式和循环。
- 每一步单独提交，对照轨迹逐字节不变，存档格式变了才加 `SAVE_VERSION`。

### 步骤

| 步 | 做什么 | 备注 |
|---|---|---|
| R1 | 标签上限去掉（`Stacks` 不再是定长 12 格）；`hooks.rs` 里三个点名的标签去掉：接地换哪个标签写在接地句式里，标签定义上写“被施加时记到哪个计数”，文字版示例取标签表第一个 | **完成**：`Stacks` 是按 `tags.json` 种数开的 `Box<[i32]>`（`Tag` 编号改 `u16`；不再是 `Copy`，战斗的 `Ev` 改按引用传），贪心 3×72 小时没变慢，没换内联写法；接地句式写成 `{"grounding": {"tag": "shock", "per_stack": 1}}`；标签定义加 `received_counter`；文字版示例按 id 取 `mark`（没有就取第一个），没改成第一个，免得帮助文字变 |
| R2 | 计数写成数据：经历计数的名字（受过感电、残血活下来、路线胜场、守住敌袭……）不再出现在代码里；队员生成的数字（各稀有度特质格数、属性基础值和上下限、稀有度加成、残血线）进 `balance.json` | **完成**：`content/counters.json`（`data/counters.rs` 的 `Event`：哪种事记到哪个计数），机制层只报事件（`operative::note`、`tally`、`battle_events`）；特别队员的三种条件是现读的量，改成数据层枚举 `SpecialCondition`；`balance.json` 加 `trait_slots`、`recruit_stats`、`special_rarity`、`low_hp_survival_pct` |
| R3 | 资源和属性改成数据表：五种资源、九项属性不再是定长结构，客户端和评估工具按表画 | 可与 R1、R2 并行。**完成**（2026-11-30），见下面“R3 记录” |
| R4 | 事件总线：现有时机改成事件，游戏层发、规则层分发，行为不变 | R1 之后。**完成**（2026-11-30），见下面“R4 记录” |
| R5 | 通用条件式；任务目标和解锁条件改成“等某个事件若干次”或“某个量达到多少” | R4 之后。**完成**（2026-11-30），见下面“R5 记录” |
| R6 | 通用动词和动词登记表；内容文件改写成新写法 | R5 之后。**完成**（2026-11-30），见下面“R6 记录” |
| R7 | 开局配置（开局三人、研究起点、兜底职业、教学地图和解锁档案）和诊所的反击加成改成数据 | 随时。**完成**（2026-11-30），见下面“R7 记录” |
| R8 | 切出 `rules` 目录，`tests/layers.rs` 的层序改成六层；加“小游戏”测试 | 最后。**完成**（2026-11-30），见下面“R8 记录” |

第一阶段剩下的第 4～13 步（预测搬进机制层、拆操作文件、三张登记表）和这里并行做：它们整理的是游戏层和客户端，动的文件大多不同。

### R3 记录（2026-11-30）

纯重构：七条对照轨迹（`eval golden`）、文字快照（`text_snapshot`）、网页文字（`text_dump.mjs`）改前改后逐字节相同，`SAVE_VERSION` 没动，存档和局面数据的形状不变（`Resources` 仍写成按 id 的对象、医疗为 0 时不写；`income`、`carry`、属性仍是同样长的数组）。`eval run greedy --seeds 3 --hours 72` 改前改后结果相同（除了 `build` 指纹），用时按 CPU 时间量（机器上同时有别的任务，墙钟不准）：改前 377.7、374.4 秒，改后 377.1、376.7 秒。

**资源表** `content/resources.json`（`data::res`）：一行一种资源，文件顺序就是所有按资源排的列表（收入、零头、库存行）的顺序。

| 字段 | 意思 |
|---|---|
| `id`、`icon` | 名字是 `delta.res.<id>`（网页 `common.res.<id>`） |
| `roles` | 规则要点名某种资源时问角色：`currency`（招募、换一批花它，库存行总显示它）、`research`（研究花它）、`healing`（治疗、自动治疗、整圈耗药）、`rift`（裂隙每小时的产出）。每个角色恰好一种资源，内容校验查 |
| `aside` | 不进库存行，自己一行，到这个系统开放才显示（医疗） |
| `omit_zero` | 为 0 时存档和局面数据里不写（医疗比别的资源晚加，保持原样） |

`data::Resources` 是按表下标的一串数（`Res` 是表里的下标，和 `Tag` 一样），读写用 `r[Res::with(ResRole::…)]`。固定的进账改成 `balance.json` 里的一组资源，不再在字段名里点名：`patrol_loot`、`loot_city`、`loot_rift`、`cache`、`clue`、`salvage`、`surge_residue`、`rift_residue`、`core_reward`；`hire_cost_scrap` → `hire_cost`（通货），`rift_crystal` → `rift_yield`（裂隙资源）。这些奖励的事件文字的参数按资源 id 命名（`Resources::args`），存档里的事件和以前一样。`score.stock_div` 里没写的资源不算库存分。没有资源登记成钩子。

**属性表** `content/stats.json`（`data::stat`）：`id`，名字是 `stat.<id>.name`；`feeds` 写它进哪条公式：`hp`、`def`、`spd`（`mech::attrs` 第 2 段，各项从 50 起算、加起来再除）、`research`（队员带来的研究格数）。攻击仍看职业的 `atk_stat`。`Stat` 从枚举改成表里的下标，队员的属性是按表排的一串数。

**护栏**：`tests/layers.rs` 的 `mechanics_name_no_resource_or_attribute`：机制层非测试代码里不许有资源 id、属性 id 的字符串、字段名（`.scrap`）、枚举名（`Stat::Con`），也不许有和两张表一样长的数组。原有的“机制层不写死内容 id”也自动把两张表的 id 算进去了。

**还假设了具体资源或数量的地方**（都在机制层外）：

- 公式的形状还在代码里：生命 ÷3、防御 ÷15、速度 ÷8、攻击 ÷6，都从 50 起算；研究格数 2 + (属性 − 30) ÷ 20；没有人格的单位属性一律 50（设施 55）。
- 事件文字 `event.cache`（`{scrap}` `{parts}`）、`event.clue`（`{intel}`）、`event.core_sealed`（`{crystal}`）、`event.drop.salvaged`（`{parts}`）按资源 id 取参数：改了对应奖励里的资源，要一起改这几句文字（存档存的是 key 和参数，所以没改成列表）。`err.not_enough_scrap`、`err.scrap_short`、`err.intel_short` 和网页 `research.draw.intel` 的文字里直接写着“废材”“情报”。
- 网页：资源的颜色是 CSS 变量 `--res-<id>`；名字先取 `common.res.<id>`。资源表另走 `WasmEngine.resources()`（`content()` 的形状没动）。
- 评估工具：`stock_h.<id>` 三个指标（`evalkit::game::SPENDABLE`，登记在 `eval/metrics.json`）点名废材、零件、情报；机器人的零件保留量按 id 取零件；`examples/bot.rs`、`custcost.rs`、`population.rs` 按下标或 id 打固定的列。测试里按 id 取资源（`Res::get`）。

### R4 记录（2026-11-30）

纯重构：七条对照轨迹（`eval golden`）、109 场战斗对照（`tests/golden.rs`）、文字快照（`text_snapshot`）改前改后逐字节相同，`SAVE_VERSION` 没动，事件不进存档（战斗是纯函数，地图上的事件当场分发完）。R4 是在 R3 的分支（`b7ed767`，主干加 R3）上做的。

**事件的结构**（数据层，`data/event.rs`）：

- `EventKind`：事件种类，一张封闭的清单，19 种。战斗里 11 种（`enter`、`round_start`、`ally_targeted`、`ally_hit`、`ally_low_hp`、`tag_landed`、`tag_consumed`、`tag_tick`、`own_hit`、`tagged`、`shield_broken`），地图上的时钟 `clock`，队员的经历 7 种（`tag_received`、`tags_consumed`、`survived_low_hp`、`route_fight_won`、`surge_held`、`tiles_revealed`、`rift_garrison_hour`）。
- `Event<U> { kind, on, by, tag, n }`：哪一种、发生在谁身上、谁引起的、和哪个标签有关、多少（层数、格数、次数；时钟是这一刻）。`U` 是游戏层给“谁”的编号：战斗里是单位下标，地图上是队员编号。
- 句式的时机就是事件名：`When::event()` 把时机对到事件种类（`always` 常驻、`ordered` 由指令挑，都不是事件；`every` 听 `clock`，间隔是订阅自己的筛选）。
- R2 的计数事件并进来了，不留两套：`data::counters::Event` 删掉，`counters.json` 的 `on` 就是 `EventKind`（只许经历类，校验查），另加可选的 `tag`（只记这个标签被施加；现有内容没用）。标签定义的 `received_counter` 仍然听 `tag_received`。`operative::note`、`tally` 删掉，改成发事件。

**订阅表**：`mech/bus.rs` 的 `Subs`：一张句式表按事件种类分好的下标（外加常驻那一格），表内按句式的先后，用计数排序建，不用哈希表。单位入场时给它身上的句式建一份（`Unit::subs`），给它的技能按技能先后建一份（`Unit::reacts`，反应技能用）；经历计数表在读内容时建一份（`Content::counter_subs`）；听时钟的是 `Content::timed`（原来就有）里局面上放着的定义。原来战斗里每次都要把单位身上的句式整张按时机筛一遍（`outs(When)`），反应还要按技能 id 查一次技能表，现在直接取那一格。

**谁发、谁分发**：

- 游戏层在事情发生的地方发事件，种类写明：`Event::new(EventKind::…)`。地图上交给 `bus::emit`（出征路上的经历先用 `bus::tally` 记在这一趟上，回城再记）；战斗里交给 `battle/listen.rs`（`battle.rs` 的子模块，单位、站位和条件都在 `Battle` 里），并说明给谁听（`Ear`）。
- 分发决定谁在听、按什么顺序、条件成立没有，条件成立的句式交回发事件的地方执行。执行还按结果的种类写在各处（伤害、挂标签、回血、转化……），等 R6 的动词登记表再收成一处。
- 条件统一由分发检查。原来回血（回合开始、消耗回血）、爆发、命中挂标签、护盾破裂、转化这几处不看句式的条件（转化只看第一个条件），现在都看；现有内容里这些句式没有条件，或者只有原来就看的那一个，所以行为不变。两处理论上的差别（现有内容碰不到）：一个单位带几条“推到 n 层多行动一次”而 n 不同时，现在取第一条条件成立的，原来取第一条再判断；`tagged`、`enter` 的条件里“对象”现在是事情发生在的那个单位，原来是空的。

**分发的顺序**（和改前一模一样，所以日志顺序、战斗结果不变；战斗里不用随机数，地图上分发不碰随机数）：

| 听众 | 用在 | 顺序 |
|---|---|---|
| `Ear::On` / `Ear::By`：事情发生在谁身上 / 谁引起的，他身上的句式 | 入场、回合开始、被挂标签、护盾破裂 / 命中、消耗回血、消耗爆发、推到几层 | 身上的先后（`UnitSpec::effects`：特质、装备、条令、设施规则） |
| `Ear::Side`：一方在场的全体的规则改变（标签转化） | 标签落下、被消耗、跳动 | 在场的单位（站着的，含只支援的）按入场先后，每人按身上的先后；同一个来源、同一个起始标签只转化一次 |
| `Battle::responder`：反应技能 | 被瞄准、挨打、残血、标签落下、被消耗 | 在场的单位按站位（前排先、槽位、入场先后），每人按技能先后；第一个条件成立、付得起的出手 |
| `Battle::reaction_row`：反应表 | 标签落下（每个新落下的标签一次） | `reactions.json` 的行序，第一行成立的发生 |
| 时钟 | 每一刻 | 局面上放着的定义按 id，每个定义里按句式先后；谁到点在这一刻开始时定下 |
| 经历计数 | 队员的经历 | 先标签定义的 `received_counter`，再 `counters.json` 的行序 |

和“一件事发生、所有订阅者一起听”不一样的地方：**分阶段投递**。同一件事在不同的时候由不同的听众听，发出点就有几处，这是原来的先后，改了就改玩法。例如一击消耗了标签：算这一击伤害时攻击者的“消耗爆发”先听（它加在这一击上），这一击结算完消耗者回血、本方的转化再听，再往后（标签落下、挨打的反应之后）反应技能才听。标签反应又消耗了标签，算第二件事，再发一次。

**改成事件的时机**：`When` 里除了 `always`、`ordered` 的全部 12 种，加上 7 种经历。每种从哪里发写在 `tests/events.rs` 的 `EMITTERS`：

| 事件 | 发出点 |
|---|---|
| `enter` | `battle::spawn` |
| `round_start`、`tag_tick` | `effects::dots` |
| `ally_targeted`、`own_hit` | `effects::act` |
| `ally_hit`、`ally_low_hp` | `effects::after_hit` |
| `tag_landed` | `effects::tag_reactions`（反应表）、`act`（推到几层）、`settle`（转化）、`after_hit`（反应技能） |
| `tag_consumed` | `effects::hit`（爆发）、`note_consumed`（回血）、`settle` 两处（这一击的、标签反应的转化）、`after_hit`（反应技能） |
| `tagged`、`shield_broken` | `effects::add_tag`、`effects::take_damage` |
| `clock` | `sim::process_instant`（原来直接调 `timed::run`） |
| `tag_received`、`tags_consumed`、`survived_low_hp` | `operative::battle_events` |
| `route_fight_won`、`tiles_revealed` | `routes::plan_trip`、`routes::commit_trip` |
| `surge_held` | `defense::resolve_surge` |
| `rift_garrison_hour` | `economy::hour_step` |

顺手把 `effects::act` 和 `run_reaction` 里一模一样的“消耗回血 → 转化 → 标签反应 → 反应消耗的再转化”合成 `effects::settle`（`act` 里多出来的“同一方就不往下”是空操作：进攻的对象总在对面）；反应的上下文 `ReactCtx` 换成事件本身。

**还没改的**：

- `always`（常驻）：规则开关、伤害修正、跳动减伤、属性加成。它们不是“发生了什么”，是一直在的；战斗里按 `Battle::standing` 读（也用订阅表的常驻那一格），属性管线照旧。
- `ordered`（主动技能）：由指令挑（`battle::choose`），不是事件。
- 设施和政策守城时 `enter` 给一方全体挂的标签（`who` 是 `side`、`foes`）和接地：拼战斗输入时读（`sentence::side_tags`、`grounding`，在 `field`/`defense`），开打时作为输入里的标签施加，不经过 `enter` 事件。改成事件要把“给一方全体挂标签”做成通用动词，和 R6 缠在一起。
- 地图上的定时步骤（起身、回城、敌袭、结算、自动化……）是游戏层的时钟表（第一阶段第 10 步 `BEATS`），不是句式的时机，不在 R4。
- 局面里的事件记录（`mech::state::EventKind`，玩家看到的日志，进存档）不是总线上的事件，名字撞了，机制层里总线的种类在 `operative`、`routes` 里写成 `Happened`。
- 句式还听不到经历类事件（战斗外没有句式解释器）；R5 让任务目标和解锁条件“等某个事件若干次”时，再给它们加订阅者。
- 规则层还没切出目录（R8）：`bus.rs`、`listen.rs` 都在机制层，归“规则件”组；`listen.rs` 因为要用 `Battle` 的私有字段，只能做 `battle` 的子模块，R8 要给它一个接口（单位、条件、站位）才搬得出去。

**护栏**：`tests/events.rs`（新）两条：`every_event_has_its_emitters`——`EventKind` 每一种都有发出点，发出点（文件、函数、几处）和 `EMITTERS` 逐条相等，`Event::new` 的种类必须写明；`only_the_bus_picks_sentences_by_time`——机制层里认时机枚举 `When` 的只有 `bus`（建订阅表、找听时钟的句式）、`battle`（入场建订阅表、主动技能）、`routine`（只读推导），别处不许自己按时机挑句式。`tests/decouple.rs` 的 `GROUPS` 把 `bus`、`listen` 归进“规则件”，两张清单没变（`UPWARD` 仍是空的）；`tests/layers.rs`、`tests/everything.rs` 没改。原来只设“每个变体有且只有一个发出点”的想法改成了上面的清单：标签落下、被消耗按分阶段投递本来就有几处。

**用时**：`eval run greedy --seeds 3 --hours 72`，改前改后的程序交替各跑两次，按 user CPU 时间（秒）：改前 365.1、373.8，改后 367.0、377.0（多 0.5%～0.8%，在机器上别的任务的波动之内，没有另做优化）。结果文件除 `build` 指纹外相同。

**和上面设计不一样的地方**：

- 设计说“同一个事件有多条句式在等时，先后按定义表里的顺序 + 实体编号”。战斗里实际是上面那张表：一个单位身上按 `UnitSpec::effects` 的先后（不是定义表的先后），一方的规则改变按入场先后，反应按站位。照原样保留，否则日志顺序会变。
- 事件里“和哪个量有关”现在只有标签；量的登记表在 R5/R6。
- 分阶段投递（上面）。
- `counters.json` 的行多了可选的 `tag`。

### R5 记录（2026-11-30）

行为不变：七条对照轨迹（`eval golden`，不带 `--bless`）全部 ok，教学关走法（`eval tutorial --check`）ok，109 场战斗对照没变。存档结构变了（`Cycle::done` 的键从“动作”换成事件种类），`SAVE_VERSION` 27 → 28，不写迁移；对照轨迹不读存档，没有重记。

**条件式**（数据层，`data/condition.rs`）：内容里所有“什么时候算成立”都是同一种写法。

| 写法 | 意思 |
|---|---|
| `"always"`、`"never"` | 常量 |
| `{"all": […]}`、`{"any": […]}`、`{"not": …}` | 组合 |
| `{"read": "<量>", "of": …, "tag": …, "tile": …, "id": …, "at_least": n}` | 读一个量和一个数比；比法是 `at_least`、`at_most`、`below`、`above` 里恰好一个；参数看量要什么（读入时查，多了少了都报错） |
| `{"count": "<事件>", "at_least": n}` | 这一轮某种事件发生过几次（只在地图上） |
| `{"event": {"tag": "shock"}}`、`{"event": {"reached": 3}}` | 眼前这件事（只在战斗里的句式）：和这个标签有关；把对象身上某个标签推到了几层 |

`of` 是对谁读：战斗里 `self`、`target`（事件发生在的单位）、`allies`（我方还站着的，含自己）、`foes`；地图上 `roster`（花名册）。读一群人是“有人满足”：往上比取最大的，往下比取最小的，一个人也没有就不成立。进度（解锁和部门显示的“有/要”）：`at_least` 的读数和计数是读数和门槛，`all` 是成立了几项/一共几项，别的是 0/1。写法上的错（量放错了地方、参数不对）读内容时就报（句式在反序列化时，地图上的在 `data::validate`，还查设施、部门、资源、计数名、格子存在）。

**量的登记表**：`data::condition::Qty`，一张封闭的清单（和 R4 的事件种类一样放在数据层），每一项写明在哪里读（战斗/地图）、要什么参数、`of` 能写什么。

| 类 | 量 |
|---|---|
| 数据定义的（按数据表的 id 读） | `stacks`（标签层数，`tag` 不写是层数最高的那种可叠加标签）、`counter`（经历计数，`of: roster`）。资源存量不能读（单向记账，#273、#275） |
| 游戏层登记的，战斗里 | `hp_pct`、`foes`、`wave`、`round`、`defending`、`cat`（定义的类别标签；战斗里的单位读出 0，定时句式读实体） |
| 游戏层登记的，地图上 | `hp_pct`（`of: roster`，倒下算 0）、`tiles_owned`、`owned`、`won`、`stopped_at`、`built`、`owned_former`、`department`、`route_wins`、`surges_held`、`research_draws`、`reactions`、`reaction_kinds`、`tiles_claimed`、`hired`、`counters_won`、`customized`、`max_ring`、`max_trust`、`garrisons`、`policies`、`codex`、`archived`、`cycles`、`active`、`routes_out` |

怎么读是游戏层的事：地图上的在 `mech/measure.rs` 的 `read`（一个没有兜底分支的 `match`，加一项量不写读法编译不过），战斗里的在 `battle/effects.rs` 的 `Battle::measure`。解锁、部门、编排、结局、任务、特别队员都经 `measure::holds`/`progress` 读，原来 `unlocks::progress`、`tasks::done`、`sim::special_progress` 里各自的数法删掉了。

**“等某个事件若干次”走事件总线**：`EventKind` 加了七种玩家亲手做的事（`dispatched`、`route_set`、`claimed`、`built`、`hired`、`healed`、`equipped`），命令被接受以后由 `unlocks::played` 按命令认出来发给 `bus::emit`（认法和原来 `action_of` 一样：推进令也算派遣，空路线不算，自动化代做的不算）。读内容时把所有地图条件里的 `count` 收成订阅（`Content::counted`）；`bus::emit` 对订阅了的种类在 `Cycle::done`（事件种类 → 次数，每一轮清零）加一。所以没有条件数的事不再记（原来八种动作全记）；`Cycle::done` 不在局面数据里，对照轨迹不受影响。`EventKind::experience()` 改成只认七种经历，新加 `on_map()`（经历 + 玩家的事，`count` 只许数这些）。`tests/events.rs` 的 `EMITTERS` 多了这七种的发出点（这是登记表不是豁免清单；`UPWARD`、`CLIENT_RUNS`、`WHEN_ALLOWED`、`layers.rs`、`everything.rs` 的清单都没变长）。

**旧写法 → 新写法**（内容文件由转换脚本一次改完，不留旧写法的反序列化）：

| 旧 | 新 |
|---|---|
| 解锁 `{"own_tile": {"tile": T}}` | `{"read": "owned", "tile": T, "at_least": 1}` |
| `{"own_tiles": {"n": N}}` | `{"read": "tiles_owned", "at_least": N}` |
| `{"built": {"facility": F, "n": N}}` | `{"read": "built", "id": F, "at_least": N}` |
| `{"own_former": {"former": F, "n": N}}` | `{"read": "owned_former", "id": F, "at_least": N}` |
| `{"done": {"action": "dispatch/route/claim/build/hire/heal/equip", "n": N}}` | `{"count": "dispatched/route_set/claimed/built/hired/healed/equipped", "at_least": N}` |
| `{"done": {"action": "research/surge_held/route_win/reaction/reaction_kind", "n": N}}`（原来就是现读的统计） | `{"read": "research_draws/surges_held/route_wins/reactions/reaction_kinds", "at_least": N}` |
| `{"won_tile": {"tile": T}}`、`{"stopped_at": …}`、`{"department": {"id": D}}` | `{"read": "won"/"stopped_at", "tile": T, "at_least": 1}`、`{"read": "department", "id": D, "at_least": 1}` |
| `{"low_hp": {"pct": P}}` | `{"read": "hp_pct", "of": "roster", "below": P}` |
| 任务 `"check": "route_set"` | `"when": {"any": [route_wins ≥ 1, routes_out ≥ 1]}` |
| 任务 `route_win`、`claim`、`research`、`hire`、`garrison`、`reaction`、`counter`、`policy`、`archive`、`customize`、`collapse` | `route_wins`、`tiles_claimed`、`research_draws`、`hired`、`garrisons`、`codex`、`counters_won`、`policies`、`archived`、`customized`、`cycles` ≥ 1 |
| 任务 `build` | `{"all": [active ≥ 1, built ≥ 1]}`（不写 `id` 是任何设施） |
| 特别队员 `"condition": "trust_full"/"route_ring"/"surges_held", "need": N` | `"when": {"read": "max_trust"/"max_ring"/"surges_held", "at_least": N}` |
| 句式 `"conds": […]` | `"if": 条件式`（多条是 `all`，空的不写） |
| `"defending"` | `{"read": "defending", "at_least": 1}` |
| `{"target_has_tag"/"self_has_tag": {"tag": T}}` | `{"read": "stacks", "of": "target"/"self", "tag": T, "at_least": 1}` |
| `{"event_tag": {"tag": T}}` | `{"event": {"tag": T}}` |
| `{"pair": {"a": A, "b": B}}` | `{"all": [{"any": [{"event": {"tag": A}}, {"event": {"tag": B}}]}, stacks target A ≥ 1, stacks target B ≥ 1]}` |
| `{"any_tag_reached": {"n": N}}` | `{"event": {"reached": N}}` |
| `{"kind": {"cat": C}}` | `{"read": "cat", "of": "target", "id": C, "at_least": 1}` |
| `{"rule": {"t": "self_hp_below", "pct": P}}` 等战术条件 | `hp_pct` self below P；`self_hp_above` → `at_least`；`ally_hp_below` → `of: allies`；`enemy_has_tag`/`enemy_tag_at_least` → `stacks` foes；`any_tag_at_least` → `stacks` foes 不写 tag；`enemy_count_at_least` → `foes`；`wave_at_least`/`round_at_least` → `wave`/`round` |
| 场景 `done` 的键 `dispatch` 等 | `dispatched` 等；`research`、`surge_held`、`route_win`、`reaction`、`reaction_kind` 去掉（条件从来不读它们） |

**战斗里的快速路径**：句式的 `if` 读入时翻一次（`sentence::compiled`/`compile`）：认得出的写法翻成原来的专用条件（`Check::TargetHasTag`、`Pair`、`EventTag`、`Rule(Cond::…)` ……），战斗代码、反应表的推导、本局套路这些按 `Check` 认东西的地方一行没改；认不出的整个放进 `Check::General`，由 `Battle::measure` 按登记表读（定时句式在 `timed::meets` 读 `cat`）。写出时翻回条件式（`decompile`），句式的 JSON 来回测试照样过。所以热循环没变慢。`pair` 的写法比原来长：快速路径的 `Pair` 认“这件事的标签是 A 或 B”用的是事件的主标签，`General` 里的 `event.tag` 用的是“这件事说到了这个标签”（含一起落下的几种），写成别的形状时两者在一起落下几种标签时可能不同——现有内容都走快速路径。

**没改的**：

- **战术规则**（`Gambit` 的 `Cond`，玩家编辑的两条件写法）：它是命令和局面数据的协议（网页编辑器、文字版、机器人都按它），存下来的指令也是 `Check::Rule(Cond)`。只是句式里出现的战术条件改成了条件式。要统一得改协议，留着。
- **规则层的目录**（R8）：`measure.rs` 在机制层“进度”组（`tests/decouple.rs` 的 `GROUPS`）；量的登记表和条件式在数据层。
- **事件里“和哪个量有关”**仍然只有标签；事件不带量。和动词登记表（R6，“改一个量”）一起做。
- **局面里没有登记成量的**：时间、威胁、某类建筑总数（含住房）。用到再加。
- 出征路上的经历先记在这一趟上（`bus::tally`），回城时直接记到人身上，不经 `bus::emit`，所以 `count` 数经历类事件时数不到出征路上的（现有内容不数经历）。

**显示**：解锁和部门的条件说法（`view::cond_text`）按新写法认，现有内容的每一条说法和以前逐字一致（`view.rs` 的测试拦着内容里没有说法的条件）；认不出的说成 `unlock.cond.other`，`all` 用 `unlock.cond.and` 连起来（两个新文字）。文字版的目标格（`goal_tiles`）在编排和结局的条件里找 `won`。

**用时**：`eval run greedy --seeds 3 --hours 72`，按 user CPU 时间（秒）：改前 368.1、370.8，改后 349.6、345.3（没有变慢；差的这几秒是机器上别的任务的波动，改前那两次和另一个代理的构建同时跑）。四份结果文件除 `build` 指纹外完全相同。

**文字快照**：`text_snapshot` 改前改后只有一行不同：`## content` 段（`content_view` 的 JSON）里设施和政策的 `defence` 句式，`"conds":["defending"]` 变成 `"if":{"read":"defending","at_least":1}`。其余（局面、战报、试运行、拒绝、文字版、轮回之间）逐字相同。网页的 `text_dump.mjs` 改前改后逐字节相同。

**和上面设计不一样的地方**：

- 量的登记表是数据层的一张封闭清单（`Qty`），不是游戏层按名字登记的表：和 R4 的事件种类一样，名字读内容时就换成枚举，`match` 没有兜底，漏写读法编译不过。代价是另一个游戏要改这张清单（R8 切目录时再看要不要拆成“数据定义的”和“游戏登记的”两半）。
- 设计的例子 `{"read": "stacks", "of": "event_unit", …}` 里的 `event_unit` 写成 `target`；“我方、敌方”是 `allies`、`foes`，读一群人是“有人满足”。
- 比较是四个词（`at_least`、`at_most`、`below`、`above`），另有 `count`（事件次数）和 `event`（眼前这件事）两种叶子。
- 战斗里保留了专用条件做快速路径（数据写法已统一）。

### R6 记录（2026-11-30）

行为不变：七条对照轨迹（`eval golden`，不带 `--bless`）全部 ok，教学关走法（`eval tutorial --check`）ok，109 场战斗对照（整份报告连日志取摘要）没变，所以日志顺序、随机数顺序都没变。`SAVE_VERSION` 没动（28）：存档里没有句式，局面数据也没变。`eval price` 改前改后的结果逐字节相同（注意：主干上提交的 `engine/eval/prices.json` 本来就和改前的代码重跑出来的不一样，63 行，是之前的提交没重记，不是 R6 引起的；这一步没有动它），本局套路（`mech/routine.rs`）的测试照过。

**句式的“做什么”是一串动词**：内容里的 `"then": [旧结果…]` 改成 `"do": [步…]`，每一步是 `{"verb": 名字, 参数…}`。

```json
{"when": "tag_landed", "if": {"event": {"tag": "shock"}}, "who": "event",
 "do": [{"verb": "add", "q": "stacks", "tag": "mark", "n": 1}, {"verb": "extra_action"}]}
```

**动词登记表**（数据层 `data/verb.rs`）：

- `VERBS`：一行一个动词，名字、是通用的还是游戏层登记的、触发时执行还是常驻被读。下标就是 `Outcome::verb()`。
- `Outcome`：一个动词一个变体，serde 按 `verb` 认名字（`deny_unknown_fields`，多写、少写参数都报错）；`Outcome::problems` 再查参数的搭配（比如 `add` 的 `tag` 只跟 `q: stacks`，`n` 和 `bp`+`of` 二选一，量必须是能写的），句式反序列化时逐步跑，读内容时就报出来。没有的动词名 serde 直接拒。
- 执行函数在机制层：战斗里是 `battle/verbs.rs`（`battle` 的子模块，归“规则件”组）的 `RUN`，和 `VERBS` 同样下标的函数指针表，读内容时动词已经是枚举，所以执行是 `RUN[o.verb()]`，热循环里不查名字。测试拦着：登记表的名字和变体一一对上、每个“触发时执行”的动词在 `RUN` 里有函数（`leave` 由调度做、`swap` 在地图上 `mech/timed.rs`）。
- 修正（`modify` 的 `what`：`Modifier`）和开关（`switch` 的 `rule`：`Switch`）也是两张封闭清单，由用到它的规则读（`Battle::standing`、`Unit::switch`、`sentence::modified`、`sentence::marked`）。

| 通用动词 | 参数 | 意思 |
|---|---|---|
| `add` | `q`（量，R5 的 `Qty`）、`tag`、`n` 或 `bp`+`of`、`per`、`to` | 给对象的一个量加减。能写的量（`Qty::writable`）：`stacks`、`pp`、`shield`、`hp`（直接改，不过护盾、不致死）、`warden`（这一场的控制度） |
| `set` | `q`、`tags`、`n` | 把量设成 `n`，降下来的层数算被消耗 |
| `convert` | `to`、`n` | 把事件里的标签（条件里点名的）转成另一个标签 |
| `hurt` | `bp`、`of`、`per`、`to` | 直接扣血，不看防御 |
| `heal` | `bp`、`of`、`scale`、`per`、`to` | 治疗 |
| `emit` | `event`、`to` | 发一个反应技能听的战斗事件（被瞄准、挨打、残血、标签落下、被消耗） |
| `modify` | `what` + 各自的参数 | 常驻的修正：`damage`（阶段、万分比、`per`）、`dot_cut`、`stats`、`surge`、`reveal` |
| `switch` | `rule`（`absorb` 带 `tag`） | 规则开关：`chain_reactions`、`overflow`、`tag_reactions`、`absorb`，地图上的 `cross_barrier`、`fog_walk`、`shared_garrison`、`trust_garrison` |

`of` 是按谁的什么算：`max_hp`（收到的人的最大生命）、`atk`（出手的人的攻击）、`event`（事件里的数，见下）；`per` 是算几次：`once`、`consumed_stack`、`{"own_stack": 标签}`。

| 游戏层登记的动词 | 为什么不拆成通用动词 |
|---|---|
| `damage` | 命中、属性加成、防御、标签增伤减伤、消耗加成、日志公式：这就是这个游戏的伤害管线 |
| `guard` | 替队友挡刀要改这一击的对象，是回合调度的事 |
| `extra_action` | “每回合一次”的再动一次，和回合结构绑在一起 |
| `spread` | “主对象带着才扩散、其余每人一层”：用 `add` 写要给对象和数量各加一种选择器，只有一个技能用 |
| `amplify` | “对象身上已有的可叠加标签各加几层”：同上 |
| `leave` | 指令里的离场（计划/紧急），由调度做 |
| `swap` | 地图上交换两个实体的位置（定时句式） |

**旧结果 → 新写法**（内容文件由转换脚本一次改完，不留旧写法的反序列化）：

| 旧 | 新 |
|---|---|
| `{"add_tag": {"tag", "stacks", "to"}}` | `{"verb": "add", "q": "stacks", "tag", "n", "to"}`（`to` 是 `main` 不写） |
| `{"gain_pp": {"pp"}}` | `add` `q: pp`、`n`、`to: own` |
| `{"shield": {"ratio"}}` | `add` `q: shield`、`bp`、`of: max_hp` |
| `{"self_damage": {"bp"}}` | `add` `q: hp`、`bp` 取负、`of: max_hp`、`to: own` |
| `{"heal": {"ratio", "scale"}}` | `heal` `bp`、`of: atk`、`scale` |
| `{"heal_share": {"bp", "per", "to"}}` | `heal` `bp`、`of: max_hp`、`per`、`to` |
| `{"burst": {"bp", "of", "per", "to"}}` | `hurt`，`of: broken_shield` 改成 `of: event` |
| `{"consume": {"tags"}}` | `set` `q: stacks`、`tags`（`n` 是 0 不写） |
| `{"transmute": {"to", "stacks"}}` | `convert` `to`、`n` |
| `{"stats": {…}}`、`{"damage_mod": {…}}`、`{"dot_cut": {…}}`、`{"surge_strength": {"bp"}}`、`{"map": {"reveal_bonus": n}}` | `modify` `what: stats/damage/dot_cut/surge/reveal`，参数原样（`reveal` 的数叫 `n`） |
| `{"rule": "x"}`、`{"rule": {"absorb": T}}`、`{"map": "x"}` | `switch` `rule: x`（`absorb` 另写 `tag`） |
| `{"rule": {"grounding": {"tag", "per_stack"}}}`（`when: always`） | 整条改写：`when: tag_consumed`，`if` 加上 `{"event": {"tag": T}}`，`do: [{"verb": "add", "q": "warden", "n": per_stack, "per": "consumed_stack"}]` |
| `{"damage": …}`、`{"spread": {"tag"}}`、`{"amplify": {"stacks"}}`、`"guard"`、`"extra_action"`、`"swap"`、`{"leave": …}` | 同名的游戏层动词，`amplify` 的数叫 `n` |

内部的数据类型也是这张表：`sentence::Outcome` 就是 `verb::Outcome`（一个动词一个变体，不再有翻译前后两份），评估工具、本局套路、属性管线这些按结果分析句式的地方直接按动词认（`Outcome::Add { q: Qty::Stacks, .. }` 等）。`MapMark` 并进了 `Switch`（`reveal_bonus` 是修正），`Switch::Grounding` 没有了。

**执行收成一处**：战斗里每个动词一个函数（`battle/verbs.rs`），发事件的地方只建场合（`Cx`：哪种场合 `Mode`、谁出手、主对象、事件的数、原因和深度）、交出句式、读回结果拼日志。原来按种类写在 `effects.rs` 各处的执行都搬过去了：主动技能（对本方、进攻）、反应技能、反应表的一行、入场挂标签（单位自己的和场合给的）、命中时挂到对象身上、被挂标签时回能量、护盾破裂反伤、一方的标签转化、推到几层再动一次、接地。同一个动词在不同场合措辞不同（`battle.support.*`、`battle.react.*`、`battle.tag_reaction.*`……）、对象怎么找不同，都写在动词自己的函数里，和原来逐字一样。

没有一条一条执行的几处（写在 `Battle::gather` 的说明里）：回合开始的再生、消耗回血、消耗爆裂是**发事件的地方把听到的几条加起来做一次**（两个再生来源是一次治疗、一行日志），这是游戏的合成规则，逐条执行会改日志；它们按动词读数（`heal`/`hurt` 加 `per`），不再按旧结果的种类。常驻的修正和开关本来就不执行。

**R4、R5 遗留的几件**：

- **执行收成一处**：见上。
- **设施和政策守城时“给一方全体挂标签”、接地，改成事件加通用动词**：`BattleInput` 的 `grounding` 删掉，`ally_tags`/`enemy_tags` 只剩这一轮的修正（不是句式）；新加 `scene`：场合的句式（`field::stage` 放进去：范围内的设施和政策的入场句式，`Sentence::opens`；脚下那座设施的其余守城句式，也就是接地）。战斗里它们像单位身上的句式一样听事件（`listen.rs` 的 `heard_scene`，订阅表 `Battle::scene`），`who: side` 是我方的、`foes` 是敌方的：单位入场时听 `enter`，`add` 标签挂到入场的人身上；有人消耗了标签时（`note_consumed` 对每种被消耗的标签发一次 `tag_consumed`）接地的句式听到，`add` 控制度。挂的先后和原来一样（身上的开场标签、自己的入场句式、这一轮的修正、场合的），日志来源仍是设施的 id（新的来源种类 `SourceKind::Site`）。`sentence::side_tags`、`grounding`、`surge_bp`、`battle::Grounding` 删掉；敌袭强度改用 `sentence::modified` 读 `modify surge`。
- **事件里“和哪个量有关”不再只有标签**：`data::event::Event` 加了 `q: Option<Qty>`（`n` 数的是什么）：说到标签的事件（`.tag(t)`）是 `stacks`，护盾破裂是 `shield`、`n` 是破掉的护盾量（`.about(q, n)`）。动词的 `of: event` 读的就是它（护盾反伤：`hurt` `of: event`）。
- **量也要能由游戏层登记吗**：这一步没做，和量一样，动词登记表是数据层的一张封闭清单，分“通用/游戏层”两半（`VerbSpec::general`），执行函数在游戏层。理由和 R5 一样：读内容时名字就换成枚举，`match` 没有兜底，漏写执行函数或读法编译不过（或测试不过）；要让游戏层在运行时往数据层登记，就得在读内容之前按顺序注册、参数改成动态的，丢掉这些检查，而数据层也不能引用游戏层。R8 切 `rules` 目录时再把两张表各拆成“规则层的”和“游戏层的”两半。量的清单为动词加了四种战斗里能写的：`hp`、`pp`、`shield`、`warden`（`Qty::writable`）。

**护栏**：`tests/events.rs` 的 `EMITTERS` 多了新的发出点（这是登记表不是豁免）：`effects::note_consumed` 多一处 `tag_consumed`（给场合的句式），`verbs::emit` 发五种反应技能听的事件；`tests/decouple.rs` 的 `GROUPS` 把 `verbs` 归进“规则件”；`UPWARD`、`CLIENT_RUNS`、`WHEN_ALLOWED`、`layers.rs`、`everything.rs` 的清单都没变（`field` 挑入场句式用 `Sentence::opens`，不自己认时机）。`verbs.rs` 里的字段避开了资源名（`parts` 叫 `bits`）。

**用时**：`eval run greedy --seeds 3 --hours 72`，按 user CPU 时间（秒）：改前 343.6、346.9，改后 349.2、345.9（多 0.7%，在波动之内；改前另有两次 385.6、363.1 是和文字快照同时跑的，不算）。战斗里按名字查表的事没有：动词读内容时就是枚举，执行按下标取函数指针；单位身上的句式改成借战斗输入里的（`Unit::rules` 是 `&'a [..]`），不再每场复制一份。结果文件除 `build` 指纹外相同。

**文字快照**：`text_snapshot` 改前改后只有一行不同：`## content` 段（`content_view` 的 JSON）里设施和政策的 `defence` 句式换成了新写法（`"then"` → `"do"`、接地那条整条改写）。其余（局面、战报、试运行、拒绝、文字版、轮回之间）逐字相同，玩家看到的效果说明文字没有变。网页的 `text_dump.mjs` 改前改后逐字节相同。

**和上面设计不一样的地方**：

- 设计说通用动词只留五个（改一个量、挂/消/转标签、发事件、移动实体、开关）。实际是八个：改量（`add`）、设量（`set`，取代“消标签”）、转（`convert`）、直接扣血（`hurt`）、治疗（`heal`）、发事件（`emit`）、修正（`modify`）、开关（`switch`）。治疗和扣血单列，是因为它们有“过不过护盾、记不记治疗量、能不能致死”的规矩，混进 `add hp` 会让一个动词带一串开关；“挂标签”就是 `add` `q: stacks`。“移动实体到某个容器”没有做：现有句式里没有（装备入库、队员入队是命令，不是句式），`swap` 是游戏层动词。
- 设计把“扩散、增幅”算进通用的标签动词，这里留作游戏层动词（理由见上表）。“替队友挡刀、再行动一次、造成伤害”和设计一样是游戏层的。
- 设计例子里的 `{"verb": "add_tag", "to": "event_unit", "tag": "lock", "stacks": 1}` 写成 `{"verb": "add", "q": "stacks", "tag": "lock", "n": 1}`，`to` 用原来的 `Rel`（`main`、`own`、`attacker`、`all_foes`、`other_foes`、`all_allies`）。
- 动词登记表和量一样是数据层的封闭清单（见上）。
- 再生、消耗回血、消耗爆裂仍由发事件的地方合成（见上）。
- 两处理论上的差别（现有内容碰不到）：一条句式里写了两个回能量（`add pp`）的步，原来只取第一步，现在两步都做；接地的设施有两条接地句式时，原来合成一行日志，现在各记一行。

### R7 记录（2026-11-30）

纯重构：`eval golden` 七条、`eval tutorial --check`、文字快照（改前改后逐字节相同，`content_view` 不带开局配置）、网页和存档都没变，`SAVE_VERSION` 没动。

**新数据**：`content/start.json`（数据层 `data/start.rs` 的 `Start`，`data::start::start()` 取，`deny_unknown_fields`），读内容时 `Start::check` 校验每个 id 存在。

| 字段 | 含义 | 以前 |
|---|---|---|
| `crew` | 每个周期开局的队员（职业类），一起成第一支小队 | `START_CREW` |
| `hub_doctrine` | 研究池的起点条令 | `HUB_DOCTRINE`（`doctrine::HUB` 改成函数 `hub()`） |
| `fallback_class` | 职业没写职业类时的兜底 | `FALLBACK_CLASS` |
| `profile` | 随机地图的局用的解锁档案（必须全部开放）；`maps.json` 没写 `unlocks` 的地图也用它（读内容时填上） | `PROFILE_DEFAULT` |
| `tutorial_map` | 新玩家开始的固定地图 | `TUTORIAL_MAP` |
| `hq_guard`、`militia_unit` | 没人驻守时站在总部的守军、街区的民兵单位（`defenders.json`） | `HQ_GUARD`、`MILITIA_UNIT` |

教学的解锁档案不再单列：`Start::tutorial()` 取教学地图自己写的 `unlocks`（`PROFILE_TUTORIAL` 去掉）。

**诊所的反击加成**：不新增字段也不用句式，直接按设施已有的 `medical`（“医疗建筑”，路过回血用的同一个标记，现有内容只有诊所一个）：反击赢了，街区里有一座自己持有的医疗建筑，守备恢复取 `warden_counter_restore_clinic`，否则取 `warden_counter_restore`。`CLINIC` 去掉，机制层不再点名诊所。没用句式是因为它是一条命令的结算规则，不是建筑在某个时机对谁做的事；用句式要新增结果种类，和 R6 冲突。

**`hooks.rs` 还剩**（留下的原因）：

- `HOUSING`：定义是 `defs::housing()` 用代码造的，不在内容文件里；规则要知道“拆掉设施默认盖回什么”。认住宅仍看类别标签。
- `KIND_TILE/SQUAD/DISTRICT/FACTION`：实体表里没有内容定义的几种实体的名字，不是内容 id，不是“开局配置”。
- `RULE_AUTO_CLAIM/RECRUIT/COUNTER/MEDICATE/RESEARCH`：每条自动化背后是 `mech::sim` 里的一段专门的代码，要改成数据得先有通用的“自动做某事”的句式，和 R6 缠在一起。

测试里原来的 `hooks::CLINIC`、`TUTORIAL_MAP` 改成字面的 `"clinic"` 或 `start().tutorial_map`（机制层的测试模块不受 `tests/layers.rs` 检查）。

### R8 记录（2026-11-30）

纯重构：七条对照轨迹（`eval golden`，不带 `--bless`）全部 ok，教学关走法（`eval tutorial --check`）ok，109 场战斗对照没变，文字快照（`text_snapshot`）改前改后逐字节相同（sha256 `c4e12882…c9131c`，主干上 R6 之后的快照，没有重记 `eval/golden/text_snapshot.txt.xz`），`SAVE_VERSION` 没动（28），存档、局面数据、内容 JSON 的样子都没变。

**最终的目录和层序**（`tests/layers.rs` 的 `ORDER`）：

```
本地化 l10n → 引擎 kernel → 数据 data → 规则 rules → 游戏 mech → 客户端 client
               └──── 可复用：引擎层 + data::grammar + 规则层 ────┘
```

游戏层沿用 `mech` 这个目录名（文档里叫游戏层），没有改名：改名要动全部调用处和评估工具，收益只是名字。

| 层 | 目录 | 模块 |
|---|---|---|
| 本地化 | `src/l10n/` | 不变 |
| 引擎 | `src/kernel/` | 不变：时钟、存档信封、随机、几何、哈希、实体表和容器 |
| 数据·通用部分 | `src/data/grammar/`（新） | `cond`（条件式的写法、组合、比较、进度、JSON，从原来的 `data/condition.rs` 搬来，`git mv`）、`event`（`Event<V, U>`、事件种类的接口 `Kind`、`Hears`）、`verb`（`VerbSpec`、动词的接口 `Verb`）、`mod`（一个游戏的词汇 `Vocab`） |
| 数据·这个游戏 | `src/data/` 其余 | `condition`（量 `Qty`、`Scope`、`Whom`、`EventFilter`；`Condition`/`Reading`/`Counted`/`Leaf` 是通用类型套上这个游戏的词汇的别名）、`event`（`EventKind`，实现 `Kind`；`Event<U>` 是别名）、`verb`（`Outcome`、`VERBS`，实现 `Verb`）、`vocab`（新：`Game`，实现 `Vocab`）、其余不变 |
| 规则 | `src/rules/`（新） | `bus`（订阅表 `Subs`、听众接口 `Hall` 和按顺序分发 `heard`、事件计数 `Counts`/`count`；原来的 `mech/bus.rs` `git mv` 过来再拆）、`cond`（`World`：游戏给读法，这里 `holds`/`progress`）、`verb`（`perform` 按下标执行、`mismatches` 对表）、`timed`（`placed`、`next_after`、`due`）、`place`（`free`、`fits`、`place`、`swap`、`swap_first_pair`） |
| 游戏 | `src/mech/` | 全部原来的文件；`bus.rs` 只剩地图上的分发（时钟、经历计数、事件计数），`listen.rs` 和 `verbs.rs` 仍是 `battle` 的子模块（见下） |

**“规则件”组逐个核对**（`tests/decouple.rs` 的 `GROUPS`，组名改成“游戏件”）：

| 文件 | 归哪 | 为什么 |
|---|---|---|
| `bus` | 拆开：订阅表、分发、计数 → `rules::bus`；时钟交给定时句式、经历计数 → 游戏 | 经历计数表（`counters.json`）、`Cycle`、`GameState` 是这个游戏的 |
| `listen` | 拆开：“按听众顺序、每个按表里的先后、条件成立的交出来” → `rules::bus::heard`；`Battle` 实现 `Hall` | “这一方在场的”（站着、同一边）、反应技能谁出手（站位、反应点、链式反应开关）、反应表、场合的句式都是这个游戏的战斗规则 |
| `verbs` | 拆开：按下标取执行函数、执行表和登记表对得上 → `rules::verb`；每个函数 → 游戏 | 每个动词在战斗里做什么（日志措辞、护盾、能不能致死）是这个游戏的 |
| `timed` | 拆开：哪些定义在局面上、下一刻、这一刻轮到谁、找第一对换得成的 → `rules::timed`、`rules::place`；交换的条件（类别标签）、“正忙”（出征、告急）→ 游戏 | |
| `query` 的 `fits`/`place`/`swap`（局面组） | 拆开：位置空不空、放、交换 → `rules::place`；每种容器收什么（`takes`）→ 游戏 | 容器用途 `role::*` 和接口块是这个游戏的 |
| `measure`（进度组） | 拆开：组合、比较、进度、事件次数 → `rules::cond`；每个量怎么读 → 游戏（`GameState` 实现 `World`） | |
| `attrs` | 游戏 | 设计里把“属性管线”列在规则层，但现在的七段（定义、自身、效果、装备、场合、条令、军械）每段都是这个游戏的系统；通用的只有“按固定顺序加起来”，抽出来只剩一个循环 |
| `battle`、`effects` | 游戏 | 回合结构、命中防御伤害、标签反应 |
| `operative`、`armory`、`cost`、`pressure`、`score`、`world`、`specialty`、`mapgen`、`stash` | 游戏 | 队员、军械、价格、难度、领地、计分、地图生成、装备入库，都是这个游戏的 |

设计里规则层还有“标签、资源账本”：标签层数（`Stacks`、`tags.json`）和资源（`Resources`、`resources.json`）是按这个游戏的内容表开的，留在数据层的游戏部分；另一个游戏自己有资源表（小游戏就是），用不上这两样。

**通用/游戏两半怎么拆的**：通用的一半是“格式和机制”，游戏的一半是“清单和意思”。游戏用自己的枚举实现规则层认的 trait，规则层和 `data::grammar` 不用为它改一行；读内容时名字就换成枚举，热循环里不查名字，全部是泛型（单态化），没有动态分发。

| | 通用的一半（`data::grammar`、`rules`） | 这个游戏登记的一半 | “漏写”怎么拦 |
|---|---|---|---|
| 量 | 条件式的写法（`read`/`count`/`event`、`all`/`any`/`not`、四种比较、参数 `of`/`tag`/`tile`/`id`）、组合、比较、进度、`count` 的读法（`rules::cond`） | `Qty` 的清单和参数规矩（`Vocab::read_problems`）、每个量怎么读（`mech/measure.rs` 的 `read`、`battle/effects.rs` 的 `Battle::measure`） | 不变：`read` 是没有兜底的 `match`，加一个量不写读法编译不过 |
| 事件 | `Event<V, U>` 的结构（种类、在谁身上、谁引起、标签、量、多少）、订阅表、按顺序分发、这一轮的计数 | `EventKind` 的清单（实现 `Kind`），谁发、在哪发（`tests/events.rs` 的 `EMITTERS`） | 订阅表的格子数是 `Kind::Slots`（这个游戏是 `[u16; EventKind::N + 2]`，长度写在类型里）；格子数和种类数对不上时 `Subs::build` 第一次建表就断言失败（启动时校验，原来是编译期的定长数组）；发出点照旧由 `tests/events.rs` 查 |
| 动词 | 登记表一行的格式（`VerbSpec`：名字、通用还是游戏独有、触发时执行还是常驻）、动词的接口（`Verb`：第几行）、按下标执行（`rules::verb::perform`）、执行表和登记表对得上（`mismatches`） | `Outcome` 和 `VERBS`（实现 `Verb`），每个动词的执行函数（`battle/verbs.rs` 的 `RUN`） | 不变：`Outcome::verb` 没有兜底；`RUN` 的类型是 `[Option<Run>; VERBS.len()]`，长度不对编译不过；哪个该有函数由测试按登记表查（改用 `rules::verb::mismatches`） |
| 容器 | 位置空不空（形状：一袋、槽、前后排）、放、交换、找第一对换得成的 | 每种容器收什么（`mech/query.rs` 的 `takes`，看定义的接口块） | 不变 |
| 定时 | 哪些定义放在局面上、下一刻、这一刻轮到谁 | “每隔多久”的句式做什么（`swap`） | 不变 |

通用动词（`add`、`set`、`convert`、`hurt`、`heal`、`emit`、`modify`、`switch`）在登记表里仍标着“通用”，但它们的参数（量、标签、`of`、`per`、`to` 的写法）和执行都是这个游戏的：规则层认识的是“动词登记表”这个格式，不认识某一个动词。另一个游戏写自己的通用动词（小游戏的 `add` 给一种资源加数）。

**R4～R6 留到 R8 的事，逐项**：

| 出处 | 遗留 | 结果 |
|---|---|---|
| R4 | 规则层切出目录，`bus.rs`、`listen.rs` 在机制层 | 做了：`src/rules/` 和 `src/data/grammar/`；`bus` 拆成两半（上表） |
| R4 | `listen.rs` 要用 `Battle` 的私有字段，只能做 `battle` 的子模块，要给它一个接口才搬得出去 | 做了一半：接口是 `rules::bus::Hall`（听众数、某个听众的订阅表和句式表，句式表按 `'a` 借出，所以分发出来的句式能在之后改战斗时留着），分发的循环搬进规则层（`rules::bus::heard`，“谁听”“条件成立没有”由调用方给两个闭包）。剩下的（这一方在场的、反应技能、反应表、场合的句式）是这个游戏的战斗规则，本来就该在游戏层，所以 `listen.rs` 仍是 `battle` 的子模块：它们读单位的血量、站位、反应点，挪出去只会把 `Battle` 的字段全部公开，换不来复用 |
| R5 | `measure.rs` 在机制层“进度”组；量的登记表和条件式在数据层 | 做了：条件式搬进 `data::grammar::cond`，读法的组合搬进 `rules::cond`，`measure.rs` 只剩这个游戏的读法（实现 `World`），留在游戏层“进度”组 |
| R5 | 量的登记表是封闭清单，另一个游戏要改它；要不要拆成“数据定义的”和“游戏登记的”两半 | 做了前一半：另一个游戏用自己的 `Qty`（`Vocab::Qty`），不改这张清单也不改规则层。没有把这个游戏的 `Qty` 再拆成“数据定义的（`stacks`、`res`、`counter`）”和“游戏登记的”：前三个读的是这个游戏的内容表（`tags.json`、`resources.json`、`counters.json`），读法也是这个游戏的（`counter` 读花名册里最大的、`stacks` 不写标签取最高的），放进规则层就得把这几张表也搬进去 |
| R6 | 量也要能由游戏层登记 | 做了：同上，量的清单是游戏的枚举，通过 `Vocab` 交给通用部分 |
| R6 | 动词登记表拆成“规则层的”和“游戏层的”两半 | 做了：格式、接口、按下标执行、对表在通用部分；`VERBS` 和 `Outcome` 是游戏登记的（上表）。“通用动词”的参数仍是这个游戏的写法（上面说明） |
| R6 | 事件里“和哪个量有关” | R6 已做；R8 把“说到标签的事件数的是哪个量”做成 `Vocab::STACKS`（这个游戏是 `stacks`，小游戏没有标签是 None） |

**护栏**：

- `tests/layers.rs`：层序改成六层（`l10n → kernel → data → rules → mech → client`）。新加两条：`reusable_layers_know_no_game`——`src/rules/`、`src/data/grammar/` 的非测试代码不许用数据层的其余部分（`data::` 后面只能是 `grammar`，`grammar/mod.rs` 不许 `super::`），不许写这个游戏在游戏层、客户端、数据层游戏部分声明的类型名（自动从源码收，减去可复用的几层自己声明的；带路径的 `V::Qty` 和关联类型的绑定不算），不许把内容 id、资源、属性、标签 id 写成字符串，不许把资源、标签 id 写成词、属性写成字段；`minigame_uses_only_the_reusable_layers`——`tests/minigame.rs` 里每个 `idle_engine::…` 路径只能是 `l10n`、`kernel`、`data::grammar`、`rules`，不许读文件。`layers_only_reach_down` 照旧扫注释里的 `crate::…`，所以数据层的注释写 `rules` 不写 `crate::rules`。
- `tests/decouple.rs`：“规则件”组改名“游戏件”并写明通用的一半已经在 `src/rules/`；`GROUPS` 的文件没变（`bus`、`listen`、`verbs`、`timed` 还在游戏层）。
- 现有清单都没变长：`UPWARD` 空、`CLIENT_RUNS` 1 行、`EMITTERS`、`WHEN_ALLOWED`、`layers.rs`、`everything.rs` 的清单不变。

**小游戏**（`engine/tests/minigame.rs`，三个测试）：一块菜地。三种资源（种子、麦子、钱）、三格菜地（槽）、一间农舍（院子，一袋）。农舍每 30 秒：有种子且地没种满就种一棵（`plant`）、有熟的就收（`harvest`，收成 1～3 捆随机）；每 120 秒麦子够四捆就卖（`sell`）；“收过三回以后”每收一回退一颗种子（`count`）；每卖一回进五块（听 `sold`）。苗每 60 秒长一岁（`grow`），两岁算熟。自己的量 `res`/`growing`/`ripe`、事件 `clock`/`planted`/`harvested`/`sold`、动词 `add`/`plant`/`grow`/`harvest`/`sell`（登记表 + 执行表）、时机 `{"every": n}` 或事件名，内容是测试里的一段 JSON。断言：开头四分钟逐刻的结果（种、长、收、退种子、卖）；一次跳一小时和每 7 秒推一次的存档逐字节相同；存档往返后接着玩一样、版本不对的存档读不进；写法错的条件式、没有的动词、多余的参数、没有的资源都在读的时候报出来；订阅表按事件分好。

用到的部件：时钟（实现 `Timeline`，`clock::advance`）、存档信封（实现 `Saved`，`encode`/`decode`/`info`）、随机（`Rng::range`）、实体表和容器（`Store`、槽和一袋、`rules::place::fits`/`place`/`swap`）、事件总线（`Subs`、`Hall`、`heard`、`count`、`Counts`）、条件式（`Condition<Farm>` 的读写和校验、`rules::cond::holds`/`World`）、量、动词（`Verb`、`VerbSpec`、`rules::verb::perform`/`mismatches`）、定时句式（`rules::timed::placed`/`next_after`/`due`）；本地化层只经存档信封报错的文字用到。没用上的：方格几何（`kernel::geom`，菜地是槽不是方格）、“眼前这件事”（`event` 条件，菜地上没有，`Filter = ()`）、`rules::cond::progress`、`rules::place::swap_first_pair`（这个游戏的定时交换用它）、标签和属性（菜地用不上，`Tag = ()`，`STACKS` 是 None；设计里验收写的“两项属性、两个标签”没有做，属性管线在游戏层）。

**另一个游戏要复用，做这几步**：

1. 依赖这个 crate，只用 `kernel`、`data::grammar`、`rules`（和 `l10n`）。
2. 写自己的词汇：量、事件种类、对谁读、标签、“眼前这件事”、在哪里读，各是一个类型（用不上的写 `()`）；一个空结构体实现 `data::grammar::Vocab`（参数的规矩写在 `read_problems` 等里），事件种类实现 `Kind`（`Slots` 是 `[u16; 种类数 + 2]`）。
3. 写自己的动词枚举（serde 按 `verb` 认）和登记表（`[VerbSpec; n]`），实现 `Verb`；执行表是 `[Option<fn(…)>; n]`，执行走 `rules::verb::perform`，测试里用 `rules::verb::mismatches` 对表。
4. 写自己的内容格式（时机、条件式 `Condition<自己的词汇>`、一串动词），读入时跑 `problems`、收 `counts()`、建 `Subs`。
5. 局面：用 `kernel::entity::Store` 放实体、开容器，写“每种容器收什么”交给 `rules::place::fits`；局面实现 `rules::cond::World`（量怎么读、事件计数在哪）、`kernel::clock::Timeline`（下一刻用 `rules::timed::next_after`）、`kernel::save::Saved`。
6. 事件：在事情发生的地方发 `Event`，`rules::bus::count` 记次数，听众实现 `Hall`，用 `rules::bus::heard` 找出要做的句式。

`tests/minigame.rs` 就是按这几步写的，连测试约 680 行。

**还剩的耦合**：

- 只有一个 crate：另一个游戏依赖它会一起编进这个游戏的内容（`include_str!` 的 JSON、`locales/`）和游戏层，只是不调用。物理上拆成两个 crate（引擎层 + `data::grammar` + 规则层一个）是下一步，这次没做。
- 本地化层的文字目录是这个游戏的：存档信封报错用的 `err.save.*` 在 `locales/` 里。
- 引擎层还有这个游戏的痕迹：实体编号的分段（`TILE_BASE`、`DISTRICT_BASE`、`FACTION_BASE`）、实体上的 `tier`/`tags`、时钟的 `HOUR`（“每小时结算”）。
- 条件式的参数是固定的几个（`of`、`tag`、`tile`、`id`），`tile` 是一个下标；要别的参数得挤进 `id` 或改通用部分。事件的字段也是固定的（在谁身上、谁引起、标签、量、多少）。
- 句式本身（`Sentence`：时机、对象、代价、战斗的快速路径 `Check`）是这个游戏的格式，没有通用的句式；小游戏自己写了一个最小的“时机、条件、做什么”。
- 订阅表的下标是 `u16`：一张句式表最多 65535 条。
- 属性管线、标签层数、资源账本还是这个游戏的（上面“规则件”核对）。

**用时**：`eval run greedy --seeds 3 --hours 72`，改前改后的程序交替各跑两次，按 user CPU 时间（秒）：改前 345.9、345.6，改后 353.9、353.4（多 2.2%，在百分之五以内，没有另做优化；两次都多，可能是订阅表的格子改成按 `AsRef<[u16]>` 取、分发多了两个闭包）。结果文件除 `build` 指纹外相同。

### 验收：一个很小的第二个游戏

放在 `engine/tests/` 下，只依赖引擎层、数据层、规则层：自己的三种资源、两项属性、两个标签；一个不是回合制战斗的玩法（比如工人在格子间搬东西，每隔几秒结算一次）；自己登记两三个量和一个动词，写五六条句式。它能跑通、规则层没有为它改一行，才算达标；之后规则层每次改动都跑它。（R8 做成了 `engine/tests/minigame.rs`，和这里写的不一样的地方见“R8 记录”。）
