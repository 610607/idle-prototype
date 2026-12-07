# 内容写法模板

> **2026-12-05 结构已改（#276）**：设计改成家、远征、任务三类图（[三类图的玩法](https://claude.ai/artifact/Trm1rwqZgaZp8hKqfnRpQd)，M9 #257–#269），旧的结束本轮、轮回、跨局成长先取消。本文写的是**现在代码里的行为**，代码仍有结束本轮和轮回，这些段落在 M9 改代码时随代码改写，在那之前照旧有效。

每一类“东西给东西”的内容，数据怎么写、一段能直接抄的例子、现有内容里的实例。引擎里没有为某样内容写的代码（[实现规格](design-v2-tag-flow-impl.md) 第 0 节），所以新内容照这里写进 `engine/content/*.json` 和 `locales/` 就能用；写不出来的才去改引擎。每个模板在测试叠加层（`engine/tests/overlay/`）里留一个最小例子，由对应的测试守着，保证模板一直能用。

模板按实现的步骤陆续补，计划见实现规格第 11 节。

## 装备带技能

**是什么**：一件装备装上以后，携带者多出几个技能；卸下就没了。

**怎么写**：在 `world.json` 的 `equipment` 里给这件装备加一个 `skills`，列技能 id（技能本身照常写在 `skills.json`，文字在 `locales/<语言>/content.json`）。不写 `skills` 就是不带技能，现有装备都这样。

```json
{"id": "skill_charm", "icon": "equip-fork", "rarity": 1, "effects": [], "skills": ["baton_strike", "snap_shot"]}
```

**引擎怎么读**：读入时装备的技能进它自己的技能槽（主动技、反应技各一槽，按 `when` 是不是 `ordered` 分）。携带者能用的技能只问 `mech::attrs::skills_of`：先是携带者自己的技能槽，再是装进来的每样东西的技能槽，同名只算一次、按第一次出现的顺序。所以：

- 携带者自己也有的技能，装备再给一次也只算一个；卸下装备，携带者自己的那个还在。
- 战术指令可以用装备给的技能；装备卸下后指令还留着，战斗里轮到它时技能不在，就跳过这一条。
- 局面数据里，装备给的技能带 `from`（那件装备的引用），携带者自己的技能没有这个字段；文字版写“〔来自「名字」〕”，网页的队员技能页显示“来自”和装备的牌子。

**要一起做的**：新技能接进评估（`docs/balance-eval.md`“新系统怎么接入”），装备测价（`eval price --bless`）。

**实例**：正式内容里还没有；测试叠加层 `engine/tests/overlay/fitted_skills.json`，测试 `engine/tests/fitted_skills.rs`。

## 装备给携带者被动

**是什么**：装备装上以后，携带者带上它的被动（数值加成、伤害修正、反应技、规则开关……）；卸下就没了。

**怎么写**：装备在 `world.json` 的 `equipment` 里写 `effects`，读入时每一条都写成定义上的给出“向上一层给被动”（`defs::of_equip`）。和直接写给出是一回事：

```json
{"id": "my_shield", "icon": "equip-shield", "rarity": 1, "effects": [
  {"when": "always", "who": "own", "do": [{"verb": "modify", "what": "stats", "def": 3}]}
]}
```

等于

```json
{"id": "my_shield", "icon": "equip-shield", "rarity": 1, "effects": [], "gives": [
  {"give": {"passive": {"when": "always", "who": "own", "do": [{"verb": "modify", "what": "stats", "def": 3}]}}, "to": {"up": 1}}
]}
```

**引擎怎么读**：携带者带着什么由 `mech::carry` 算（向上一层：只到携带者，不到小队）。数值加成进属性流水线的“装着的东西给的”一步，其余的句式带着装备的 id 作来源进战斗。默认不给：只在定义自己身上的句式（测试叠加层里 `extras` 给的 `effects`）不传给携带者。

**要一起做的**：测价（`eval price --bless`）。

