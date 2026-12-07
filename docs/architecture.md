# 引擎分层

> 设计 v2 的引擎重构（实体、容器、效果句式）已经做完，过程和每一步的对照结果见 [design-v2-refactor.md](design-v2-refactor.md)，类型的设计见 [design-v2-engine-model.md](design-v2-engine-model.md)。本文写的是现在的代码。

规则引擎（`engine/src/`）分六层。每层只能用排在它前面的层，`engine/tests/layers.rs` 会拦往上引用的代码（测试模块除外）：

```
本地化 l10n → 引擎 kernel → 数据 data → 规则 rules → 游戏 mech → 客户端 client
               └──── 可复用：引擎层 + data::grammar + 规则层 ────┘
```

| 层 | 目录 | 放什么 | 什么时候改 |
|---|---|---|---|
| 本地化 | `src/l10n/`、`locales/<语言>/` | 文字目录，`t!` / `txt!`，存档里的文字（key + 参数） | 改措辞、加语言 |
| 引擎 | `src/kernel/` | 不知道尺寸的方格几何（`kernel::geom::Grid`）、种子随机、离散事件时钟、存档信封、哈希、实体表和容器、列式存放（`kernel::cols`：同一种量排成一列，实体的行号是下标，整列套算子；变长的放旁表。#213 定的约定：新模块按列存，界城现有存放不动） | 几乎不改：它不认识任何游戏规则，也不知道棋盘多大 |
| 数据 | `src/data/`、`content/*.json` | 通用部分 `data::grammar`：条件式、事件、动词登记表的格式和一个游戏要给的词汇（`Vocab`、`Kind`、`Verb`）。这个游戏的部分：词汇（`data::vocab::Game`：量 `condition::Qty`、事件 `event::EventKind`、动词 `verb::Outcome`）、定义表（`data::defs`：每个东西带哪些接口块和类别标签）、效果句式（`data::sentence`）、数值表 `balance.json`（含默认的棋盘尺寸和总部位置 `board`，经 `data::board` 读；每张图的棋盘在局面里）、加载和交叉校验 | 加内容（只改 JSON）；句式表达不了时加一种结果或时机 |
| 规则 | `src/rules/` | 不认识任何游戏的规则件：事件总线（订阅表、按顺序分发、事件计数）、条件式的读法（游戏给 `World`）、动词执行表、“每隔多久”、容器的读写（位置空不空、放、交换）、回合制（`rules::turns`）、空间、移动、反应表的读法、见闻、承诺、睡下醒来、占地、阵营（`rules::sides`：两方是敌是友只看阵营和关系表；参战条件：眼下该不该加入战斗）、存续（`rules::lasts`：衍生物、召唤物留多久，可选地挂在任何实体上） | 几乎不改：另一个游戏也用它（`tests/minigame.rs`） |
| 游戏 | `src/mech/` | 这个游戏的状态和全部规则：经济、防守、路线、研究、一轮的结构、自动化、玩家操作；拼战斗输入（`field.rs`、`unit.rs`）；量怎么读、动词怎么执行、容器收什么；实体编号的分段（`query::TILE_BASE` 等）和存档格式名。一场战斗在 `mech/battle/`，自成一块（见下面“战斗”） | 加机制、改规则、改战斗规则 |
| 客户端 | `src/client/` | `Engine` 门面（命令、预测、视图）、文字版、wasm 绑定 | 加了要给玩家看或预测的东西 |

网页（`web/`）和评估工具（`engine/evalkit/`）在引擎外面，只通过客户端层和公开的类型用引擎。美术出图（`engine/artkit/`，见 `art/README.md`）只是放在同一个 Cargo 工作区里，和引擎互不依赖。

**引用契约**（[ref-contract.md](ref-contract.md)）：视图里凡是指向一样东西（标签、建筑、资源、队员、街区、格子……）的地方给同一种引用（种类是数据层的封闭枚举 `data::refs::RefKind`，结构是 `client::refs::Ref`）；引擎写好的句子在 JSON 出口按提及切成分段表（`<字段>_segs`），靠本地化层的 `l10n::with_refs` / `mark`，文字版和存档里的纯文字不变；词条表按“种类 + 编号”查得到每一种东西的卡。

**可复用的三块**（引擎层、`data::grammar`、规则层）里不许出现这个游戏的内容 id、资源、属性、标签名和类型，`rules/`、`data/grammar/` 只用 `data::grammar`、不用数据层的其余部分（`tests/layers.rs` 的 `reusable_layers_know_no_game`）。`engine/tests/minigame.rs` 是只用这三块（和本地化层）搭的另一个小游戏（一块菜地：自己的资源、量、事件、动词、“每隔多久”的规则、存档往返），`engine/tests/tactics.rs` 是第二个（#205，最小战棋：五乘五的图、一座桥，用空间模块算可达格和最短路，用移动模块逐格走，对岸弓手警戒桥头、射中够重就定身；没人插手时跳跃和逐步一致），`engine/tests/plots.rs`、`bridge_letter.rs`、`npc_town.rs` 是后来的几个（多格建筑联动、NPC 凭见闻行动、很多街区的 NPC）。`small_games_use_only_the_reusable_layers` 拦着它们引用游戏层和本游戏的内容。另一个游戏怎么复用见 [design-v2-decouple.md](design-v2-decouple.md)“R8 记录”。

**战斗**（#206、#296，`src/mech/battle/`）。战斗在游戏层里自成一块：它只用自己和规则层及以下（`tests/layers.rs` 的 `battle_uses_only_itself_and_lower_layers`），游戏层拼好输入交给它（`field::stage`：两边的单位、场合的句式、`Setting`）。战斗里的常数只读传进来的 `Rules`，技能、定义、反应表只查传进来的 `Book`；`battle::simulate` 用这个游戏的一份（`Rules::of_balance`、`Book::of_content`），别的规则可以拼自己的一份给 `simulate_with`。“是不是守城”不在战斗里分支：场合说在守（`defending`，条件“守城时”读它）、波间回多少（`heal_bp`）、入场建筑波间做什么（`mend`），路上的仗什么都不说。敌人按环放大、拼单位（`unit::enemy_spec`、`class_unit`）在游戏层。战斗用这个游戏的词汇（标签、动词、条件式、前后两排），所以放在游戏层；能复用的骨架在规则层：几波几回合、谁先谁后、挂在槽里的跟着携带者、一边倒光就了结、选择者，都是 `rules::turns`（见下面“回合制”），战斗实现它的 `Turns`（一波是一段，`End` 是这一波清没清光）。位置和距离不进战斗（战棋 = 移动 + 战斗，谁打得到谁由移动那边算好再拼进输入）。**逐步推进**（#206 第四步）：轮到一个单位用主动技能时由“选择者”（`rules::turns::Decide`，问的是 `battle::Ask`）定做什么，默认是各自的指令优先表（`turns::Preset`，自动战斗就是它）；被动技能和反应不问选择者，两边一样。选择者可以停下：`battle::play` 交回这一问（`Ask`：优先表会怎么选、手上付得起的技能和各自打得到的目标、己方能撤退、能不再行动）。战斗是纯函数，“接着打”就是带着已做的选择从头重放（`battle::step(input, picks)`），要存的只是这串选择（`Pick`）。`tests/golden.rs` 的 `stepping_with_the_orders_matches_the_auto_battle` 钉住：每一问都喂优先表的选择，109 场战报和自动战斗逐字节相同。以后要“只能手动用”的技能，给技能加标签让优先表跳过，不另写一套规则。游戏层的规矩（不写死内容 id、不按前缀认东西、机制层的数只许变少）也管战斗（`tests/layers.rs`、`tests/events.rs` 扫整个 `src/mech/`）。

