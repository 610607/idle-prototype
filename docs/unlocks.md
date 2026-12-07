# 解锁登记表

> **2026-12-05 结构已改（#276）**：设计改成家、远征、任务三类图（[三类图的玩法](https://claude.ai/artifact/Trm1rwqZgaZp8hKqfnRpQd)，M9 #257–#269），旧的结束本轮、轮回、跨局成长先取消。本文写的是**现在代码里的行为**，代码仍有结束本轮和轮回，这些段落在 M9 改代码时随代码改写，在那之前照旧有效。

阶段 3（已删，见提交 59d3de8（标签 archive/w49）） 的 S3。游戏里的每个系统挂在一个解锁 id 上：没解锁时它的命令被拒绝，局面数据里没有它的块，文字版菜单和网页都不显示它。随机地图的局开局全部解锁，所以正式局的行为、局面数据和存档都和没有这套机制时逐字节相同。

## 文件

`engine/content/unlocks.json`，数据层的类型在 `src/data/unlocks.rs`，名字和说明在 `locales/<语言>/content.json`（`unlock.<id>.name`、`unlock.<id>.hint`，各一句话，不写数字）。

```json
{
  "id": "hire",
  "gates": ["hire", "squad"],
  "facilities": [],
  "rules": [],
  "when": { "read": "owned_former", "id": "housing", "at_least": 1 },
  "after": "build"
}
```

| 字段 | 意思 |
|---|---|
| `id` | 解锁 id。也是内容 id：机制层不许写死，要按名字认就登记到 `data/hooks.rs` |
| `gates` | 它开放的命令组和局面数据块（`data::unlocks::System`，封闭的枚举）。每个命令组正好由一个解锁管，校验会拦 |
| `facilities` | 它开放的建筑：设施 id，或 `housing`（住房）。建一座没开放的建筑被拒绝，局面数据的建筑清单里也没有它。每种建筑最多在一个解锁里；不归任何解锁的写进文件顶层的 `ungated_facilities` |
| `rules` | 它开放的自动化 id。每条自动化正好在一个解锁里 |
| `when` | 开放条件，见下 |
| `after` | 排在哪个解锁之后：那个开了才检查这一条。必须是表里更靠前的一条 |

### 条件（条件式）

R5 起开放条件是通用的条件式（`data::condition`，见 [design-v2-decouple.md](design-v2-decouple.md)“R5 记录”）：部门、固定地图的编排和结局、新手任务、特别队员的出现都用同一种写法。条件式是一个词（`"always"`、`"never"`）、一个组合（`{"all": […]}`、`{"any": […]}`、`{"not": …}`），或者底下的一项：

- **读一个量**：`{"read": "<量>", 参数…, "at_least": n}`，比法是 `at_least`、`at_most`、`below`、`above` 里的一个。量的清单是 `data::condition::Qty`，地图上怎么读在 `mech/measure.rs`。
- **某种事件这一轮发生过几次**：`{"count": "<事件>", "at_least": n}`。事件是 `data::event::EventKind` 里地图上的那几种；有条件数它的事件，事件总线（`mech/bus.rs`）把次数记在 `Cycle::done`，每一轮清零，有没有解锁状态都记（部门的条件要读）。

现在内容里用到的：