**实例**：现有全部装备（`engine/content/world.json` 的 `equipment`）；“没写给出的装备对携带者没有效果”的测试在 `engine/tests/carry.rs`。

## 组织向下给全队被动

**是什么**：组织持有的条令，给组织名下每一个能上场出战的人一条被动：出征的小队成员、驻守的人，守城时的民兵和总部守卫也算（它们站在被守的那一格）；装备、建筑不算。

**怎么写**：条令在 `doctrines.json` 里写 `effects`，读入时每一条都写成“从组织向下到头、只给能上场的”（`defs::of_doctrine`）：

```json
{"id": "my_drill", "icon": "wave", "rarity": 1, "effects": [], "gives": [
  {"give": {"passive": {"when": "always", "who": "own", "do": [{"verb": "modify", "what": "stats", "hp": 10}]}},
   "to": {"down": {"from": 1, "n": "end", "fighters": true}}}
]}
```

`from: 1` 是从条令所在容器的主人（组织）往下；`n: "end"` 是到头；`fighters: true` 只给有“可出战”块、这时站在场上的（队列、驻守槽、装备槽里的；守城范围里只支援的建筑不算）。它是“向下到头”的条目，内容表里单列（`Content::gives_all_the_way_down`）。

**引擎怎么读**：拼好一场战斗以后，`attrs::hand_down` 让我方每个单位按“这场战斗的位置”问 `mech::carry` 从上面收到什么：数值加成进数值，其余的句式带“条令”来源进战斗。同一条被动几处给来只算一次。

**要一起做的**：测价（`eval price --bless`）。

**实例**：现有全部条令（`engine/content/doctrines.json`）；“条令给到小队成员、不给装备”的测试在 `engine/tests/carry.rs`。

## 敌方减益

**是什么**：我方持有的一样东西，让这场战斗里的每个敌人（每一波都算）带上一条被动。

**怎么写**：在持有它的定义上写给出，往哪传写 `{"foes": {"down": 1}}`（对面的队列，再往下一层：每个敌人）。来源管得着的是它所在容器的主人名下打的每一场：条令在组织的条令栏里，就是组织的每一场（出征、守城都算）。被动是给敌人的，句式里的“自己”是那个敌人。

```json
{"id": "my_spill", "icon": "wave", "rarity": 2, "effects": [], "gives": [
  {"give": {"passive": {"when": "tag_overflow", "who": "event", "do": [
     {"verb": "transfer", "mode": "move", "amount": "excess", "to": {"peers": "all"}, "skip_full": true, "spill": true}]}},
   "to": {"foes": {"down": 1}}}
]}
```

这一句是：“我身上的标签加过上限时（`tag_overflow`，敌人自己听），把放不下的移给同一方这个标签最少、还没满的人，那边放不下的再溢”。

**引擎怎么读**：拼好一场战斗以后，`attrs::hand_to_foes` 问 `mech::carry::to_foes` 这一方的来源给对手什么，抄进每一波每个敌人的句式，来源记成给它的那个定义（条令就记作条令，日志照常写“「溢出」：……”）。同一条被动从几处给来只算一次（同一条条令持有两份，敌人也只带一条）。现在只执行“再往下一层”。

**要一起做的**：测价（`eval price --bless`）；`content.json` 的说明写清楚是敌人身上发生的事。

**实例**：条令“溢出”（`engine/content/doctrines.json` 的 `overflow`）；测试 `engine/tests/carry.rs` 的 `the_foes_get_what_is_given_to_the_foes_once_in_every_wave`、`engine/src/battle/verbs.rs` 的 `overflow` 一组。

## 装备槽里的活物

**是什么**：一个能上阵的人，也能装进队友的装备槽里：不占阵位，随携带者出战，携带者的回合打完后用自己的行动点、被动点出手；它给携带者的东西（类别标签、被动）只在装着时有。不装时它就是普通队员，可以单独上阵、驻扎。

