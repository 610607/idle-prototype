# 小地图的分层格式

设计者 2026-12-08 定：墙放在格子边上，小队进屋后房间前边的墙变矮（学 Elin）；地图层做成模块化、结构化的格式，以后加上界面就能当地图编辑器用（编辑器现在不做）。调研和取舍见 [小镇墙和家具摆放方案](https://claude.ai/artifact/6U6t9qMB1GivP1MPNiegvF)。素材的锚点和画法见 `art/README.md`“小镇的格子素材”。

这份是格式约定，美术线和功能线照它对接。引擎已按它实现（`engine/src/data/skirmish.rs`，小镇 `engine/content/skirmish.json` 的 `town`）；字段名以“引擎里的写法”一节为准。

## 一张图由哪几层组成

每层只是一张“放了什么、在哪”的清单，互不引用。编辑器以后就是对这几张清单增删改。

| 层 | 放在哪 | 一条记录 | 逻辑用不用 |
|---|---|---|---|
| 地面 `ground` | 每格一个 | 地板 id（`floor-grass`、`floor-plank`…） | 用：能不能走、地点 |
| 边 `edges` | 格子的北边 `n`（-y）或西边 `w`（-x） | 样式（`timber-rose`）+ 种类（墙、窗、花窗、门、牢门） | 用：两格之间能不能过、能不能看见 |
| 物件 `objects` | 每格最多一件（两格的占两格） | 素材 id、朝向 `n/w/s/e`、格内偏移 | 用：挡不挡路、是什么设施 |
| 挂件 `mounts` | 某格的北边或西边，必须有墙 | 素材 id | 不用（只是画面） |
| 地点 `places` | 一组格子 | 名字、组（`home` 等） | 用（现有的 places） |
| 人 `actors` | 格子 | 实体 | 用（局面里的实体，不写在地图里） |
| 外圈 `border` | 地图外几圈 | 只写圈数 | 不用：只画不进 |

一条边只记在一格上：房间前边（+x、+y）的墙记在屋外那一格的西边、北边。地图最右一列的东墙、最下一行的南墙记在外圈那一格上，外圈的格子只用来挂边。

## 引擎里的写法

`skirmish.json` 一张图在原来的 `w`、`h`、`rows`（墙 `#`、入口 `E`、路灯等地形）、`places`（`tag`、`at`、`to`）之外加这几层：

| 字段 | 写法 |
|---|---|
| `floor` | `{ "legend": { "g": "floor-grass", … }, "rows": [ … ] }`，每格一个字。上面表里的“地面”层；改名是因为视图里 `ground` 已经是“空地/墙/入口”。 |
| `edges` | `[{ "at": [x, y], "side": "n"/"w", "style": "timber", "kind": "wall"/"win"/"flower"/"door"/"jail" }]` |
| `objects` | `[{ "id": "keg", "at": [x, y], "face": "n", "off": [0, 0] }]`。`id` 是 `engine/content/props.json` 的 id（不带 `prop-`），画图用 `prop-<id>`；`props.json` 还给文字版的字，名字在 `prop.<id>.name`。 |
| `mounts` | `[{ "id": "torch", "at": [x, y], "side": "n"/"w" }]`，画图用 `mount-<id>-<n|w>`。 |
| `border` | 圈数。 |

视图（`SkirmishView`，网页 `types.ts`）原样带出 `floor`（每格的地板 id，按行）、`edges`、`objects`（多一个 `name`）、`mounts`、`border`，另加 `room`：每格在哪间房，0 是屋外，1、2……是被边围起来的屋子（门也算隔开）。小队站的那间 `room[at]` 前边的墙画矮的。

现在物件都不挡路（`props.json` 的 `solid` 还没接上）。

## 文件写法（最初的建议）

```json
{
  "size": [32, 24],
  "border": 4,
  "ground": { "legend": { ".": "floor-grass", "=": "floor-cobble", "#": "floor-plank" }, "rows": ["....", "..."] },
  "edges": [
    { "at": [3, 1], "side": "n", "style": "timber", "kind": "wall" },
    { "at": [4, 6], "side": "n", "style": "timber", "kind": "door" }
  ],
  "objects": [ { "id": "prop-keg", "at": [3, 1], "face": "n", "off": [0, 0] } ],
  "mounts": [ { "id": "mount-torch", "at": [1, 3], "side": "w" } ],
  "places": [ { "name": "tavern", "group": "home", "rect": [1, 1, 7, 5] } ]
}
```

- 边的种类：`wall`、`win`（亮窗）、`flower`（亮窗加花箱，只给民居外墙）、`door`、`jail`（牢门）。样式：`timber`、`brick`、`stone`、`plank`，民居 `timber-cream`、`timber-rose`、`timber-sage`、`timber-mustard`。
- 物件的 `face` 只给分朝向的东西（酒桶、箱子、炉子、祭坛、货架）；不写时按身后哪条边有墙自动选。长条的（吧台、长椅、长凳、布告板、篱笆）用 `x` / `y` 两种摆法，对应素材的有无 `-y`。
- `off` 是格内偏移，单位 1/8 格，每个方向最多 ±4。只改画面，前后遮挡仍按物件所在的格子算。

## 逻辑怎么读

- 能不能从 A 走到相邻的 B：两格的地面能走、B 里没有挡路的物件、A 和 B 之间那条边上没有墙、窗或关着的牢门（门能过）。斜着走要两条直角路线里至少一条通。
- 看不看得见：视线穿过的边上有墙、窗、门就挡；牢门的铁栅不挡。
- 挨着（说话、动手、碰面）：上下左右相邻，并且中间那条边过得去；隔着墙不算挨着。
- 房间：从一个室内格出发，不穿过墙、窗、门、牢门能到的室内格算一间。前边的墙 = 这间房在 +x、+y 两侧的外边。

## 画面怎么画

1. 先画所有格子（含外圈）的石块和地面，地面按 (x, y) 散列在三款里挑，外圈越往外越往暖暗紫（`#24161e`，页面底色同）混。
2. 再按格子 (x+y, x) 从后往前，每格依次画：北边和西边（缺的拐角补柱子），挂件，物件，人。两格的物件按靠前那格排。墙所在的格子是室内时，用这条边的 `inside` 图（素材目录里有的话）。
3. 小队在某间房里，或者观察模式看着某间房时：这间房前边的墙、门、柱子换成 `-low` 那张，挂在它们上面的挂件不画。

素材命名：`wall-<样式>-<n|w>[-win|-flower][-low]`、`door-<样式>-<n|w>[-low]`、`jaildoor-<n|w>[-low]`、`wall-<样式>-post[-low]`、`mount-<名>-<n|w>`、`prop-<名>[-<朝向>|-y]`。每件素材是哪一层、有哪些朝向和变体，查 `web/src/assets/town/catalog.json`（由 `art/tools/town_catalog.py` 从配方生成）。