| 写法 | 什么时候算满足 | 进度 |
|---|---|---|
| `"always"` | 随时（只等 `after`） | 1/1 |
| `"never"` | 只能被授予（`mech::unlocks::grant`：以后的部门、正式局的壳） | 不显示 |
| `{"read": "owned", "tile": "H7", "at_least": 1}` | 这一格是自己的 | 0/1 |
| `{"read": "tiles_owned", "at_least": 3}` | 自己的格子不少于 n（总部不算） | 有几格/n |
| `{"read": "built", "id": "clinic", "at_least": 1}` | 自己的地上这种建筑不少于 n 座（`housing` 是住房；不写 `id` 是任何设施） | 有几座/n |
| `{"read": "owned_former", "id": "housing", "at_least": 1}` | 自己的格子里“曾经的用途”（`Tile::former`，固定地图才有）是它的不少于 n 格（设施 id，或 `housing` 民居） | 有几格/n |
| `{"count": "dispatched", "at_least": 5}` | 这一轮玩家亲手做这件事不少于 n 次：`dispatched`（单次出击，`sortie` 的 `repeat: false`）、`route_set`（定了一条不空的循环出击路线，`repeat: true`）、`claimed`、`built`、`hired`、`healed`（自动治疗治的不算）、`equipped`（亲手装上装备）。自动化代做的都不算 | 几次/n |
| `{"read": "research_draws", "at_least": 1}` 等 | 这一轮已有的统计：`research_draws`（抽过几次研究）、`surges_held`、`route_wins`、`reactions`（战斗里触发反应的总次数）、`reaction_kinds`（触发过几种反应） | 几次/n |
| `{"read": "won", "tile": 112, "at_least": 1}` | 在这一格打赢过一场路线战斗（只在有解锁状态的局里记） | 0/1 |
| `{"read": "department", "id": "…", "at_least": 1}` | 这个部门成立了（见下面“部门”） | 0/1 |
| `{"read": "hp_pct", "of": "roster", "below": 50}` | 花名册上有人倒下了，或者血量低于生命上限的 pct% | 0/1 |
| `{"read": "stopped_at", "tile": "H7", "at_least": 1}` | 某支小队上一趟停在这一格前面（那一仗不是稳赢；跑一趟、循环都算） | 0/1 |
| `{"count": "rearranged", "at_least": 1}`、`{"count": "auto_laid_out", "at_least": 1}` | 第三章加的两种玩家的事：挪或从库房摆出建筑（`move_building`、`place_building`）、自动摆放（`auto_layout`） | 几次/n |
| `{"read": "specialty", "id": "medical", "at_least": 1}` | 自己有地的正式街区里，带这个归属类标签的建筑（`facilities.json` 的 `tags`，标签在 `tags.json`）到了第几档专精，取最高的（第三章加） | 最高的档/n |
| `{"read": "formal_trust", "at_least": 50}` | 自己有地的正式街区里最高的信任（政策槽看它；第三章加） | 信任/n |
| `{"read": "formal", "at_least": 1}`、`{"read": "levels", "at_least": 1}` | 有地的正式街区几个（设立街区）；占着的地上的建筑一共升过几级（第三章加；定政策、派驻扎用已有的 `policies`、`garrisons`） | 几个/n |

写格子的地方（`tile`，以及编排里的 `tile`）可以写棋盘下标，也可以写格子的标签（`"H7"`：列字母、行号），读进来都是下标。进度：`at_least` 的读数和计数是“有几/要几”，`all` 是“成立了几项/一共几项”，别的是 0/1。

加一种量：`data::condition::Qty` 加一项（写明在哪里读、要什么参数），`mech/measure.rs` 的 `read` 里写怎么读（没有兜底分支，不写编译不过）；要在解锁和部门的清单里显示，`client/view.rs` 的 `cond_text` 和 `locales/` 里的 `unlock.cond.*` 写它的说法（没有说法的显示成“达成条件”，`view.rs` 的测试拦着内容里的解锁和部门条件）。

### 开局档案

文件顶层的 `profiles` 决定一局开局开哪些：

| 档案 | 内容 |
|---|---|
| `default` | `"all": true`：全部开放。随机地图的局（`Engine::new`、`sim::new_game`）用它，这时不存任何解锁状态 |
| `tutorial` | 只开 `dispatch`、`claim`（第一章 0:00 只能单次出击、占领；单次出击可以点远处的格子，路上的格子引擎补），其余按条件开；`when` 换掉三条：治疗是“占下曾是诊所的地”，自动治疗是“亲手治疗 3 次”，招募是“占下 4 格”。教学关地图用它 |

固定地图在 `maps.json` 里用 `"unlocks": "<档案 id>"` 写开局用哪个档案，不写是 `default`；`sim::start_map`（`sim::new_map_game`、`Engine::new_map`、文字版 `--map`、网页 `?map=`）按它设解锁状态。校验要求档案存在。

档案还可以有 `when`：`{解锁 id: 条件}`，这个档案里换掉登记表的条件（给 S7 正式局的壳用：那里第二章以后的系统写 `never`）；`departments`：`{部门 id: 条件}`，这个档案里换掉部门的成立条件（教学关用它改调度部门、研究部门的条件；2026-12-04 起教学关不开规划部门）。

## 第一版的登记表

条件按教学关第一章写；第一章以后的还没编排，都是 `never`，S7 编排时再填。