**怎么写**：在 `characters.json` 里写一个职业，比普通职业多一个“可装配”块 `"fitting": {}`；它给携带者的写成给出，往哪传写 `{"up": 1}`（向上一层，就是携带者）。技能照常写在 `skills.json`，要看“携带者”的反应用事件条件 `{"event": {"on": "host"}}`（这次事件落在我的携带者身上；`"self"` 是落在我自己身上）。

```json
{ "id": "lantern_moth", "icon": "class-moth", "side": "otherworld", "tags": ["living"], "fitting": {}, "row": "back",
  "base": { "hp": 52, "atk": 12, "def": 3, "spd": 13, "ap": 1, "pp": 1 }, "atk_stat": "dex",
  "skills": ["snap_shot", "filter_erosion"],
  "gives": [{ "give": { "cat": "glow" }, "to": { "up": 1 } }] }
```

```json
{"id": "filter_erosion", "icon": "skill-filter", "range": "ranged", "when": "ally_targeted",
 "if": {"all": [{"event": {"on": "host"}}, {"read": "stacks", "of": "target", "tag": "erosion", "at_least": 1}]},
 "who": "event", "do": [{"verb": "transfer", "mode": "move", "amount": {"fixed": 1}, "tag": "erosion", "to": {"down": {"n": 1}}, "skip_full": true}],
 "cost": {"pp": 1}}
```

这一句是：“携带者被敌人选中时，携带者身上有侵蚀，就花 1 被动点把 1 层侵蚀移到我（携带者往下一层）身上”。类别标签的名字写在 `locales/<语言>/engine.json` 的 `cat.<id>.name`。

**引擎怎么读**：

- 能不能装只看定义上有没有“可出战”和“可装配”两块（命令 `fit`，`Cycle::ride`），不看是哪个职业。卸下是对携带者 `equip` 一个空。
- 出战时 `unit::fielded` 把槽里的人收进 `UnitSpec::fitted`；战斗里它有携带者，不排进行动顺序、敌人默认选不到，日志写明是谁出手、花了谁的点数（`battle.log.rider_turn`）。
- 它给的类别标签和被动走 `mech::carry`，和装备给携带者是一条路；局面数据里携带者的 `given` 写明来源（`from` 是那个队员的引用）。
- 招募：把职业放进 `professions.json` 的某个组合（`mixed`），就会照现有的候选池机制出现，没有专门的招法。轮回时“带走一人一物”按接口块算：能出战就能当“人”带走，能装配就能当“物”带走（`Cycle::has_item`），不按它装在谁身上来算。

**要一起做的**：测价（`eval price --bless`，按接口块记成 `rider` 一类）；机器人会装它（`evalkit/src/bot/tactics.rs` 的 `fit_riders`）；网页的队员卡和编队、文字版的菜单能装能卸；图标在 `art/registry.json` 登记。

**实例**：灯蛾（`engine/content/characters.json` 的 `lantern_moth`，技能 `filter_erosion`）；场景 `moth_rider`（`engine/scenes/moth_rider.json`，一只灯蛾装在前排队员身上）；测试 `engine/tests/moth.rs`，携带者机制的测试在 `engine/tests/rider.rs`。

## 靠装备获得资格

**是什么**：一件装备让携带者带上一个类别标签，携带者因此能去本来去不了的地方。例：建筑本身不会走，装上拖架以后带上“可行进”，就能摆进小队随队出征；卸掉以后又去不了。

**怎么写**：在 `world.json` 的 `equipment` 里写一件装备，只写一条给出：类别标签向上一层给携带者。携带者那边要有装备槽：职业自带一个；建筑在 `facilities.json` 里声明 `"slots": [{"kind": "gear", "count": 1, "takes": "fitting"}]`。获得方式照现有装备的路：稀有度 1～3 会掉落，写 0 就不掉落，只能造（某座建筑的 `crafts`）或编排赠送。

```json
{"id": "carriage", "icon": "equip-carriage", "rarity": 0, "effects": [], "gives": [{"give": {"cat": "mobile"}, "to": {"up": 1}}]}
```