**回合制**（#296，`src/rules/turns.rs`）。不认识任何游戏、也不只给打仗用的回合骨架：一局分几段，每段最多几轮；每轮开头游戏补点数、结算持续效果，按游戏给的先后一个个轮到，挂在别人身上的紧跟携带者（一层层往下），每做完一件事问一次“这一段了结没有”，了结了就不再轮；轮数用完也算这一段结束（没了结）；段末游戏决定接着下一段还是整局停下。游戏实现 `Turns`（`Who` 参与者句柄、`End` 一段怎么了结，都是游戏的类型）。推进是一步步的（`Session::next`，给出 `Beat`：开段、开轮、轮完一个、收轮、收段、停下、走完），局面在游戏那边、`Session` 只记位置，所以几局回合制可以挂在同一条时间线上按各自的节奏交替推进、读写同一份局面；`run` 是一口气推完。轮到谁时做什么由选择者定（`Decide<Q>`，`Q` 是游戏的一问，实现 `Question` 给出优先表的选择）：`Preset` 是自动，`Replay` 按存好的选择重放，选择者停下时整局停在这一问上。小游戏：`tests/market.rs`（集市出价和打架两套回合交替推进，卖主底价随血量往下走，挨打和出价之后都看最高价够不够底价；节奏不同结局不同；逐步 = 一口气；谈判技巧是技能类似物，主动的奉承、威吓花行动点，被动的激将花被动点，和卖主、商人的性格标签怎么碰写在一张反应表里，读法是 `rules::react`）、`tests/tactics.rs`（几回合行军：步兵走、弓手射）、`tests/bridge_letter.rs`（守卫赶狼是一局回合制）。

**棋盘**。几何分两半：引擎层的 `kernel::geom::Grid { w, h }` 只管下标和坐标互换、邻格、曼哈顿距离、相对某一格的环、标签，不知道多大、总部在哪；棋盘有多大（现在 15×15）、总部在哪一格（现在正中），是 `balance.json` 的 `board`，数据层 `data::board` 读它，并给出 `hq()`、`tiles()`、`ring()`（离总部几环）这些按这块棋盘算好的入口。每张图带自己的棋盘（#245）：局面里存一份 `Board`（`Cycle::board`，新开的随机图抄 `balance.json` 的，固定地图可以在 `maps.json` 里写自己的 `board`，下一轮沿用上一轮的）；推进、下命令、出画面、文字版这些入口先用 `GameState::here()` 进到这张图里（`data::board::within`，可以嵌套，出来还原），`data::board` 的入口读当前这张图的棋盘，不在任何一张图里时读 `balance.json` 的那块（内容载入、检查）。`maps.json` 每张图在它自己的棋盘里载入，图里写的格子标签按它换成下标；别的内容文件里的标签按 `balance.json` 的棋盘读。游戏层、客户端和评估工具经 `data::board` 取几何；新写的模块（小地图、账本、NPC）显式收 `Grid`，不用这个作用域。`tests/boards.rs` 让四张大小不同的图（15×15、21×21、9×9、15×15）在同一线程里交替推进，和单独推进逐字节相同。画面带着这张图的棋盘（`View.board`，和默认的一样时省掉），网页每拿到一个画面就按它设几何（`web/src/board.ts`），没写就用 `balance.board`；文字版的入口进图，`agent_cli` 的格子标签也按这一局的棋盘读。`tests/layers.rs` 拦着 `src/kernel/` 里出现棋盘尺寸常数。

**世界**（#257，家与远征骨架第 1 步）。`GameState` 本身那一份 `time`、`rng`、`cycle`、`events`、最近的战报是家这张大地图；另一张同时推进的大地图（第二期的远征）放在 `GameState::away`，是一个 `mech::worlds::World`。规则只认 `GameState`，推进另一张图的做法是把它换进来（`worlds::swap` / `with_away`）、照常推进、再换回去，所以所有规则原样复用。`sim::advance` 先推家、再推另一张，两张图推进时互不读写，`tests/worlds.rs` 量“同时推进 = 各自单独推进”（不论分几段推）和存读档。两张图共用的：存档版本、修订号、编号计数器 `next_id`（人、事件、战报的编号两张图之间不撞）、家的永久记录 `org`（自动化开关、自动治疗、图鉴；每张图各自一份自动化是第二期的事）、调试标记和评估钩子。试算（`GameState::scratch`）只带家这张图。**在局面副本上往前算一律从 `scratch` 开始**（试运行、预演、反击能否解除告急、自动摆放预览、许诺核对、战斗沙盘手填的人，#393）：它不带最近的战报和另一张图，测量日志开关照旧、内容清空，比整份 `clone` 快，结果相同。只有改好的副本要成为真的局面时（调试命令 `debug::debugged`）才整份复制。每张图的图内时间 = 墙钟 − 这张图的 `cycle.paused_secs`，各自暂停。

**暂停、任务和信箱**（#257、#260，骨架第 2 步，`mech::errand`）。每张图有三种推进状态 `Cycle::mode`：运行（图内时间跟墙钟走）、暂停、逐步（玩家在这张图的小地图里）。暂停和逐步时 `sim::advance` 把这段墙钟按“跳过”算（和离线封顶同一个办法，等着的倒计时一起挪）；逐步时小地图每走一步调 `errand::step`，`sim::step_map` 让这张图推进 `small_map_step_secs`（30 秒）而墙钟不动（先推到墙钟后 30 秒，再按负的跳过挪回来）。任务出发（`errand::depart`）把人和随身装备放进一个“不在家”的容器（`query::role::ASIDE`），人从花名册拿掉，家里的规则看不见他们；结束（`errand::finish`）时那个容器原样成为家信箱（`GameState::mailbox`）里的一件，带回的资源记在这一件上；领取（`Command::ClaimParcel`）才回花名册、进仓库、入账本。小地图本身怎么走、怎么打归小地图战斗（#288），它调 `step` 和 `finish`。`tests/errand.rs`。

**家**（#263，骨架第 3 步）。家是 `maps.json` 里 `home: true` 的一张固定地图（`start.json` 的 `home_map`），一直玩下去、只增不减：结束本轮、带走一人、离开这张图都拒绝（`Cycle::is_home`），也不写 `ending`。现在的家是旧教学关的 7×7 外面加一圈（9×9），编排用 `follows: "tutorial"` 照抄教学关的四章（文字也用教学关的 key），只把打下核心那一拍换成家自己的：不开结束本轮，外圈露出来。敌袭读不读库存是地图设定（`MapDef::threat_reads_stock`），编排可以用 `give.threat_reads_stock` 切一次（记在 `Cycle::threat_reads_stock`），以后解锁远征时家切到“只打产出”就走这里。价格也一样（#266）：`give.costs` 换一份占格和建筑价格（记在 `Cycle::costs`，`Cycle::map_costs` 先读它），家在打下核心那一拍换成自己的，旧四章照教学关的价格走，外圈和以后占格便宜得多、仓库装得下。`tests/home.rs`；家开局逐拍和教学关相同由 `evalkit` 的 `the_home_opening_walks_like_the_tutorial` 拦。