| 解锁 | 管的命令组 | 建筑、自动化 | 条件（教学关） |
|---|---|---|---|
| `dispatch` | 单次出击（`sortie`，`repeat: false`：沿补好的路打过去、回来就结束，循环路线留着）和召回（`recall`）；一场仗都没有的一趟报 `err.sortie_no_fight` | | 开局就开 |
| `claim` | 占领 | | 开局就开 |
| `build` | 建造 | 废材站、诊所、住房 | 占下 2 格（试玩反馈以后从 3 格降下来；只有教学关用到这个条件） |
| `hire` | 招募和辞退、编队（`set_squad`） | | 占下 7 格，在 `build` 之后；教学关档案里是占下 4 格（和编排里送巷战突击手的条件一样；S8 从 7 格降到 6 格，试玩反馈以后降到 4 格） |
| `healing` | 治疗（`heal`，命令组 `medicine`）；队员卡上的治疗预览 | | 建 1 座诊所；教学关档案里是“占下曾是诊所的地”（那块地占下就送一座诊所） |
| `med_line` | 自动治疗（`set_med_line`，命令组 `med_line`；`set_rule auto_medicate` 也归这组） | 自动化“自动治疗” | 建 1 座诊所，在 `healing` 之后（医务部门也授予它）；教学关档案里是“亲手治疗 3 次” |
| `routes` | 循环出击（`sortie`，`repeat: true`，不论几格；空锚点是清空循环路线）、硬闯 | | 成立调度部门（调度部门也直接授予它） |
| `rules` | 自动化 | 三条自动化 | never |
| `research` | 研究、换一批、选条令、知识库 | 档案室 | never |
| `equipment` | 装备 | | never（教学关里由编排 `gear` 授予） |
| `codex` | 局面块“反应图鉴”（`codex`：研究块里的图鉴，研究还没开时只给已有条令和图鉴） | | 战斗里起过 1 次反应（第二章的第一次反应） |
| `gambits` | 战术规则 | | never |
| `industry` | 局面块“电力”（`power`） | 工坊、发电站、市场、训练场 | never |
| `policy` | 政策（`set_policy`） | | never |
| `district` | 街区的设立街区、撤区（`set_formal`）和划格（`zone`）；网页的街区页（2026-12-04 从 `policy` 拆出来：教学关第三章教设立街区、不教政策） | | never（第三章由编排 `workshop` 授予） |
| `customize` | 定制招募 | | never |
| `priority` | 岗位顺序 | | never |
| `garrison` | 驻扎 | 哨所、路障、瞭望塔、路灯、接地网 | never |
| `counter` | 反击、放弃 | | never |
| `dial` | 异界调节 | | never |
| `arsenal` | 军械 | | never |
| `tasks` | 新手任务 | | never |
| `retire` | 退役、锁定、封存 | | never |
| `threat` | 局面块“威胁”和敌袭预报（`threat`：局面数据的 `threat`、`tide`）；敌袭预报在 `garrison` 开着时也写（能驻守就要看得到敌袭） | | never（2026-12-04 起教学关不再授予：第三章只开 `garrison`，预报跟着它露出来） |
| `layout` | 调整布局（`layout`：`move_building`、`store_building`、`place_building`、`auto_layout`、`pin_building`） | | never（规划部门授予；第三章加。以前挪、收、摆回跟着 `build`） |
| `collapse` | 结束本轮；局面块“本轮成果”（`score`）、“组织等级”（`org_level`：局面数据的 `org.perks`，文字版的“组织：Lv.”一行） | | never |

选地图（`choose_map`）、成立部门（`found_department`）和街区换主色（`paint_district`，只是外观）不归任何命令组，永远能用；成立部门由每个部门自己的 `shown_after` 管。

### 只是局面块的命令组

S7 起 `System` 里有四项不管任何命令，只管局面数据里的一块：`threat`（威胁读数、敌袭预报）、`score`（本轮成果）、`power`（电力）、`org_level`（组织等级和各级加成）。第二章加了第五项 `codex`（反应图鉴）：研究块（`research`）在 `research` 或 `codex` 开着时都写进局面数据；只开了 `codex` 时文字版只打印已有条令和图鉴，网页的研究页只画图鉴，研究的命令照样被拒。没开时这几块整个不写进局面数据（`Gated`），文字版不打印那几行，网页不画；“领地”一行在没有威胁块时只写有几格。仓库上限没有自己的解锁：有解锁状态的局里，库存到一半才显示上限那一行。

## 编排好的赠送和提示（固定地图，S7）

固定地图在 `maps.json` 里可以写 `script`：一串条目，按顺序检查，每条只触发一次。数据层的类型是 `data::maps::ScriptEntry` 和 `Gift`，机制在 `mech/script.rs`。

```json
{
  "id": "scrapyard",
  "when": { "own_tile": { "tile": "I10" } },
  "after": "first_claim",
  "give": { "tile": "I10", "facility": "scrapyard", "staff": 6 },
  "hint": true
}
```