```json
{"id": "watchtower", "...": "…", "fixture": {"atk": 16, "skills": ["mark_follow_up"]}, "slots": [{"kind": "gear", "count": 1, "takes": "fitting"}]}
```

类别标签的名字写在 `locales/<语言>/engine.json` 的 `cat.<id>.name`（`cat.mobile.name` 是“可行进”）。

**引擎怎么读**：

- 容器收不收一样东西只看它自己的和从下面传上来的类别标签（`carry::admitted`，`mech/query.rs` 的 `takes`）：小队的队列和驻守槽收“有可出战块、带 `mobile`”的。从上面、旁边给的不算，否则会“放进去才有资格”。
- 装卸的携带者是“我们的、有装备槽的实体”（`Cycle::equip`）。卸下会让携带者待不住它站的地方（比如塔在队里卸拖架）就整个拒绝（`Refit::Strands`）：先把它撤出来。
- 建筑从格子的建筑槽进队列时记下原位（`State::home`），那一格给它留着，盖房和调整布局都不行（`Cycle::held`）；撤下回原位，弃了地就进库房。
- 在队列里它按上场打（拼战场的一方按容器定）；伤记在它自己身上，回到原位守城时也读得到。

**要一起做的**：测价（`eval price --bless`；只给类别标签的装备对人没有战斗效果，价格是零）；机器人会用它（`evalkit/src/bot/tactics.rs` 的 `march_buildings`：预测变好才装、才派进队）；网页的编队页和格子面板、文字版的菜单能装能卸、能进能撤；图标在 `art/registry.json` 登记。

**实例**：拖架（`engine/content/world.json` 的 `carriage`，工坊造）和瞭望点的装备槽（`engine/content/facilities.json` 的 `watchtower`）；场景 `tower_squad`（`engine/scenes/tower_squad.json`，瞭望点装着拖架站在甲队后排）；测试 `engine/tests/tower.rs`。

## 邻格联动

**是什么**：一座建筑让挨着它的格子带上一个标签；格子上的建筑按产出规则读“四边给来的标签”，读到了就多产或少产。

**怎么写**：两半，分开写在两处。

1. 给的那一方：在 `facilities.json` 的建筑上写给出，类别标签写成一个归属类标签（`tags.json` 里族是 `origin` 的），往哪传写 `{"space": "adjacent"}`。“我是什么”（`tags`）和“我给邻格什么”（`gives`）是两栏：一座建筑可以是工坊类、却不给邻格任何东西，也可以给邻格一个它自己不是的标签。

```json
{"id": "workshop", "tags": ["works"], "gives": [{"give": {"cat": "works"}, "to": {"space": "adjacent"}}], "...": "…"}
```

2. 读的那一方：在 `reactions.json` 里写一行 `"at": "adjacent"`，`meet` 的前一个是读的建筑带的归属类标签，后一个是四边给来的标签；`do` 写产出改多少。

```json
{"id": "works_by_market", "at": "adjacent", "meet": ["works", "market"], "do": [{"verb": "modify", "what": "output", "bp": 1000}]}
```

邻格给的标签必须是一个归属类标签，内容校验会拦写错的名字。

读的一方不是建筑（例：民居没有归属类标签）时，`meet` 写成 `{"cat": "<类别标签>", "tag": "<邻格给来的标签>"}`：这一边是定义上带这个类别标签的东西，`do` 只能写改信任（`{"verb": "modify", "what": "trust", "n": …}`，算进它所在街区的信任目标）。这种行四边每一个给它的各算一次；写 `"by_level": true` 的按给的那一座的等级放大（`layout::graded`）。

```json
{"id": "homes_by_market", "at": "adjacent", "meet": {"cat": "housing", "tag": "market"}, "by_level": true, "do": [{"verb": "modify", "what": "trust", "n": 3}]}
```

