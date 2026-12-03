# 内容写法模板

每一类“东西给东西”的内容，数据怎么写、一段能直接抄的例子、现有内容里的实例。引擎里没有为某样内容写的代码（[实现规格](design-v2-tag-flow-impl.md) 第 0 节），所以新内容照这里写进 `engine/content/*.json` 和 `locales/` 就能用；写不出来的才去改引擎。每个模板在测试叠加层（`engine/tests/overlay/`）里留一个最小例子，由对应的测试守着，保证模板一直能用。

模板按实现的步骤陆续补，计划见实现规格第 11 节。

## 装备带技能

**是什么**：一件装备装上以后，宿主多出几个技能；卸下就没了。

**怎么写**：在 `world.json` 的 `equipment` 里给这件装备加一个 `skills`，列技能 id（技能本身照常写在 `skills.json`，文字在 `locales/<语言>/content.json`）。不写 `skills` 就是不带技能，现有装备都这样。

```json
{"id": "skill_charm", "icon": "equip-fork", "rarity": 1, "effects": [], "skills": ["baton_strike", "snap_shot"]}
```

**引擎怎么读**：读入时装备的技能进它自己的技能槽（主动技、反应技各一槽，按 `when` 是不是 `ordered` 分）。宿主能用的技能只问 `mech::attrs::skills_of`：先是宿主自己的技能槽，再是装进来的每样东西的技能槽，同名只算一次、按第一次出现的顺序。所以：

- 宿主自己也有的技能，装备再给一次也只算一个；卸下装备，宿主自己的那个还在。
- 战术指令可以用装备给的技能；装备卸下后指令还留着，战斗里轮到它时技能不在，就跳过这一条。
- 局面数据里，装备给的技能带 `from`（那件装备的引用），宿主自己的技能没有这个字段；文字版写“〔来自「名字」〕”，网页的队员技能页显示“来自”和装备的牌子。

**要一起做的**：新技能接进评估（`docs/balance-eval.md`“新系统怎么接入”），装备测价（`eval price --bless`）。

**实例**：正式内容里还没有；测试叠加层 `engine/tests/overlay/fitted_skills.json`，测试 `engine/tests/fitted_skills.rs`。

## 装备给宿主被动

**是什么**：装备装上以后，宿主带上它的被动（数值加成、伤害修正、反应技、规则开关……）；卸下就没了。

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

**引擎怎么读**：宿主带着什么由 `mech::carry` 算（向上一层：只到宿主，不到小队）。数值加成进属性流水线的“装着的东西给的”一步，其余的句式带着装备的 id 作来源进战斗。默认不给：只在定义自己身上的句式（测试叠加层里 `extras` 给的 `effects`）不传给宿主。

**要一起做的**：测价（`eval price --bless`）。

**实例**：现有全部装备（`engine/content/world.json` 的 `equipment`）；“没写给出的装备对宿主没有效果”的测试在 `engine/tests/carry.rs`。

## 组织向下给全队被动

**是什么**：组织持有的条令，给组织名下每一个能上场出战的人一条被动：出征的小队成员、驻守的人，守城时的民兵和总部守卫也算（它们站在被守的那一格）；装备、建筑不算。

**怎么写**：条令在 `doctrines.json` 里写 `effects`，读入时每一条都写成“从组织向下到头、只给能上场的”（`defs::of_doctrine`）：

```json
{"id": "my_drill", "icon": "wave", "rarity": 1, "effects": [], "gives": [
  {"give": {"passive": {"when": "always", "who": "own", "do": [{"verb": "modify", "what": "stats", "hp": 10}]}},
   "to": {"down": {"from": 1, "n": "end", "fighters": true}}}
]}
```

`from: 1` 是从条令所在容器的主人（组织）往下；`n: "end"` 是到头；`fighters: true` 只给有“可出战”块、出战方式是上场的。它是“向下到头”的条目，内容表里单列（`Content::gives_all_the_way_down`）。

**引擎怎么读**：拼好一场战斗以后，`attrs::hand_down` 让我方每个单位按“这场战斗的位置”问 `mech::carry` 从上面收到什么：数值加成进数值，其余的句式带“条令”来源进战斗。同一条被动几处给来只算一次。

**要一起做的**：测价（`eval price --bless`）。

**实例**：现有全部条令（`engine/content/doctrines.json`）；“条令给到小队成员、不给装备”的测试在 `engine/tests/carry.rs`。

## 敌方减益

**是什么**：我方持有的一样东西，让这场战斗里的每个敌人（每一波都算）带上一条被动。

**怎么写**：在持有它的定义上写给出，往哪传写 `{"foes": {"down": 1}}`（对面的队列，再往下一层：每个敌人）。来源管得着的是它所在容器的主人名下打的每一场：条令在组织的学说栏里，就是组织的每一场（出征、守城都算）。被动是给敌人的，句式里的“自己”是那个敌人。

```json
{"id": "my_spill", "icon": "wave", "rarity": 2, "effects": [], "gives": [
  {"give": {"passive": {"when": "tag_overflow", "who": "event", "do": [
     {"verb": "transfer", "mode": "move", "amount": "excess", "to": "peers", "pick": "fewest", "skip_full": true, "spill": true}]}},
   "to": {"foes": {"down": 1}}}
]}
```

这一句是：“我身上的标签加过上限时（`tag_overflow`，敌人自己听），把放不下的移给同一方这个标签最少、还没满的人，那边放不下的再溢”。

**引擎怎么读**：拼好一场战斗以后，`attrs::hand_to_foes` 问 `mech::carry::to_foes` 这一方的来源给对手什么，抄进每一波每个敌人的句式，来源记成给它的那个定义（条令就记作条令，日志照常写“「溢出」：……”）。同一条被动从几处给来只算一次（同一条条令持有两份，敌人也只带一条）。现在只执行“再往下一层”。

**要一起做的**：测价（`eval price --bless`）；`content.json` 的说明写清楚是敌人身上发生的事。

**实例**：条令“溢出”（`engine/content/doctrines.json` 的 `overflow`）；测试 `engine/tests/carry.rs` 的 `the_foes_get_what_is_given_to_the_foes_once_in_every_wave`、`engine/src/mech/verbs.rs` 的 `overflow` 一组。