| 字段 | 意思 |
|---|---|
| `id` | 条目 id（只在这张地图里唯一）。提示文字的 key 由它拼出来：`event.hint.<地图>.<id>`，在 `locales/<语言>/events.json`，一两句、不写数字；口气按世界观定稿（`design-v2-worldview.md`，在主干上）的多声部：街坊、诊所、废材站、招募用市井气，打仗、帮派、花费用冷嘲的台账口气，操作说明直白另起一句；自称“公所 / 我们”，对玩家说“你们” |
| `when` | 条件，和解锁同一张清单（不能是 `never`） |
| `after` | 前面某个条目触发过才检查这一条（可省） |
| `give` | 送什么，可以几样一起（都可省）：`resources`（资源，进仓库，受上限）；`tile` + `facility` + `staff`（在这一格放一座建好的建筑，不花钱，自带 `staff` 名工人：他们先占这座建筑的岗位，不算街区居民、不要住房，存在 `Tile::staff`）；`residents`（`tile` 所在街区加这么多居民）；`candidate`：`{"class": "striker", "free": true, "joins": true}`（一名这个职业的候选人进招募列表，稀有度最高 R；`free` 招募不要钱，`joins` 招下来直接编进第一支有空位的小队）；`unlock`（解锁 id 的列表，直接授予）；`doctrine`（直接持有一条条令，已有就不重复给）；`item`（一件装备进仓库）；第三章加了 `trust`（`tile` 所在街区的信任立刻加这么多，之后照常往目标漂）、`depot`（一座这种建筑进库房，等玩家摆）、`tide`：`{"tile": "E10", "secs": 40}`（`secs` 秒后这一格来一次潮，和定时敌袭一样结算；守不住就再过 `secs` 秒再来，直到守住；不会把格子打到告急，那一格不是自己的就顺延。存在 `Script::tides`，时间线 `sim::process_instant` 第 2 步在定时敌袭之后处理，预报里看得到） |
| `hint` | `true`：触发时说那句提示 |

- **按章露出的地图**：图例里的格子可以写 `"behind": "<条目 id>"`。这条编排触发以前，这一格是屏障、看不见；触发时按图例铺出来、直接可见，并归进它的街区（`mech::mapgen::open`）。只有城市格能这样写。教学关东边四格挂在 `gate_won` 后面。
- **第一次研究固定给哪三张**：地图可写 `"first_draw": ["plating", "shock_drill", "bounty"]`，这张地图上第一次研究给的就是这几条里还没持有的（`mech::doctrine::draw`），之后照常随机。
- **状态**：`Cycle::script`（`mech::script::Script`）：触发过的条目 id（按触发顺序）、现在显示的提示是哪一条、什么时候出的。随机地图没有这块，不写进存档。`SAVE_VERSION` 10。
- **检查时机**：开局（`sim::start_map` 的最后，所以 `"always"` 的条目在第 0 秒就出）、每条命令被接受以后（`commands::apply`，在解锁检查之后）、时间线每个时刻处理完以后（`sim::process_instant` 的最后）。一次检查里一条触发以后从头再查，直到没有新的；每触发一条也重查一遍解锁（送的诊所会开放治疗）。预报（`tide_log`）里不触发。
- **提示**：触发时写一条事件（`EventKind::Hint`，key 是上面那个，爽点表里归为 `hint`：送东西的那几条算小爽点，其余是涓流），并成为“现在的提示”。局面数据的 `hint`（`view::HintView`：文字和时刻）是最新的一条，一直显示到下一条出来；文字版在局面最上面打印“[提示] …”，网页在地图上面一行。提示不挡任何操作。
- **地图上的其他开关**（`MapDef`）：`talent: false` 街区不攒人才（候选人只来自编排）；`pass_claimable: true` 路线穿过“可占领但还没占”的格子不再打，一场仗都没有的单次出击被拒绝（`err.sortie_no_fight`）；`offline_cap_secs` 一次追赶最多算多少秒，再长的部分精确到秒当作暂停（`mech::sim::advance`：世界时间照走，暂停的秒数累计在 `Cycle::paused_secs`；路上的小队、倒下的读条、编排的敌袭这些截止时间都顺延同样的秒数，整点、结算、敌袭、“每隔多久”这些周期步骤按扣掉暂停秒数的时钟定相位，所以暂停的零头不是整小时也不错位）；`med_reserve` 开局把自动治疗的药品保底设成这个数；`carry_tags: "<条目 id>"` 这条编排触发以后，标签表里 `"lasts": "always"`（一直带着，原来的 `lingers`）的标签（现在只有侵蚀）跨路线战斗保留：一仗打完，队员身上还有的或这一仗挨上的（取多的，不超过上限）记在队员身上（`Fighter::tags`、`Hurt::tags`），下一仗开局就挂着；路线经过自己的医疗建筑（反应表的路过行 `pass_medical`）、治疗（亲手或自动治疗）、倒下都会清掉（`mech::routes::plan_trip`、`mech::medic`）。这个开关只管“一直带着”的标签；路过建筑给的固守、过载（`"lasts": "trip"`）在哪张地图上都带到这一趟回家为止。局面数据里队员血量带 `carried`，文字版写在血量后面，网页写在小队面板的队员行下面；有人带着标签时，文字版的路线菜单先试一条从医疗建筑出发、走自己的地到目标的路线，标出“路过诊所”。随机地图不写这个开关，行为和局面都不变；节奏里的 `rest_bp`：在家（或路线这一趟没打仗）的队员每过节奏上的一小时回这么多血（万分比），兜底用。
- **第三章加的地图开关**（都只在写了的地图上生效，随机地图照旧读 `balance.json`）：`zoning.auto: false`（第一次占进一个街区不再自动设立街区，玩家亲手设立街区；地图上的街区开局都是边街）；`reactions`（反应表里默认不开、在这张地图上打开的行；教学关打开 `works_by_works`，“工坊类挨着工坊类 +15%”）；`building_upgrade`（这张地图的升级价和加成）；`policies`（街区只能从这几条政策里选，局面数据的政策列表也只列这几条）；`trust_policy`（定政策要的信任，换掉 `balance.json` 的）。
- **加一种送的东西**：`Gift` 加字段，`MapDef::check` 里查引用，`mech::script::fire` 里送。

