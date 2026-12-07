# 基本界面部件（网页）

设计者 2026-12-07：界面先拆出基本部件以后复用，不是现在要什么做什么，也能保证风格一致（#399）。

- 部件在 `web/src/ui/kit/`，从 `web/src/ui/kit/index.ts` 一处导入。
- 预览页：网页地址后加 `?kit`（开发服务 `npm run dev` 后打开 `http://localhost:5173/?kit`）。每个部件和它的几种状态都摆在上面，摆在它在游戏里出现的那种底上。
- 外观全在 `web/src/style.css`，部件只拼那里已有的类，不带自己的颜色。所以换用部件前后外观不变；要改样子，改 `style.css` 里那个类，所有用到的地方一起变。改样子是设计决定，先问设计者。

## 规矩

1. 新界面先从 `kit/` 拿部件。这里没有的，先加进 `kit/`、在预览页摆一份，再用；不在页面里散写一套。
2. 部件只用样式变量（下面一节），不写颜色、层级数字。层级只从 `--z-*` 取（`docs/design-v2-ui.md` 第十三节）。
3. 文字照旧走 `t()`，部件不带文字；按钮、键上的说明（`aria-label`、`title`）由用的地方传进来。
4. 一个界面只有一个红色主按钮（`PrimaryKey`，见 `web/src/ui/primary.ts`）；其余用一般按钮。
5. 换用部件是重构：外观和行为不变。换完对照换前换后的截图，要逐像素一致。

## 样式变量

都在 `web/src/style.css` 的 `:root`，按组：

| 组 | 变量 | 用在哪 |
|---|---|---|
| 层级 | `--z-raise` … `--z-debug` | 一切 `z-index` |
| 器物贴图 | `--u-parch` `--u-stone` `--u-niche` `--u-seal` `--u-bone` | 九宫格边框（纸、石、凹槽、朱砂键、骨白键） |
| 基底 | `--edge` `--hard` `--seal*` `--bone*` `--gold` | 墨线、投影、朱砂、骨白 |
| 石面固定色 | `--stone-*` | 暗底的牌子、凹槽 |
| 纸面固定色 | `--paper-*` | 浅底的牌子 |
| 表面墨色 | `--bg` `--panel*` `--line*` `--ink` `--ink-2` `--ink-3` | 随所在表面变（见下） |
| 状态色 | `--good*` `--warn*` `--bad*` `--rift*` `--elec*` `--hazard*` `--tone-*` | 好、警告、危险、异界、电 |
| 牌子色 | `--chip-*` `--rar-*` | 实心牌子、稀有度 |
| 小队和标签 | `--squad-*` `--tag-*` `--tagfill-*` | 小队色、标签色点和标签牌 |
| 牌子尺寸 | `--chip-height` `--chip-font-size` 等 | 行内引用牌 |

两种表面：纸（羊皮纸、骨白，面板和卡片里）和石（暗底，地图上和栏里）。凡是自己铺底的类都登记在 `style.css` 的两张 `:where()` 名单里，登记了就拿到那种底的一整组墨色。部件里的子元素只用 `var(--ink…)`，同一个部件放在纸上、石上都看得清。新部件自己铺底的话，加进对应的名单。

## 部件

| 部件 | 类 | 用途 |
|---|---|---|
| `Button` | `.btn`（`primary` `ghost` `danger` `selected` `break`，`small`） | 一般按钮。`icon` 给字前图标 |
| `PrimaryKey` | `.bar-go`（`alt` 为旁边的次要键） | 底栏右下的红色主按钮 |
| `MoreKey` | `.bar-plus` | 底栏左边的“更多”键，开着是 × |
| `ActionBar` | `.actionbar` `.bar-text` `.bar-main` `.bar-sub` | 底栏操作条：“更多”键 + 标题、说明 + 主按钮；`tone` 为 good/warn |
| `MoreSheet` | `.more-sheet` | “更多”往上展开的一张（地块面板这类） |
| `Stepper` | `.stepper` | 数量加减 |
| `Chip` | `.chip`（`good` `warn` `bad`，`tiny`） | 状态牌。引用游戏里的东西用 `RefChip`（`Term.tsx`） |
| `Badge` | `.badge`（`ink` `hazard`） | 数字角标 |
| `RoundKey` | `.pill.round` | 顶栏圆键（暂停、信箱、待办） |
| `Card` | `.card`（`flat` `striped` `unseen`，`good` `bad`） | 一件东西的摘要卡 |
| `ListRow` / `ListButton` | `.list-item`（`small` `selected`） | 列表一行（队员、道具、建筑）；点了有事的用 `ListButton` |
| `Empty` | `.empty` | “还没有……” |
| `Tabs` | `.tab`，外框 `.work-tabs`（`row` 换成 `.op-tabs` `.squad-tabs`） | 换页的页签。面板顶上、人物页、小队都是这一种；`mark` 给名字前的色块（小队色） |
| `Segmented` | `.seg` | 同一页里切筛选、视角 |
| `Dialog` | `.scrim` `.dialog` | 要玩家停下确认的事；确认类直接用 `ConfirmDialog` |
| `NavBar` / `NavKey` | `.navkeys` `.nav-key` | 底栏导航方键，当前页朱砂 |
| `Section` | `.section` | 页面里的一块，带徽记标题（`kit/Layout.tsx`） |
| `Page` | `.page` `.page-head` | 整页：返回键、面包屑、标题（还在 `common.tsx`，它要用游戏状态；从 `kit` 转出） |
| `Bar` / `HpShieldBar` | `.bar` | 进度条、生命加护盾（`kit/Layout.tsx`） |

## 换用进度

1. 部件、预览页、本文档（#403）。
2. 按钮、页签、分段、列表行、卡片、状态牌、空状态（#403、#407）。
3. 底栏 `PrimaryKey`、`MoreKey`、`NavKey`，顶栏 `RoundKey`，小地图页面（#423）。
4. `App.tsx`、`Sheets.tsx`、`Term.tsx`、`common.tsx`；`Section`、`Bar`、`HpShieldBar` 搬进 `kit/Layout.tsx`。
5. 设计者 12-07 定：人物页页签（原 `.op-tabs button`）和小队页签（原 `.squad-tab`）统一成 `Tabs` 的样子。小队色改成名字前的色块；人物页页签图标摞在名字上面（面板窄，四个页签挤）。

没换的：类名靠表达式拼的（按条件加 `selected` 这类）、`Term.tsx` 里引用牌 `RefChip` 自己的牌子。这些由棘轮看着不再变多。

## 棘轮

`node audit/kit_ratchet.mjs`（在 `web/`，`scripts/check.sh` 跟着类型检查跑）：数 `web/src/ui/*.tsx`（不含 `kit/`）里散写的部件类名，和 `web/audit/kit_baseline.json` 比，哪个文件哪种变多就失败，提示该用哪个部件。换掉一些以后 `node audit/kit_ratchet.mjs --bless` 记新基线。

## 换用时对照

换的时候先在换前跑一次 `node audit/same_dom.mjs dump <换前文件>`（在 `web/`，约 4 分钟），换完再 dump 一次，`node audit/same_dom.mjs diff <换前> <换后>` 要全部相同。偶尔有一张头像没出完造成的不同，单跑那个场景（`--scenes <场景>`）再比一次。