**任务板**（#259，骨架第 4 步，`mech::missions`）。任务是只有一张小地图的短出门，每个任务是 `missions.json` 里一条定义（`data::missions`）：什么时候上板（`when`、`after`）、难度档和几波敌人、小地图种子（写了就固定）、至多带几人几件、走几步、打赢带回的资源和救出的人。`Command::StartMission` 从板上出发（走 `errand::depart`，一次一个）。定义写了小地图（`map`，`skirmish.json`，#288 第 3 步）时，出发就在这一趟上放一个小地图局面（`Errand::skirmish`，`Site::Away` 带任务的档）：`MissionEnter` 从入口进门、`MissionWalk` 走到一格（挨着敌人就停下打，`mech::skirmish`）、`MissionLeave` 撤出，每走一步调一次 `errand::step`；所有组打掉就做成，打输或撤出只有人回来。`MissionFight` 自动走完（进第一个入口，一直走向最近的一组）。任务的几波敌人在读内容时从小地图的组抄过来（`waves`，给视图），走几步（`steps`）只是估计。没写小地图的任务仍按整趟一仗打：先走完定义的步数，再在家外面打一仗（`field::Occasion::Away`，和出征一样算，家的研究全生效）。人带着伤、救出的人和带回的资源进信箱。条件式能数出发、做成任务、领取（`count` 的 `departed`、`mission_done`、`parcel_claimed`）。家里打下外圈的裂隙口（占位）开任务板。`tests/missions.rs`。

**家地图野格的小地图清剿**（#288，`missions::sweep`）。`maps.json` 的格子可以写 `skirmish`（`skirmish.json` 的 id）：这一格的大地图敌人（`waves`）没写时从小地图的组抄过来。家地图上这样的格子看得见、还没占时，`Command::Sweep { squad, tile }` 让一支在家待命的小队进去：走 `errand::enter_squad`，人留在小队里（不放到一边、不进信箱，`Errand::squad`），家进入逐步；之后和任务共用 `MissionEnter`/`MissionWalk`/`MissionLeave`/`MissionFight`（这四个不受任务板解锁管，`Sweep` 跟着出击解锁）。所有组打掉，这一格镇守度满（能占，占不占玩家自己点）、看得见，并记一次赢过（`unlocks.won`，条件式 `{"read":"won","tile":…}` 读得到）；打输或撤出格子不变。结束时 `errand::end_in_place` 还原推进状态，伤按 `medic::commit_hp` 记回小队（倒下的从这一刻起身计时）。在里面的小队不能出击、换人、挪位置。

**血瓶**（#288，设计者 12-06）。小地图里两仗之间回血用血瓶：资源表里担 `potion` 用途的那一种（`resources.json`，没有时不写进存档）。`Command::Brew { n }` 在家用医疗资源做（每瓶 `balance.json` 的 `potion_medicine`）；`StartMission`、`Sweep` 的 `potions` 表示带几瓶进去，从家里扣，记在这一趟的小地图上（`Skirmish::potions`）；`Command::MissionHeal { op }` 喝一瓶，回固定的 `potion_heal`，不花步数，倒下的人喝不了（以后另加救人的物品）；没喝完的跟人回来（清剿直接回库存，任务算进信箱那一件）。视图里 `missions.sweeps` 列能进的格子，进去以后 `missions.on.sweep` 是这一格。`tests/sweep.rs`。

## 三样基本的东西

**实体**（`kernel::entity`）。局面里每个东西都是一张实体表里的一行：编号、定义 id、所在位置、状态。队员、候选人、小队、格子、街区、建筑、装备、条令都是。引擎层不知道它们是什么；状态的类型由游戏层给（`mech::state::State`，按接口分块：队员数据 `persona`、可出战 `fighter`、小队 `squad`、地块 `ground` 等）。

**容器**（`kernel::entity` 的 `Container`、`Place`）。实体放在容器里：小队的队列、格子的建筑槽和驻守槽、队员的装备槽、板凳、候选池、仓库、条令栏、阵营的领地。容器有形状（一袋、若干槽、按次序排），每个实体同一时刻只在一个位置。“谁在哪”只存这一份，其余都是查询（`mech::query`）。小队的队列是六个槽，两排三列，游戏层约定槽号 = 列 × 2 + 排（前排 0、后排 1），排、列、相邻、同列都由槽号换算（`mech::query` 的 `LINEUP`、`cell`、`row_column`、`touching` 和 `Cycle::row`、`column`、`adjacent`、`same_column`）。站位由玩家摆（命令 `arrange`，落在有人的格上就是换位，同一列可以前后各站一人）；职业的排（`FighterDef::row`）只是新人入队时的默认摆法：入队（`Cycle::enlist`）和换人（`set_squad`）都不挪已经在队里的人，新人站到默认排上、这一排已有的人后面的第一个空列（`query::default_slot`），没有就这一排第一个空格，再没有就另一排。能出战又能装配的人（定义上有“可出战”和“可装配”两块）可以装到别人身上（命令 `fit`，`Cycle::ride`）：在携带者的装备槽里，所在处是 `Post::Fitted`，不占阵位，板凳、驻守、自动编队的筛选都跳过它；出战时携带者带着它（`unit::fielded` 一层层收进 `UnitSpec::fitted`），出征按人记伤、回城写回它自己；卸下回板凳。战斗单位只有一个造法（`mech::unit`，按接口块分派）：有人物块的走队员那条（九项属性、特质、战术规则，加上槽里的东西），其余的只读定义的可出战块（排、基础数值、默认指令、开场标签），数值按它站的场景过属性流水线；敌人、民兵、总部守卫、守城建筑都走后一条。队列成员、驻守、出征的伤、治疗都按“带出战状态块的实体”算（`Cycle::fighter`、`fighters`、`squad_fighters`），不按花名册。能出战、有装备槽的建筑装上给“可行进”的东西（拖架）也能摆进队列（`arrange` 对不在队里的就是摆进那一格，`set_squad` 也收它；准入只看可出战块和 `cat::MOBILE`，`Cycle::marches`）：它离开格子的那一刻原位就记在它身上（`State::home`），它不在的时候那一格给它留着，盖房、调整布局都不行（`Cycle::held`）；站下来（`Cycle::stand_down`）回原位，弃了地就进库房。装备和装配的携带者是“我们的、有装备槽的实体”，卸下会让携带者待不住它站的地方就整个拒绝（`Refit::Strands`）。格子放在它所在街区的容器里（`role::ZONE`，按加入的先后排，`Cycle::district_tiles`、`district_of` 读它），不在街区里的格子放在地图容器里（`query::MAP`）；街区放在组织名下的领地容器里（`query::LAND`）。所以格子上的链是 建筑或驻守 → 格子 → 街区 → 领地 → 组织（不在街区的：格子 → 地图 → 组织）。“是不是我们的”是格子上的地块标签（`state::Marks`，名字登记在 `hooks::PLOT_MARKS`，按位存），不是它站在哪。小队本身放在组织名下的小队容器里（`query::SQUADS`），所以链是装备 → 队员 → 小队 → 组织。小队在外时，换人和摆位置都记成回来后生效（`Squad::pending`，每人带着格号，`mech::state::Spot`）。