教学关第一章的编排（`maps.json` 的 `tutorial`）：

| 条目 | 条件 | 送什么 | 提示 |
|---|---|---|---|
| `opening` | 一开始 | | 隔壁的格子有敌人。让甲队单次出击，打东边那格，那里以前是废材站。 |
| `first_win` | 打赢 1 场 | | 打赢了。花废材把这格占下来。 |
| `first_claim` | 占下 1 格 | | 这格占下了。每多占一格，价格都会涨一点。 |
| `scrapyard` | 占下 I10 | I10 一座废材站，自带 8 人（S8 从 6 人加到 8 人） | 这里以前是废材站，占下后会自动产废材。 |
| `clinic` | 占下 G10 | G10 一座诊所，自带 4 人 | 这里以前是诊所，占下后会自动产医疗。现在可以给队员治疗了。 |
| `low_hp` | 有人血量低于 50% | | 队员血量低了。用医疗给他治疗。 |
| `healed` | 亲手治疗 1 次 | | 治好了。伤越重治疗越贵，早点治更省医疗。 |
| `med_line` | 亲手治疗 3 次（在 `healed` 之后） | | 可以设自动治疗了：队员回家时血量低于这条线，就自动治满。 |
| `residents` | 占下 F8 | F8 所在街区 12 名居民 | 这里以前是公寓，来了一批居民。有了人手，可以再建一座废材站。 |
| `striker` | 占下 4 格（S8 从 7 格降到 6 格，试玩反馈以后降到 4 格） | 一名巷战突击手，不要钱，招下就进甲队 | 第二名队员到了。招募他，他会自动编进甲队。 |
| `striker_joined` | 招募 1 次（在 `striker` 之后） | | 第二名队员进了甲队。现在往北打到变电所（出击可以直接点远处的格子）。 |
| `dispatch_office` | 亲手单次出击 5 次，H7 还没打下 | | 你已经亲手出击了好几趟。可以成立调度部门了。 |
| `routes` | 调度部门成立，H7 还没打下 | | 调度部门成立了。现在可以循环出击，受阻就在墙前回头、下一圈再试。 |
| `gate_stop` | 某一趟停在 H7 前，H7 还没打下 | | 甲队打不过变电所，停在了门前。等人手够了、血量满了再打。 |
| `gate_won` | 打赢 H7 | | 打下变电所了。往北、往东、往西的路都通了。 |

单次出击开局就能点远处的格子（2026-12-01，出征设计（已删，见提交 59d3de8（标签 archive/w49）） 八），所以玩家可能在调度部门成立前就打到关口：`dispatch_office`、`routes`、`gate_stop` 三条都加了“H7 还没打下”，关口打下以后它们不再冒出来打断第二章的提示。

第二章（2026-11-30 补齐，东边四格在 `gate_won` 以后露出；`carry_tags` 从 `gate_won` 起生效）：