**引擎怎么读**：读类别标签的行由 `mech::reactions::trust_around` 读（每一份记着是哪一格给的、要不要按等级放大），经济按等级放大后把一个街区里每一格的加起来，再截到 ±20，记成信任目标的“服务与生产设施”一项。其余的行：`mech::reactions::links` 对每一行，按四个邻格的先后，找第一个“正在干活的建筑（自己的、没告急的）给邻格的标签里有它”的邻格（`reactions::around`），一行只算一次；产出（`economy`）、自动摆放的估价（`layout::worth`）、局面数据的联动列表、文字版的建造预测都走它。

**要一起做的**：新标签写进 `tags.json` 和 locales；改了产出的数字要过一遍 `eval run` 和 `eval review`。

**实例**：每座有归属类标签的设施都把自己的标签给邻格（`engine/content/facilities.json`），读的行是 `reactions.json` 里 `at` 为 `adjacent` 的几行（例：`works_by_market`，工坊挨着集市多产一成）；民居读邻格的是 `homes_by_*` 四行（服务类加信任、按等级放大，生产类减信任），测试 `engine/src/mech/reactions.rs` 的 `homes_read_the_tags_given_next_door_for_trust`。

## 给本街区

**是什么**：一样东西让它所在街区里正在干活的建筑多产或少产（例：集市让本街区的废材多一成半）。给的每一份各算一次。

**怎么写**：两半。

1. 给的一方：在定义上写给出，往哪传写 `{"space": "district"}`；给的是一个名字（类别标签；和某个标签同名也行，词条里就念那个标签）。建筑给的是它那一格所在的街区，告急、不是我们的格子上的不给。

```json
{"id": "market", "tags": ["market"], "gives": [{"give": {"cat": "market"}, "to": {"space": "district"}}], "...": "…"}
```

2. 读的一方：在 `reactions.json` 里写一行 `"at": "district"`，`tag` 是给全街区的名字，`do` 写产出修正；只改一种资源写 `res`；要按给的那一座的等级放大写 `"by_level": true`。

```json
{"id": "market_district", "at": "district", "tag": "market", "by_level": true, "do": [{"verb": "modify", "what": "output", "res": "scrap", "bp": 1500}]}
```

内容校验拦“给了没人读”和“读了没人给”的名字。

**引擎怎么读**：`mech::reactions::district_output` 对街区里每一份给出（按街区格子的先后）和每一行，列出这种资源的修正和给的那一格；经济按等级放大后加进每座建筑的产出加成。词条和文字版的“生效几处”按街区数（`reactions::district_rows`）。

**要一起做的**：名字不是标签时，在 `locales/<语言>/engine.json` 写 `cat.<名字>.name`；行的名字写进 `content.json`；改了数要跑 `eval run`。

**实例**：集市（`engine/content/facilities.json` 的 `market`，行 `market_district`）；测试 `engine/src/mech/reactions.rs` 的 `a_market_gives_its_district_more_scrap`。

## 路过时转移

**是什么**：小队沿路线走过一座建筑，这一趟就从它那里带走点东西：几层状态标签（给自己，或给下一场的一名敌人），或者做一件事（回血、开一条规则）。同一个标签一趟只碰一座：路线上有几座给同一个标签的，碰等级最高的那座，一样高的碰先走到的。

**怎么写**：两半。

1. 给的一方：在建筑上写给出，类别标签写一个归属类标签，往哪传写 `{"space": "passing"}`（给经过者）。

```json
{"id": "outpost", "tags": ["guard"], "gives": [{"give": {"cat": "guard"}, "to": {"space": "passing"}}], "...": "…"}
```

2. 转移什么：在 `reactions.json` 里写一行 `"at": "pass"`，`tag` 是经过者碰上的那个标签；`give` 是几层哪个状态标签、给谁（不写 `to` 是给路过的每个人，`"to": "foe"` 是下一场开场的一名敌人），`do` 是别的事。

```json
{"id": "pass_guard", "at": "pass", "tag": "guard", "give": {"tag": "fortify", "n": 1}}
```

**引擎怎么读**：`mech::reactions::pass_rows` 读一格上正在干活的建筑给经过者的标签（`reactions::passing`），`passes` 按“同一标签每趟只碰等级最高的一座”挑出路线上哪一格碰哪一行；出征的路线、预测、战报、手记和局面数据的“路过”都走这两处。