一个东西能不能放进某个位置，只有一个判断：`Cycle::fits`。它看容器的用途和这个实体的**定义**带不带对应的接口块（比如队列要“可出战、上场”，建筑槽要“可放置到建筑槽”）。放（`place`）和换位置（`swap`）都走它。所以一个同时声明可出战和可放置的定义，不用改任何规则就能进小队也能进建筑槽（`tests/probe.rs`）。

**标签和反应表**（`tags.json`、`reactions.json`，设计见 [design-v2-one-vocabulary.md](design-v2-one-vocabulary.md)）。全游戏一套标签（`data::Tag` 是 `tags.json` 里的行号），每条带“族”：状态类（会叠层、会被反应用掉，战斗里挂在单位身上，按层数存在 `data::Stacks`）和归属类（出身，不会被用掉：建筑的类别 `FacilityDef::tags`，地块曾经的用途留在地块实体的 `tags` 上）。两个标签碰上会怎样只写在反应表里，每行一个场合：`target` 同一目标身上（战斗，句式，`mech/battle/listen.rs` 在标签落下时执行）、`tile` 同格、`adjacent` 相邻、`stacked` 叠到门槛（后三种是常驻的修正，`mech/reactions.rs` 读）。带 `dormant` 的行默认不开，固定地图在 `maps.json` 的 `reactions` 里点名打开。表里的数可以写成 `{"balance": "<名字>"}`，读表时换成 `balance.json` 里的数。

**句式**（`data::sentence`）。所有效果是同一种句子：**什么时候**（`when`）、**条件**（`if`，通用的条件式，见下）、**对谁**（`who`）、**做什么**（`do`，一串动词，见下）、**代价**（`cost`）。技能是一条句式加卡面信息；特质、装备、条令的 `effects` 是句式列表；反应表（`reactions.json`）每行写明场合（`at`）：战斗里的行（同一目标身上）是一条“这两个标签碰上时”的句式，城市里的行（同格、相邻、叠到门槛）是“碰上了这一边得到什么”或“那一边给这一边几层”，见下面“标签和反应表”；设施和街区政策守城时给的东西写在 `defence` 句式里（进战斗输入的 `scene`，像单位身上的句式一样听事件）；战术规则读进来是“指令”（条件 + 用哪个技能 + 打谁）。内容文件里直接这样写：

```json
{"when": "tag_consumed", "if": {"event": {"tag": "shock"}}, "who": "event", "do": [{"verb": "convert", "to": "mark", "n": 1}]}
```

JSON 里写了没有的时机、条件或动词，或者动词的参数多了、少了、搭配不对，加载时就报错。

**动词**（`data::verb`，R6）。`do` 里每一步是一个动词加参数，`{"verb": "add", "q": "stacks", "tag": "shock", "n": 2}`。登记表一行的格式（`VerbSpec`）、动词要满足的接口（`grammar::Verb`）在数据层的通用部分，按下标执行在规则层 `rules::verb`；这个游戏的动词是 `Outcome`，登记表 `data::verb::VERBS` 分两半：通用动词（`add` 给一个量加减，量是条件式的量 `Qty`；`set`、`convert`、`hurt`、`heal`、`emit`、`transfer`（把主对象身上的标签层数移走或复制给同一方的别人：多少、挑谁、满了的跳不跳、放不下的再溢还是丢；溢出条令经对手给每个敌人一句“我身上的标签加过了上限时（`tag_overflow`），把放不下的移给同一方这个标签最少、还没满的人”（给出的“对手，再向下一层”，`attrs::hand_to_foes`）），常驻的 `modify` 修正和 `switch` 开关）和游戏层登记的（`damage` 走命中防御的一击、`guard`、`extra_action`、`spread`、`amplify`、`leave`、`swap`）。战斗里的执行都在 `mech/battle/verbs.rs`：按动词的下标取执行函数（`RUN`），对象按 `to` 从持有者、主对象、事件的起因统一算（`Battle::whom`），日志措辞随场合（主动技能、反应、反应表、入场……）；一步在哪些场合做事收在一张表里（`acts` 和几张 `…_TO`），表外的组合什么也不做，测试 `every_battle_step_acts_where_it_runs` 查内容里没有这样的步（#215）；常驻的修正和开关不执行，由用到它的规则读。清单和每种旧结果改成了什么见 [design-v2-decouple.md](design-v2-decouple.md)“R6 记录”。

**读写足迹**（#215 算子化）。句式的每一步、每个条件都按参数登记它读哪些量、写哪些量：格式和合并、比较在数据层的通用部分 `data::grammar::footprint`（`Footprint`、`Touches`、`Overlap`），这个游戏的登记在 `data::footprint`（量是条件式的量，标签层数按标签细分，外加属性 `Stat`、行动次序 `Turn`）。用处是按依赖唤醒（一个量变了只叫醒读它的句式）和判断两条句式的先后会不会影响结果（`clashes`）。登记得对不对由 `mech::battle::audit_footprints` 核对：开着时每一步执行前后比一遍玩法状态，写了没登记的量就报出来；`tests/golden.rs`、`tests/everything.rs` 开着它跑，核对只看不改。加动词时在 `data::footprint` 登记它的足迹。`cargo run --profile fast --example footprints` 列出战斗句式的足迹和每个时机里先后有关的句式对。

**经济数复用**（#215 第 3 步）。`economy::calc` 只读局面里的一小部分：地图、每格的标签、地形、有没有控制度、地块、裂隙档位、所在街区和在用的建筑（等级、钉子），每个街区，驻守者的特质和装备。`economy::reads` 把这个读集原样写成字节，和最近两次的读集逐字节相同就直接给出上次的结果（不是摘要，不会撞）。伤势、在路上的小队、资源、控制度的多少这些一直在变、经济数又不读的东西不在读集里，复用才有得省（一局评估里约八成的调用是重算上一次）。读集漏没漏由 `economy::verify_memo` 核对：打开后每次复用都重算一遍对照，不同就报错；`eval golden`、`eval tutorial --check` 和 `tests/invariants.rs` 开着它跑。改 `economy::work_out`（或它调用的反应表、建筑升级）让它多读了什么，要同时补进 `reads`。

**条件式**（R5；写法在数据层的通用部分 `data::grammar::cond`，这个游戏的量在 `data::condition`）。句式的条件、解锁、部门、固定地图的编排和结局、新手任务、特别队员的出现都写成同一种条件式：`"always"`/`"never"`，组合 `all`/`any`/`not`，读一个量（`{"read": "tiles_owned", "at_least": 4}`，量的清单是 `data::condition::Qty`），某种事件这一轮发生过几次（`{"count": "dispatched", "at_least": 5}`，由事件总线记），眼前这件事（战斗里：`{"event": {"tag": "shock"}}`）。地图上的量在 `mech/measure.rs` 读（经规则层的 `rules::cond`），战斗里的在 `mech/battle/effects.rs` 读；句式的条件读入时翻一次，认得出的写法走战斗里的快速路径（`sentence::Check`）。写法和量的清单见 [unlocks.md](unlocks.md)“条件”和 [design-v2-decouple.md](design-v2-decouple.md)“R5 记录”。