| 条目 | 条件 | 送什么 | 提示（大意） |
|---|---|---|---|
| `gate_won` | 打赢 H7 | 一名钟楼观测手（免费、直接入队）、医疗（第 5 步起不再送条令：反应本来就有） | 门后救出一名观测手，招募他 |
| `observer_joined` | 招募 2 次 | | 观测手会挂标记；防暴卫碰上一群敌人才挂震荡，去打以前是档案室的那格（J7），看震荡碰上标记会怎样。许诺：J7 打赢、至少 1 次反应 |
| `first_reaction` | 起过 1 次反应（第一次让两个标签在同一个敌人身上相遇） | （同时解锁 `codex`） | 两个标签第一次相遇，起了反应，敌人身上留下同名的反应牌；反应本来就有，不用研究；图鉴开了，空格等别的标签 |
| `archive` | 占下 J7 | 档案室（自带 6 人）、情报 | 去研究一次 |
| `first_research` | 研究 1 次 | 第一次固定给复合护板、电击操典、悬赏令 | 挑一条；研究完还得回来点，成立研究部门 |
| `research_office` | 研究部门成立（在 `first_research` 之后） | | 情报够就自动研究；往东打黑墨蚀刻手 |
| `etched` | 打赢 K7（灰雾犬加两波蚀刻手） | 情报、医疗 | 侵蚀没消，带进下一仗还掉血；设一条路过诊所的路线 |
| `gear` | 玩家设过 1 次路线（在 `etched` 之后） | 裂隙墨水瓶，授予 `equipment` | 捡到一瓶裂隙墨水，给一名队员装上 |
| `equipped` | 亲手装备 1 次（在 `gear` 之后） | | 侵蚀碰上标记、碰上震荡又是别的反应，去打巢 |
| `second_reaction` | 起过 2 种反应（在 `equipped` 之后） | | 图鉴又亮一格，反应能在一仗里接连起来 |
| `nest_won` | 打赢 K8（巡逻机傀、两只信号幽灵） | 废材 260、医疗 40，授予 `industry`；西边露出来 | 打下巢了，巢里翻出废铁，西边露出来了 |

第三章（2026-11-30，见 教学关（已删，见提交 59d3de8（标签 archive/w49））“第三章”；2026-12-04 按教学关重做方案砍成五拍，政策、建筑升级、自动摆放和钉子、规划部门和库房、威胁读数移出教学关，见 最小游戏层（已删，见提交 59d3de8（标签 archive/w49）））。西边（E8～E11）挂在 `nest_won` 后面；F 列和 E8～E10 是 1 号街区“教会医院”，E11 防空洞口自成 2 号街区（第三档，强度 400%，第三章打不下，是敌袭的源头）。章末从打下巢改成守住第一次敌袭（`ending`：守住 1 次敌袭，档案 `west_tide`）；2026-12-02 第四章接上以后，章末改成打下折光之心，`west_tide` 这条档案删了。

| 条目 | 条件 | 送什么 | 提示（大意） |
|---|---|---|---|
| `west_scrap` | 占下 E9（曾是废料场） | E9 上直接放一座建好的废材站（自带 8 名工人，和 I10 同一种送法） | 废料场的家什摆回了旧址；紧挨着它建一座工坊 |
| `workshop` | 有 1 座工坊 | 授予 `district`（设立街区） | 工坊开工，岗位自动补人；把西边立成正式街区 |
| `formal` | 设立街区 1 次 | E9 所在街区信任 +8、居民 8，废材 60、零件 6 | 每一类凑到几座看得到；把诊所建回医院旧址 |
| `medic` | 某个正式街区医疗到一档 | 一名地下外伤医（免费，不进小队） | 街坊里出了个能人，招下她 |
| `medic_joined` | 招募 3 次 | | 甲队满员，她先在家，守城用得上；把防空洞口旁边那格（E10）占下来 |
| `tide_warning` | 占下 E10（在 `medic_joined` 之后） | 授予 `garrison`；45 秒后 E10 敌袭；E10 所在街区居民 8、废材 80 | 敌袭预告出现了；在那格建瞭望点、旁边建路障，派外伤医去驻守 |
| `guard_tier` | 某个正式街区守备到一档 | | 瞭望点加路障是守备一档；看预告 |
| `garrisoned` | 派过 1 次驻扎 | | 驻守的人不随小队出门 |
| `tide_held` | 守住 1 次敌袭 | 授予 `craft`（工坊造装备、拆装备）、零件 20；北边露出来 | 第一次敌袭守住了；工坊能造拖架，装到瞭望点上就能把塔摆进小队 |
| `marching` | 小队里站着一样不是人的东西（`marching`，在 `tide_held` 之后） | | 同一座塔，守城时守那一格，随队时跟着走；往北打，最里面是核心 |

第四章（2026-12-02，见 教学关（已删，见提交 59d3de8（标签 archive/w49））“第四章”）。北边两行（G5～I6）挂在 `tide_held` 后面，是 3 号街区“玻璃厂”：H6 两只玻璃棘甲体（外围），G6 两只折射灯蛾，I6 一只结晶猎犬，G5、I5 各一只棘甲体加一只灯蛾，H5 是折光之心加两只折射灯蛾。章末是打下 H5（`ending`：`won` H5，档案 `glass_heart`“打下折光之心 → 开放随机地图的正式局”）。