**要一起做的**：新的一行要写词条文字（locales）、在 `engine/eval/payoff_classes.json` 里归类它的事件；改了数要跑 `eval run`。

**实例**：每座有归属类标签的设施都把自己的标签给经过者（`engine/content/facilities.json`）；五行路过：守备、学术、工坊、市集、医疗（`reactions.json` 的 `pass_*`）。测试 `engine/tests/space.rs` 的 `toll_post`。

## 范围光环

**是什么**：一座建筑让几格之内的格子带上一个地块标签；读的一方按格子带不带这个标签起作用。两半分开写，和邻格联动、路过一样：给的一方只管“给谁、多远”，读的一方只管“带着它的格子会怎样”。给出常驻：盖下就有，拆了、那一格不是我们的了、告急了、建筑随队出城了，就没有。格子的标签是“事件留下的（占领、迷雾）+ 别处常驻给来的”合起来看。

**怎么写**：

1. 给的一方：先在 `world.json` 的 `plot_marks` 里声明这个地块标签（`{"id": "watched"}`，名字在 `locales/<语言>/content.json` 的 `plot.<id>.name`），再在建筑上写给出，类别标签写它，往哪传写 `{"space": {"within": n}}`。占领、迷雾是事件留下、存在格子上的，不在这里。

```json
{"id": "watchtower", "...": "…", "gives": [{"give": {"cat": "watched"}, "to": {"space": {"within": 2}}}]}
{"id": "streetlamp", "...": "…", "gives": [{"give": {"cat": "lit"}, "to": {"space": {"within": 1}}}]}
```

2. 读的一方：在 `reactions.json` 里写一行守城行（`"at": "defend"`），用 `mark` 代替 `tag`：敌袭打到带这个地块标签的格子时，这一行算一次（几座建筑给同一个标签也只算一次）。能写的和带 `tag` 的守城行一样：`give` 开场给守军或来犯的敌人几层状态标签，`do` 里的治疗、清标签、多拿残骸；另外 `do` 可以写 `{"verb": "modify", "what": "surge", "bp": …}` 改这一场敌袭的强弱（万分比，和街区政策的同一种修正，乘在敌袭的倍数上）。

```json
{"id": "defend_watched", "at": "defend", "mark": "watched", "give": {"tag": "fortify", "n": 1, "to": "defenders"}}
{"id": "defend_lit", "at": "defend", "mark": "lit", "do": [{"verb": "modify", "what": "surge", "bp": -1000}]}
```

`mark` 只能写别处给来的地块标签（在 `plot_marks` 里声明过的：占领、迷雾是规则留下的，没有“谁给的”可记），内容校验会拦；`tag` 和 `mark` 二选一。别的规则要读它，用条件式 `{"read": "plot", "tile": "H7", "id": "watched", "at_least": 1}`（这一格有没有这个地块标签，事件留下的和别处给来的都算）。

**引擎怎么读**：`Cycle::given_marks(tile)` 列出这一格从别处得到的地块标签和给它的建筑那一格（只算我们的、没告急的格子上正在用的建筑），`Cycle::has_mark` 把留下的和给来的合起来问；条件式的 `plot` 读它。守城时 `reactions::marked_rows` 挑出被打的那一格带着的标签所对应的行，`field::muster` 把它们排在建筑入场的行后面、记在给这个标签的最近那座建筑名下；开场给的标签和每波之间的事照守城行的老路走（`field::stage`），`modify surge` 由 `field::foes` 乘进敌袭的倍数。预测和实战都走 `defense::surge_setup` 这一条路，所以一致。客户端：局面数据格子的 `given_marks` 每项带 `rows`（读它的守城行），守城入场名单（`muster`）、建造列表的 `defend` 里有这些行（行上带 `mark`、`mark_name`）；网页的格子面板、入场名单、建造列表，文字版的局面、词条卡、`info` 的设施表都列出来。