## 各层的边界

**引擎层**只提供游戏层要接的口子：

- `kernel::clock::Timeline`：时钟问“下一件事什么时候发生”“这一刻有没有事”“这一刻发生什么”，循环本身（`clock::advance`）不变。离线一次跳过和在线逐秒推进走同一条路径。游戏层在 `mech/sim.rs` 里为 `GameState` 实现它：实现只是对登记表 `mech::registry::BEATS` 的折叠，同一瞬间各系统的先后就是那张表的顺序（小游戏在 `tests/minigame.rs` 里为自己的局面实现）。
- `mech::ledger`：资源余额只在账本里读写（#273 第 2.4 节，#275）。余额按每小时速率连续累积，只在写入（入账、扣款、记速率）时结账，到仓库上限停住、余数清零，所以多久结一次结果都一样。速率在每一刻末尾和每次推进开头按经济重记（`registry::RATE`）；自动化订阅“余额 ≥ X”，时钟按速率停在刚够的那一秒（`registry::SYNC`）。同一刻分三个阶段：结账和到货、交易（自动化）、发布（`registry::PUBLISH`）。
- `kernel::save::Saved`：存档信封（格式、版本、修订号、校验和）不管状态里装什么，游戏层为 `GameState` 实现它，版本号是 `mech::state::SAVE_VERSION`。
- `kernel::entity`：上面说的实体表和容器。

引擎层可以用本地化层的 `t!`，因为存档读不了要给玩家报错。

**数据层**定义“有什么”，游戏层决定“怎么算”（不认识游戏的那部分算法在规则层）。内容 JSON 只放 id、数字和句式，文字放 `locales/`，图标按 id 引用。职业、敌人、设施、装备、条令、政策和守军读入时各转一份 `EntityDef`，进一张按 id 查的表（`Content::defs`）。队员的职业、敌人和守军是同一种角色，写在一个文件 `characters.json` 里、同一个格式 `CharDef`（#378）：带招募规则（`side`）的是职业，带出现规则（`terrain`、`rings`）的是敌人，带守军来处（`backing`）的是守军，三样都不带的是 NPC（`Content::npcs`，类别标签 `npc`，比如营救任务里被关的人；写了 `recruit_as` 的救出来按那个职业进家），进表走同一个 `defs::of_char`。每个角色都有角色块（`defs::CharBlock`：定义里写的固定属性 `stats`、固定特质 `fixed_traits`）和一个装备槽；没有人物块的角色（敌人、守军、以后的 NPC）按角色块过属性管线的第 2、3 步（`mech::attrs`），带战斗效果的特质照样带进战斗（`mech::unit::of_def`），什么都没写的和以前一样。角色标签（`labels`）是 `tags.json` 里写了 `of`（职业、性格、爱好、行为、阵营）的归属类标签；敌友只看阵营标签和 `world.json` 的阵营关系表（`mech::sides`，读法在 `rules::sides`），不看是哪一种角色。参战条件（`join`：`hostile_near` 见到敌对就上、`in_party` 跟着小队打、`attacked` 挨打才还手、`never` 不参战；挨了打除了 `never` 都会还手）写在角色上，不写看性格标签带的（`tags.json` 的 `join`，只有性格标签能写），再没有按角色默认（队员 `in_party`，敌人和守军 `hostile_near`，NPC `attacked`），读入时定好放进角色块，游戏层用 `mech::sides::joins` 读；自动战斗只问它，回合里怎么打照旧。一份定义由这些部分组成，有哪块就能做哪件事：

| 部分 | 意思 |
|---|---|
| 类别标签 `tags` | 它算哪一类（队员、敌人、设施、住宅、民兵……），也可以是内容自己起的。“可行进” `mobile`：小队的队列和格子的驻守槽只收有可出战块、并且自己的或从下面传上来的标签里有它的（队员自带） |
| 可出战 `fighter` | 排、基础数值、默认指令、开场标签。上场还是只支援不写在这里：由拼战场的一方按它从哪个容器来定（队列、驻守槽上场，守城范围里的建筑支援）。只支援的不挨打；建筑的 `fixture` 里有主动技能（不是只会接话的反应技）就有 1 点行动、速度 0，每回合最后出手一次，否则从不轮到（2026-12-05，#160）。局面里能出战的实体都带出战状态（伤、倒下），建筑也一样 |
| 可放置 `placeable` | 能放进哪种槽 |
| 可装配 `fitting` | 能装进别人的装备槽（收不收由携带者的槽声明定）。不装时待在哪（库房、条令栏）由那些容器按类别标签认 |
| 转换 `converter` | 岗位、产出、消耗 |
| 槽位 `slots` | 它自己带的槽，每条声明种类（主动技、反应技、装备）、几个、收什么（技能，或带“可装配”块的东西）、默认内容。技能就在技能槽里，按槽的先后展开是内容里写的技能顺序；装备槽按声明的个数开成携带者名下的容器（`mech/query.rs` 的 `Cycle::equip`），准入看携带者的声明（`gear_fits`）。一个东西能用哪些技能只问 `mech::attrs::skills_of`：自己的技能槽，加上装进来的每样东西的技能槽，同名只算一次 |
| 计分 `scoring` 等 | 算威胁时怎么计 |
| 效果 `effects` | 它自己的句式（对自己生效；不传给别人，要传就写进给出） |
| 给出 `gives` | 它让别的东西也带上什么（类别标签、几层状态标签、无消耗不带条件的被动）、往哪传（向上几层或到头；向下几层或到头，可从往上几层起、限槽的种类、限类别标签、限能上场的；同层，可限挨着、同列；对手：开打时对面的队列再向下一层给每个敌人，来源管得着的是它所在容器的主人名下打的每一场；空间只定了数据的样子）。没写就不传。按链现算在 `mech::carry`（收到的不再转传、路过的每层都得到、同一条被动几处给来只算一次、准入只看自己的和下面传上来的）；“向下到头”的条目由 `Content::gives_all_the_way_down` 单列 |

**规则层**（`src/rules/`，R8）里的文件，不认识任何游戏：