| 条目 | 条件 | 送什么 | 提示（大意） |
|---|---|---|---|
| `glass_met` | 打赢 G6、H6、I6 里的任何一格 | | 这是玻璃族：进场先结护盾；敌人卡上写着族，点开是这一族惯用什么 |
| `heart_stop` | 有小队停在 H5 前（`stopped_at`） | 一组三选一（超频供电、电击操典、悬赏令；已经有的不摆），零件 12 | 看战报的诊断：护盾没人处理；预测写着核心的独有规则；两条路：研究的三选一，或者工坊造破盾器；路线先过档案室带着标记进场。许诺：H5 那一仗的诊断是护盾这一类（`diagnosis: blocked`） |
| `heart_tool` | 亲手装备 3 次（在 `heart_stop` 之后；前两次是第二章的墨水瓶和第三章的拖架） | | 带破盾器的人最先出手，别人趁它挂满震荡灌伤害 |
| `heart_won` | 打赢 H5（同时是章末） | 授予 `collapse`、`retire`（结束本轮、带走、封存） | 原来是同一张表：章末摊开整张反应表；标好带走的人、封存一件装备，再结束本轮 |

编排的赠送多了一种 `draw`：一组条令 id，马上摆成研究的三选一（不花情报，已经持有的不摆）。

## 收尾和纪录（S7 临时收尾）

> 2026-12-06 起删掉（#287）：地图的 `ending`、档案 `records`、命令 `leave_map` 和章末对话框跟旧教学关一起退役，下面只留作记录；备份见 [archive/tutorial.md](archive/tutorial.md)。

- 固定地图在 `maps.json` 里写 `"ending": {"when": <条件>, "record": "<档案 id>"}`。条件满足时（和编排同一个检查时机）这一章就完了：`Cycle::script.ended` 记下时刻，写事件 `event.ending.<地图>`，组织记下这条档案（`Org::records`，结束本轮、离开都不清）并写 `event.record`。
- 档案登记在 `unlocks.json` 顶层的 `records`（只有 id，按显示的顺序），文字在 `content.json`：`record.<id>.did`（做到了什么）、`record.<id>.got`（于是有了什么）。局面数据的 `records`：记下的全列出，再列接下来最多两条还没做到的；一条都没记下、又不在固定地图上时整块不写。
- 命令 `leave_map`（不归任何命令组）：这一章完了才接受，结束这一轮，进入随机地图三选一；之后是全部开放的普通局，成立过的部门照样在。2026-12-02 起离开就是一次结束本轮（`sim::collapse`）：本轮成果折成组织经验，标好的一人带进下一轮，封存的装备留给组织。

## 部门

`engine/content/departments.json`，数据层的类型是 `data::unlocks::DepartmentDef`，名字和说明在 `locales/<语言>/content.json`（`department.<id>.name`、`department.<id>.desc`，不写数字）。

```json
{
  "id": "dispatch_office",
  "when": { "count": "dispatched", "at_least": 5 },
  "cost": { "scrap": 15 },
  "grants": ["routes"],
  "wired": true
}
```

| 字段 | 意思 |
|---|---|
| `id` | 部门 id（内容 id，机制层不写死） |
| `when` | 成立的条件，和解锁一样是条件式（不能是 `never`） |
| `cost` | 成立花多少（资源，不写是不花钱） |
| `grants` | 成立以后开放的解锁 id；之后每一轮开局都直接开着 |
| `shown_after` | 这个解锁开了才列出这个部门（不写是一直列出）；教学关第一章只列调度部门 |
| `rules_on` | 成立时顺手打开的自动化 id（可省）；玩家之后可以再关。研究部门打开“研究队列”（`auto_research`：情报够一次就自动研究，三条条令等玩家挑） |
| `wired` | `false`：它管的自动化还没做，可以成立但 `grants` 必须为空（校验会拦） |

首批六个（`docs/design-v2-content.md` 的草案）：

| 部门 | 条件 | 花费 | 开放 | 列出的时机 |
|---|---|---|---|---|
| 调度 `dispatch_office` | 亲手单次出击 5 次 | 废材 15 | `routes`（循环出击） | 一直 |
| 医务 `medical_office` | 有 1 座诊所 | 不花钱 | `med_line`（自动治疗；教学关里建诊所就已经开了） | `rules` 开了以后 |
| 研究 `research_office` | 研究 1 次 | 废材 30 | 还没接上 | `research` 开了以后 |
| 规划 `planning_office` | 建造 6 次（教学关不开） | 废材 40 | `layout`（调整布局、自动摆放、钉子；第三章接上） | `industry` 开了以后 |
| 人事 `personnel_office` | 招募 4 次 | 废材 40 | 还没接上 | `rules` 开了以后 |
| 守备 `defense_office` | 守住 3 次敌袭 | 废材 40 | 还没接上 | `garrison` 开了以后 |