**要一起做的**：新的地块标签先在 `plot_marks` 里声明、写名字；读它的行写名字（`locales/<语言>/content.json` 的 `reaction.<id>.name`）；评估工具里有指标 `defend.mark.share.<标签>`（打到带这个标签的格子上的敌袭占几成），机器人守城时会在缺这个标签的、要失守的格子旁边造给它的建筑（`evalkit/src/bot/mod.rs` 的 `fortify`，按建造列表里带 `mark` 的守城行挑，不点名字）；改了数跑 `eval run` 和 `eval review`。

**实例**：瞭望点在两格内给“警戒”，路灯在一格内给“点亮”（`engine/content/facilities.json`）；读的一方是 `reactions.json` 的 `defend_watched`（守军开场多一层固守）和 `defend_lit`（敌袭弱一成）。数值是占位。测试 `engine/tests/plot_marks.rs`（有警戒才多固守、拆了路灯敌袭恢复、预测和实战一致、局面数据列出作用）；给的一方的最小例子是测试叠加层里的 `test_lamp`（`engine/tests/space.rs`）。

## 街区政策

**是什么**：街区定下的一条政策，改这个街区的玩法：街区里某种建筑多产少产、某种资源多产少产、人才积累快慢、开一条街区的规则开关（例：共居）；也可以带守城句式和招人特质。

**怎么写**：两半，和“给本街区”是一回事，给的一方是政策。

1. 政策：在 `world.json` 的 `policies` 里写一条，给本街区一个名字（类别标签，名字在 `locales/<语言>/engine.json` 的 `cat.<名字>.name`）。守城句式写 `defence`，招到的人带的特质写 `recruit_trait`。

```json
{"id": "market_day", "gives": [{"give": {"cat": "market_day"}, "to": {"space": "district"}}], "defence": [{"when": "always", "who": "side", "do": [{"verb": "modify", "what": "surge", "bp": 500}]}]}
```

2. 效果：在 `reactions.json` 里写 `"at": "district"` 的行，`tag` 是政策给的名字。能写的结果：
   - 产出：`{"verb": "modify", "what": "output", "bp": …}`，只改一种资源加 `"res": "scrap"`，只对一种建筑在行上写 `"on": "<设施 id>"`；
   - 人才积累：`{"verb": "modify", "what": "talent", "bp": …}`；
   - 规则开关：`{"verb": "switch", "rule": "cohabit"}`（共居：挨着裂隙的民居不减信任反而加，数在经济里）。

```json
{"id": "market_day_scrap", "at": "district", "tag": "market_day", "do": [{"verb": "modify", "what": "output", "res": "scrap", "bp": 2000}]},
{"id": "night_watch_workshop", "at": "district", "tag": "night_watch_society", "on": "workshop", "do": [{"verb": "modify", "what": "output", "bp": -5000}]}
```

行的名字写在 `locales/<语言>/content.json` 的 `reaction.<id>.name`，政策的名字和说明照旧是 `policy.<id>.name`、`policy.<id>.desc`。

**引擎怎么读**：`mech::reactions::district_gifts` 把街区里建筑给的和街区政策给的名字列在一起；经济读 `district_output`（产出，政策给的一份不按等级放大）、`district_talent_bp`（人才）、`district_switch`（开关）。定政策时“共居要挨着裂隙”问的是政策会不会开共居（`reactions::opens`），不看政策 id。固定地图能限定可选的政策（`maps.json` 的 `policies`）。

**要一起做的**：新政策要跑 `eval run` 看数；机器人（`evalkit/src/bot/districts.rs`）会挑政策；词条里政策的说明（`policy.<id>.desc`）写清楚它做什么。

**实例**：现有四个政策（`engine/content/world.json` 的 `policies`）和读它们的四行（`reactions.json` 的 `night_watch_workshop`、`market_day_scrap`、`apprentice_talent`、`cohabit_rift`）；测试 `engine/src/mech/reactions.rs` 的 `a_policy_gives_its_district_a_name_the_district_rows_read`。