| 文件 | 管什么 |
|---|---|
| `rules/bus.rs` | 事件总线：订阅表（`Subs`，按事件种类分好的下标）、按听众的顺序分发（`Hall` 接口和 `heard`）、这一轮的事件计数（`Counts`、`count`） |
| `rules/cond.rs` | 条件式在局面上怎么读：游戏实现 `World`（量怎么读、事件计数在哪），这里组合、比较、算进度 |
| `rules/verb.rs` | 动词的执行表：按登记表的下标取执行函数（`perform`），执行表和登记表对得上（`mismatches`） |
| `rules/sched.rs` | 日程（重构第 3 步合一）：按（时刻、先后）排的一件件事（`Schedule`：放进去、取出到某刻为止最早的、整批拿走和原样放回、作废靠事里带的代数）；“每隔多久”的格子：下一刻（`next_after`）、这一刻是不是（`due`）、睡着期间错过了几次（`missed`）。哪些定义放在局面上（`placed`）在 `rules/place.rs` |
| `rules/place.rs` | 实体和容器：位置空不空（`free`）、能不能放（`fits`，容器收什么由游戏给）、放、交换；容器链的遍历（`up` 沿“所在容器的主人”往上，`down` 由游戏给“谁名下有哪些容器”往下） |
| `rules/space/` | 空间（#203）：游戏给一张图（`Graph`：几个点、挨着谁、走进一个点花多少，走不进是 `None`），这里找花得最少的路（`shortest`）、预算内能到的点（`reach`）和一层层往外找到第一个满足条件的点（`breadth`：朝最近的某种格子走一步、隔着墙走过来要几步）。花费一样时下标小的先定，同一张图永远找出同一条路。`components` 给连通分量。**可选的扩展件**（各在自己的文件里，互不依赖，游戏要哪样拿哪样）：`floor` 现成的方格图（四/八方向，斜走不切墙角）；`sight` 视线和视野（两头对称；每格挡不挡由游戏给，高度可选：站高处越过矮墙）；`shape` 范围形状（一格、以瞄点为心、以自己为心、一圈、穿透直线、扇形）；`zones` 站位（谁在哪格按列存、这一格上有谁、一格站几人、附近有谁分区查，没登记格子的沿容器链用主人的格子 `cell_up`）。传播（声音、光穿门）就是“墙进不去”的方格图上 `reach`。距离尺 `Metric`（曼哈顿、切比雪夫）、八方向邻格、两头对称的直线在引擎层 `kernel::geom` |
| `rules/lots.rs` | 占地（#244）：方格图上的多格建筑，不旋转的正方形加一个门（`Lot`）。`Lots` 回答放不放得下（出界、重叠、门不在外面一圈上）、边挨着边的每一对（每对一次）、从外边缘量起直线几格之内的（曼哈顿或切比雪夫）、从外面一圈走到对方外面一圈花多少（按游戏给的 `Graph`）。具体加多少在内容层；`engine/tests/plots.rs` 是用它搭的小游戏，其中“大宅挨着井”的联动用反应表的写法（`Meet`）和读法（`rules::react`）写，碰面由 `Lots::next_to` 给（#244 的一般化验证）。`ring` 按顺时针给外面一圈、`reach` 给从外边缘到一格隔几格：界城的相邻联动和范围光环问它们（建筑现在都是一格大的地，`Lot::cell`，结果和格子的邻格、两格距离一样） |
| `rules/react.rs` | 反应表的读法（#207）：一张表、一种读法。游戏给一个场合（`Scene`：这个场合的行、对这一边开没开、这一边和谁碰面、这一行成不成立），`read` 按行的先后读，一行只取第一个成立的（`Count::First`，同一种联动在一座上不叠加）或每份各算（`Count::Every`）；`scene` 用四个函数拼一个场合；限次的账是 `Uses`。战斗里“同一目标身上”（出手的人和这个目标，`battle::listen::OnTarget`）和城市里的同格、相邻、路过、守城都走它；两边标签怎么碰上的写法在 `data/grammar/meet.rs`。句式的壳（时机、条件、对谁、做什么、代价五段，每段的类型由游戏给）在 `data/grammar/sentence.rs`，本游戏的 `data::sentence::Sentence` 和菜地小游戏的规则都是它 |
| `rules/walk.rs` | 移动（#204）：逐步走（`Walker::enter` 走进一个点，可以叫停，是参照答案）和一口气算完（`Leap`：只在游戏声明“这一路没人插手”时用），`advance` 按声明挑一种，`leap_agrees` 核对两者结果一样。界城的一趟是 `routes::TripWalk`：出发时对着当前局面逐格走完（界城没有半路改一趟的规则，所以等于跳跃） |
| `rules/lore.rs` | 见闻（#210）：谁知道了什么、从谁那里、几点、看见还是听说（`Lore`）。一件事只记最早知道的那一次，因果链因此只有一个来源；碰面交换（`share`）返回谁新知道了什么，游戏据此叫醒他；每人条数有上限，满了丢最早的并计数（#246）。谁看得见、谁挨着谁问空间的站位件 `rules::space::zones`。事实是游戏的类型 |
| `rules/actor.rs` | 角色（重构第 4 步）：会自己过日子的人（队员、镇民、敌人一样）。`Cast` 是站位（`space::zones`，可选：`Cast::unplaced` 不带图，给卡牌这类没有地图的游戏）、见闻（`lore`）、承诺（`agenda`）三列对齐的角色表；游戏实现 `Life`（这件事说不说、新知道时记什么、优先表怎么挑、接下时做什么），圈上三步 `see`（看见）、`meet`（碰面互相说，返回被叫醒的）、`rethink`（挑事，只有更急的能打断）。每刻过一遍（`bridge_letter`）或按日程叫醒（`npc_town`）都行；参战条件 `sides::joins` 在优先表里当一行用。小地图（`mech::skirmish`）的各组就是一张 `Cast`：见闻、碰面、每回合按 `motives.json` 挑事都走这里，追小队那一行读领头的人的参战条件 |
| `rules/reveal.rs` | 翻面：标签谁看得出来。朝上的明标签谁都看得出、暗的要知道来历；盖着的只露盖面上的，认得它的人照朝上读（`Face`、游戏实现 `Sight`）。盖牌、没鉴定的道具、伪装、暗藏的通缉同一种写法；小地图里每人一列 `Folk::face`，镇上的暗标签（`town.json` 的 `hidden`）走它 |
| `rules/agenda.rs` | 承诺和行动优先表（#210）：NPC 手上只有一件承诺（`Agenda`，一人一格），闲下来或被叫醒时按优先表挑一行（`pick`，就是 `react::read(.., Count::First)`）；手上有事时只有更急的行（`Urgent`）能打断。`engine/tests/bridge_letter.rs`（断桥送信，改一个事实重放看因果链）和 `engine/tests/npc_town.rs`（很多街区：安静下来、按活跃量计费）是用它和 `lore` 搭的小游戏 |
| `rules/contest.rs` | 回合小局的零件（重构第 9b 步）：点数 `Points`（现在几点、补满几点，每轮补满，可暂时超上限）和限次 `Limit`（一段时间里每样能用几次）。战斗的行动点、被动点和 `tests/market.rs` 的出价、激将、一局一次的谈判技能共用。可选两件：`Pools`（按名字的一组点数，每种自己的补法：补满、每轮加几、不补；一次付几种，全付或不付）和 `Chain`（连锁：各方轮流响应加环，都不响应了再结算，每结算一环前还能响应；结算顺序 `Resolve` 可选后加先结算、先加先结算或游戏排），给卡牌这类游戏，战斗和集市先不改用 |
| `rules/turns.rs` | 回合制（#296）：几段几轮、按游戏给的先后轮到、挂着的跟着携带者、了结了就不再轮（`Turns`）；一步步推进（`Session`），几局可以交替推进同一份局面；选择者 `Decide`、`Preset`、`Replay`。战斗、`tests/market.rs`、`tactics.rs`、`bridge_letter.rs` 用它 |
| `rules/dormant.rs` | 睡下和醒来（#210 第六步）：没人在玩的一块（街区、小地图）收成摘要放着（`Dormant`，按编号排），睡着时不进日程、不进感知；醒来时游戏取回摘要，按摘要规则补上睡着的那段（`missed`：“每隔多久”的事错过了几次、下一次在哪）。`engine/tests/npc_town.rs` 钉住：睡下再醒来、中间没事，局面逐字节不变；睡十小时醒来件数照算；睡下九成活跃街区，耗时和只剩一成活跃时一样 |