“有 6 座建筑”先用“建造 6 次”代替（`built` 不写 `id` 只数设施、不数住房，没有“建筑总数”这个量）。

- **状态**：成立过的部门在 `Org::departments`（组织上，结束本轮不清）。命令 `found_department` 检查：列出了、没成立过、条件满足、付得起；然后扣钱、记下、写事件 `event.department_founded`（`EventKind::Unlock`，爽点归 `unlock`），再逐个授予 `grants`（`mech::unlocks::grant`，有解锁状态时各写一条 `event.unlocked`）。
- **开局**：`sim::start_map`、`sim::choose_map` 设好解锁状态以后调 `mech::unlocks::seat_departments`：每个成立过的部门的 `grants` 直接加进已开的集合，不写事件，不花钱。
- **全部开放的局**（随机地图）：部门照样列出、照样能成立（条件读 `Cycle::done` 和这一轮的统计），但没有解锁状态，授予什么都不改变，所以机器人能做的事不变。
- **局面数据**：`departments`（`view::DepartmentView`：名字、说明、成立没有、条件够没有、现在能不能成立、条件的说法、进度、花费、接上没有）。文字版在局面里打印“[部门]”，能成立的进菜单；网页在地图下面“接下来能解锁”之后一块。

## 代码

- **状态**：`Cycle::unlocks: Option<mech::unlocks::Unlocks>`。`None` 就是全部开放，不写进存档。有状态时存：档案 id、已开的 id、打赢过的格子。`count` 的计数在 `Cycle::done`（事件种类 → 次数，R5 起由事件总线记，`SAVE_VERSION` 28），成立的部门在 `Org::departments`，两样不管有没有解锁状态都存（阶段 3 S5 起）。
- **开局**：`sim::new_game_with(seed, now, device, &Start)`、`Engine::new_with(…)`；`Start::default()` 是 `default` 档案，`Start::tutorial()` 是教学关的档案。固定地图开局时用地图的 `unlocks` 档案（见上）。新开一轮（结束本轮以后）是全部开放，S7 再定。
- **命令**：`Command::system()` 是一个没有兜底分支的 `match`，新命令不归类编译不过。`commands::apply` 先查 `mech::unlocks::check`（命令组，加上 `build` 的建筑、`set_rule` 的自动化），没开就拒绝，错误文字是 `err.locked`，写着差哪个解锁。
- **检查时机**：命令被接受以后（`after_command`：先把玩家做的事作为事件发给事件总线、由它记数——这一步每局都做——再查条件），时间线每个时刻处理完以后（`sim::process_instant` 的最后），按登记表的顺序查一遍，一遍就够（`after` 只指向前面的）。新开的解锁写事件 `event.unlocked`（`EventKind::Unlock`，在 `engine/eval/payoff_classes.json` 归为 `unlock`）。全部开放时这些函数直接返回，不花时间。
- **局面数据**：没开的系统的块不出现（`view::Gated`：开着时序列化和原来的值一模一样，关着时整个键不写；Rust 这边读到的是空值）。现在施加的块：`research`、`armory`、`tasks`、`facilities`、`candidates`、`inventory`、`sealed`、`org.rules`、`med_line`、街区的 `policy_options` 和 `customize`，队员血量里的治疗预览 `health.heal`（血量本身不挂解锁，一直显示），S7 起还有 `threat`、`tide`、`results`、`power`、`org.perks`；待你决定里属于没开系统的条目也去掉。另有两个新字段，全部开放时都不写：`locked`（还锁着的命令组）和 `next`（最近的一两个没开、`after` 已满足、不是 `never` 的解锁，带条件的说法、进度、目标和一句说明）。
- **文字版**：菜单只列开着的命令（`Engine::allows`），锁着的块不打印，命令参考只列开着的命令，局面最后打印“接下来能解锁”。
- **网页**：锁着的块不画（研究页签、候选人、仓库、封存、自动化、军械、新手任务、建造），“接下来能解锁”固定在地图下面、待你决定上面。按钮层面的细节（驻扎、反击等按钮）留给 S9。

## 新东西怎么登记

- 新命令：在 `Command::system()` 里归到一个命令组；是新的命令组就在 `System` 加一项，并在 `unlocks.json` 里让一个解锁管它（校验要求每个命令组正好一个）。
- 新建筑：写进某个解锁的 `facilities`，或者 `ungated_facilities`（`textui` 的测试拦漏登记的）。
- 新自动化：写进某个解锁的 `rules`。
- 新系统要成块出现在局面数据里：块用 `Gated` 包上，文字版和网页按 `locked` 隐藏。
