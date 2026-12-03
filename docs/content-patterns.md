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