**游戏层**（`src/mech/`）里和这三样东西直接有关的文件：

| 文件 | 管什么 |
|---|---|
| `mech/query.rs` | 局面的读写入口：谁在哪、`fits` / `place` / `swap`（每种容器收什么写在这里，位置空不空走 `rules::place`）、小队和格子的各种查询 |
| `mech/attrs.rs` | 属性流水线：定义 → 自身状态 → 自身效果 → 装着的东西给的 → 场合 → 从上面给的（条令）→ 军械，按固定顺序算出一个单位的数值；`hand_down` 在拼好的战斗输入上把从上面给的（`mech::carry`）发给我方每个单位：数值进流水线，其余作为句式带来源抄进 `UnitSpec`（战斗不读实体表） |
| `mech/field.rs` | 战场：把我方队列、对面队列和场合（进攻一格，或守一格）拼成一场战斗的输入；在当前局面上打一场敌袭是 `field::surge`，别的预测在 `mech/preview.rs` |
| `mech/battle/mod.rs` | 战斗的调度：实现 `rules::turns::Turns`（一波一段：开波、每回合补点数和持续伤害、按指令选技能和目标、日志。槽里带来的单位（`UnitSpec::fitted`）入场时摊进同一张单位表，记着携带者：没有自己的回合（携带者的行动循环之后按槽的顺序各跑一遍，花自己的点数）、不在场上（选不到、不算“全体队员”）、在场能反应，自己归零或携带者倒下就停；单位带着定义的类别标签，条件读得到。对象词和给出的“往哪传”同一套（`Toward`：同层、向上、向下、这一方全体），`Battle::toward` 解释它 |
| `mech/battle/effects.rs` | 战斗里的规则：命中和伤害的算法、标签的挂和消耗、反应、跳动；在事情发生的地方发事件、建执行的场合 |
| `mech/battle/verbs.rs` | 动词在战斗里的执行（`battle.rs` 的子模块）：每个动词一个函数，填在执行表 `RUN` 里（按下标取走 `rules::verb`） |
| `mech/bus.rs` | 地图上的事件（时钟、队员的经历、玩家做的事）分发给“每隔多久”的句式、经历计数和事件计数 |
| `mech/battle/listen.rs` | 战斗里的事件分发（`battle.rs` 的子模块）：`Battle` 实现 `rules::bus::Hall`，谁算这一方在场的、反应技能谁出手、反应表、场合的句式 |
| `mech/reactions.rs` | 反应表在城市里的读法：同格（建筑和地块）、相邻（建筑和邻居）、叠到门槛（街区里一个标签的层数）三种场合的行，算产出、信任、民兵的地方来问 |
| `mech/timed.rs` | “每隔多久”的句式在地图上做什么（交换位置）；时刻由 `rules::sched` 算 |
| `mech/measure.rs` | 地图上的量：这个游戏的每个量怎么读（`read`），为 `GameState` 实现 `rules::cond::World` |

战斗是纯函数：同样的输入给出同样的报告和日志。

**本地化层**最底层，只按 key 查文字，不认识游戏。内容加载时会把语言锁住（`l10n::freeze`）：内容名字按当时的语言填进去，之后不能再换。

## 加一个新内容（特质、装备、条令、技能、敌人、设施……）

效果用现有的句式词汇就能写出来时，只动数据层和本地化层：

1. 在 `engine/content/<类别>.json` 里加一项：id、数字、句式、图标 id。
2. 在 `locales/<语言>/content.json` 里加它的名字和说明。
3. 图标：用已有的，或按 `icons/README.md` 新画一个。
4. 战斗内容（特质、装备、条令）测价：`cargo run --profile fast --example eval -- price --bless`，把 `engine/eval/prices.json` 一起提交（评估冻结期间不用做，#390；检查价格的测试已在 #389 去掉）。
5. `cargo test`：内容交叉校验、文字齐全、价格齐全。

不用改任何 Rust 代码。

## 句式表达不了的时候

先想能不能用现有的时机、条件、结果拼出来。确实不行，再加词汇：

1. 数据层：先试着用通用动词（`add` 改一个量、`modify` 修正、`switch` 开关……）写；不行再在 `data::verb` 加一个动词（`Outcome` 加一个变体、`VERBS` 加一行，`problems` 写参数的规矩），或在修正 `Modifier`、开关 `Switch` 加一种；时机 `When`、对象 `Who` 在 `data::sentence`。加变体时，写清楚字段的单位（数值用整数，百分比用万分比）。条件先试着用条件式拼；要读一个新的数，在量的登记表 `data::condition::Qty` 加一项，在读它的地方（战斗里 `mech/battle/effects.rs` 的 `measure`，地图上 `mech/measure.rs`）写怎么读。这些都是这个游戏的词汇，`data::grammar` 和 `rules/` 不用改。
2. 游戏层：新动词在 `mech/battle/verbs.rs` 写执行函数、填进 `RUN` 的同一个下标（测试拦着漏填）；定时的在 `mech/timed.rs`；修正和地图上的开关在用到它的规则里读（`sentence::modified`、`operative::has_map_effect`）。新的时机是一种事件：`data::event::EventKind` 加一种、`When::event` 接上，在事情发生的地方发它（`Event::new(EventKind::…)`，战斗里交给 `listen.rs` 分发，地图上交给 `bus::emit`），再把发出点登记到 `tests/events.rs` 的 `EMITTERS`（没有发出点的种类测试不过）。
3. 再按上一节加内容。

新的结果不要认具体的内容 id，也不要认“这是队员还是建筑”：要区分就给定义加接口块或类别标签。

## 机制层内部的分组

游戏层（`src/mech/`）的文件分成 11 组，从下往上；**一个文件只能引用同组或更低组的文件**（组内不限）。`engine/tests/decouple.rs` 的 `GROUPS` 是这张表的正本，`mech_groups_only_reach_down` 拦往上引用，`every_mech_file_is_in_a_group` 拦没归组的新文件。来历和每组为什么排在这里见 [design-v2-decouple.md](design-v2-decouple.md)“分组”。

| # | 组 | 文件 | 放什么 |
|---|---|---|---|
| 0 | 局面 | `state` `query` `pace` `report` `intent` `wiring` | 存档里的全部类型、读写入口、这一局的节奏、战报类型、命令 `Command`、登记用的类型（`ActResult`、`Frame`、`Beat`、`Rule`、`CommandFn`） |
| 1 | 游戏件 | `attrs` `battle` `effects` `operative` `armory` `cost` `pressure` `score` `world` `reactions` `mapgen` `timed` `stash` `bus` `listen` `verbs` | 不认识任何“系统”的规则件：属性、战斗、队员、价格、难度、领地查询、计分、地图生成、每隔多久、装备、事件分发、动词 |
| 2 | 城市 | `economy` `layout` `zoning` | 经营：居民、岗位、产出、政策、建筑摆放和升级、街区 |
| 3 | 战斗支撑 | `medic` `doctrine` `routine` | 血量和医疗、条令、本局套路（只读） |
| 4 | 战场 | `field` `defense` | 一场战斗的输入怎么拼、守城和敌袭 |
| 5 | 出征 | `routes` | 出击—返回的路线：锚点补路、闭合、多队互斥、在家等、出发和回城 |
| 6 | 进度 | `measure` `unlocks` `tasks` `script` `specials` | 地图上的量、解锁、新手任务、固定地图的编排、特别队员 |
| 7 | 操作 | `territory` `roster` `squads` | 跨系统的玩家操作：领地、人员、小队 |
| 8 | 预测 | `preview` `impact` | 在局面副本上试一遍：出击预测（补好的路、每格结果、闭合、锁格、整圈连算）、占格以后、守军候选、研究候选的影响 |
| 9 | 编排 | `sim` `commands` `registry` `outlook` | 开局和换轮、时钟、命令分发、登记表、试运行 |
| 10 | 调试 | `scene` `sandbox` `debug` `promise` | 场景搭局面、调试命令、战斗沙盘、照着打一遍核对提示和场景许诺的结果 |

**登记表**（`mech/registry.rs`）：系统把自己的东西登记在按顺序写好的 `const` 数组里，不往 `sim.rs`、`commands.rs` 的中心分支里加分支。不用 trait 对象、链接期收集或 `HashMap`，顺序就是写出来的顺序。

| 表 | 一行是什么 | 顺序 |
|---|---|---|
| `COMMANDS` | 一个系统的 `command(state, cmd) -> Option<ActResult>`：只认自己的命令，别的返回 `None` 且不碰局面 | 无关：每条命令恰好一个系统接（`tests/registry.rs` 查） |
| `AFTER_COMMAND` | 命令被接受以后要做的事（解锁、编排） | 表的顺序 |
| `BEATS` | 一个定时步骤 `Beat`：`next`（严格晚于 `t` 的下一次）、`due`（这一刻有没有它的事）、`step`（这一刻做什么），各自照写不互相推。`pause` 平移离线暂停期间仍待触发的截止时间 | 同一瞬间的先后；改了要同时改 `tests/registry.rs` 里的单子 |
| `RULES` | 一条自动化：`data::hooks` 里的名字、`wake`（它现在等什么：不用醒 / 每一刻 / 订阅“余额 ≥ X”，#273 第 2.5 节）和 `fn(&mut GameState)`；开着、醒了的在同一刻的交易阶段跑 | 表的顺序（优先级）；同样有单子；`tests/registry.rs` 查没醒的跑了也不改局面 |

固定地图的离线时间超过补算上限后，超出的每一秒都计入暂停时间。世界时间继续走，周期步骤用扣除累计暂停时间后的时钟定相位。
绝对截止时间由所属步骤的 `pause` 平移。预报与界面仍以世界时间标注下一次事件。没有暂停过的存档省略
累计秒数。存档结构因此变了，`SAVE_VERSION` 加了一，之前的存档会被拒绝。

## 加一个新机制

1. 在合适的组里新开一个文件（`mech/<机制>.rs`，组见上一节），在 `tests/decouple.rs` 的 `GROUPS` 里归组。它只能用同组或更低组的东西；要用更高组的，说明东西放错了组或者该登记。要存的东西优先做成实体和容器（新的容器用途加在 `mech::query::role`，`fits` 里写清它收什么）；确实不是“某个东西在某处”的，再加进 `mech/state.rs`。存档结构变了就把 `SAVE_VERSION` 加一（快速迭代期不写迁移）。
2. 有定时发生的事：能写成“每隔多久”的句式就写成句式；否则在自己文件里写一个 `Beat`（`mech::wiring`），在 `registry::BEATS` 里按“同一瞬间它该排在谁后面”插一行，同时改 `tests/registry.rs` 里那份顺序单子。有未结截止时间的步骤在自己的 `pause` 里平移这些时间。`sim.rs` 和时钟循环不用改。
3. 有玩家操作：在 `mech/intent.rs` 的 `Command` 加一项（对外协议，集中在一处），在 `Command::system` 里归到一个命令组，并在 `content/unlocks.json` 里由某个解锁管着（见 [unlocks.md](unlocks.md)，不归类编译不过）；规则写在自己文件的 `command()` 里，在 `registry::COMMANDS` 加一行。`commands::apply` 不用改。
4. 有自动化（自动规则）：写一个 `fn(&mut GameState)` 和它的 `wake`（读余额的用 `Wake::Covers` 订阅它要付的钱，标签层的前提不成立时 `Wake::Never`；不读余额的 `Wake::Always`），名字登记在 `data::hooks`，在 `registry::RULES` 加一行。
5. 要预测的：写在 `mech/preview.rs`（或自己文件里一个纯函数），客户端只调它、翻成文字。
6. 有可调的数：放进 `content/balance.json`；有新的定义：放进 `content/` 和数据层。
7. 客户端：视图（`client/view.rs`）、取数（`client/api.rs`）、文字版（`client/textui.rs`，新命令不接上编译不过）、网页。视图里加了字段，网页的 `web/src/types.ts` 也要声明：`tests/web_types.rs` 拿每个调试场景的视图从 `View` 顺着 TS 声明往下对，引擎送出、网页没声明的字段会让它失败（只查这一个方向；场景里没出现过的字段查不到）。
8. 评估：按 `docs/balance-eval.md`“新系统怎么接入”补指标、机器人规则、合格区间和模型系数；新事件 key 在 `engine/eval/payoff_classes.json` 归类。

## 没有特例

游戏层不为某一种东西单独开路。`engine/tests/layers.rs` 扫游戏层的源码，拦这几种写法：

- 直接写内容 id 的字面量（要点名的登记在 `data::hooks`）。
- 按 key 的前缀认身份（`starts_with("op:")` 之类）。
- 拿定义 id 和某个名字比来判断“这是什么”（要问定义有没有某个接口块、带不带某个类别标签）。
- 单位上的 `fixture` 开关（只支援不上场由拼战场的一方按它从哪个容器来定）。
- 长度写死成标签个数的数组（按标签存的数用 `data::Stacks`）。

`engine/tests/everything.rs` 再从运行上查一遍：内容里每个声明可出战的定义都拉出来打几场（放在我方、放在对面、自己打自己），每个声明可放置的都盖到格子上再让游戏往下走，不许崩。两个探针（`tests/probe.rs`、`tests/probe_b.rs`）用测试专用的叠加内容验证“规则里没点名的新东西照样能用”。

## 钩子：代码按名字认的内容

少数内容 id 背后有专门的代码，比如自动化 `auto_claim` 是一段代码、住宅是代码造的定义。这类 id 集中登记在 `data::hooks`（`src/data/hooks.rs`），每一项旁边写了为什么留着；游戏层只通过那里引用它们。改名或删掉这些内容时，校验会报出哪段代码还在用它。能用数据说清的不算钩子：谁是民兵看职业的 `defends`，守军的强度从哪来看定义的 `backing`，什么算住宅看类别标签，诊所的反击加成看设施的 `medical`。开局配置（开局的队员、研究起点、兜底职业、教学地图、解锁档案、没人驻守时的守军）是数据，写在 `content/start.json`，游戏层通过 `data::start::start()` 拿，读内容时校验这些 id 都存在。
