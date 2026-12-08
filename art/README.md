# 美术资产库

「界城」方向的新美术：夜靛底、黄铜、钟表、晶体、雾、混血异族。这里放资产和出图工具。风格规范见 `docs/art-style.md`；所有素材登记在 `art/registry.json`（`node scripts/art.mjs check`）。网页用的图是从 `out/` 拷到 `web/src/assets/` 的那一份。

## 立体像素（`parts/`、`recipes/`、`engine/artkit/`）

头像、建筑、反应图标用同一套做法：部件是一组**三维小形体**，不是平面像素。工具把配方里的部件拼成立体模型，转到配方给的角度，逐像素算受光、投影、角落遮蔽和右后方的冷色反光，再量化到 `palette.txt` 的五级色阶，最后描墨线。

```
node art/tools/render.mjs              渲染 recipes/*.json 全部配方 → out/<组>/<配方>.png + out/<组>.png（3× 和 1× 对照）
node art/tools/render.mjs <配方> …     只渲染这几个（预览写到 /tmp/art-preview.png）
```

渲染器是 Rust 写的 `engine/artkit`（`render.mjs` 调 `cargo run --profile fast -p artkit --example render` 算，自己只写 PNG 和总览图），全部配方几秒出完。同一份代码编成 WebAssembly（`web/src/art/pkg/`，`npm run wasm:art`）在网页里现算：**队员胸像（`portraits`、`member-details`）和棋盘上的小队、敌人棋子图（`board-busts`）网页按配方现算，不再引用 PNG**；`out/portraits/`、`out/board-busts/` 里的这些图留作对照，素材登记里按配方 id 登记（`portrait/<配方>`、`bust/<配方>`，`node scripts/art.mjs check` 查配方在不在）。同一个配方在出图工具和网页里逐像素一样：

- `cargo test --profile fast -p artkit`（`scripts/check.sh` 的 tests 一步也跑）把每个配方现算一遍，和 `out/` 里提交的 PNG 逐像素对照。
- 有意改了部件、色板或画法：重出图（`node art/tools/render.mjs`）、提交 `out/` 里变了的图，测试就跟着过。
- 改了 `engine/artkit/` 本身：网页要重编 `npm run wasm:art`（release）或 `npm run wasm:art:check`（快档）；`npm run wasm`、`npm run wasm:check` 都会顺带编它。
- 网页现算在后台线程里跑（`web/src/art/figures.ts`），算过的图存进本机（IndexedDB），键里带渲染器、色板、部件的指纹，任何一样变了旧图自动作废。

| 组（`recipes/<组>.json`） | 尺寸 | 角度 | 用在 |
|---|---|---|---|
| `portraits` | 48×48 | 侧转 28°、俯视 6° | 队员和敌人头像 |
| `buildings` | 32×32 | 侧转 38°、俯视 30° | 地图格（一格 32）和建筑列表 |
| `reactions` | 16×16 | 侧转 18°、俯视 18–30° | 反应图标，和现有 16×16 图标同尺寸 |
| `icons` | 16×16 | 侧转 24°、俯视 20° | 翻新的界面图标（外形沿用旧图标），配方 id 就是图标 id；出图后拷到 `web/src/assets/icons/`；第二批的部件由 `tools/icons-batch2.py` 生成 |
| `town` | 74×84（两格的 138×100；表情泡 24×24） | 和地块同一个镜头（侧转 45°、俯视 30°、放大 1.28） | 小镇按格拼的地板、墙、门、家具、表情泡；出图后拷到 `web/src/assets/town/` |

### 小镇的格子素材（`recipes/town.json`、`parts/town/`）

部件由 `art/tools/town.py` 生成（改了重跑它，再 `node art/tools/render.mjs`），配方直接写在 `recipes/town.json`。镜头和地块（`terrain` 组的 `slab-*`）一样，一格顶面是 64×32 的菱形。

- **锚点**：74×84 的图，格子中心（菱形顶面中心）在图里的 (37, 55)，和 74×60 地块的 (37, 31) 是同一个点往下挪 24 行。两格的家具（`prop-bed`、`prop-stall`）图是 138×100，两格交界的中点在 (69, 71)；不带 `-y` 的沿格子 x 方向摆，带 `-y` 的沿 y 方向。表情泡 24×24，正面看，尾巴在左下，放在小人头顶。
- **地板** `floor-*`：铺在石块上（先画 `slab-wild`，再画地板），相邻两块接缝是本色暗线。
- **墙**按格拼：墙格画一根柱子 `wall-<样式>-post`，四邻里是墙（或门）的方向各叠一段：`-e`（+x）、`-w`（-x）、`-s`（+y）、`-n`（-y），带 `-win` 的那段开一扇亮窗。画的顺序：`-w`、`-n`、柱子、`-e`、`-s`。墙格底下铺屋里的地板。墙不描墨线（`outline: none`），接得上不出缝。样式：`timber`（灰泥木框，另有民居色 `timber-cream`/`-rose`/`-sage`/`-mustard`，带窗的那段有花箱）、`brick`、`stone`、`plank`。
- **门** `door-<样式>-x`（墙沿格子 x 方向）/ `-y`，牢门 `jaildoor-x`/`-y`；门格对邻格算墙。门板开到 -y / -x 那边。
- **家具** `prop-*`：靠墙的（货架、祭坛）贴 -y 那边；长的（吧台、长椅、长凳、布告板）沿 x 摆，`-y` 是转过来的。


## 头像纸娃娃（`parts/doll`、`parts/person`、`parts/beast`、`parts/orb`）

队员和敌人都只做头像（头 + 颈 + 一点肩）。每个部件是一组**三维小形体**，不是平面像素：工具把配方里的部件拼成一个立体模型，转到四分之三侧面（脸朝画面左、迎着左上的光），逐像素算受光、投影、角落遮蔽和右后方的冷色反光，再量化到 `palette.txt` 的五级色阶，最后描墨线。所以明暗、头发在额头上的投影、帽檐下的暗部都是算出来的，同一个部件换种族、换颜色、换角度都对。

### 文件

| 路径 | 内容 |
|---|---|
| `palette.txt` | 色阶：每条五级，暗部偏夜靛、亮部偏暖；`shiny` 有镜面高光，`glow` 自发光 |
| `parts/<骨架>/<图层>-<名字>.json` | 部件 |
| `recipes/<组>.json` | 配方：`defaults` 是整组默认值（尺寸、骨架、角度），`items` 是各个配方 |
| `out/<组>/<配方>.png` | 渲染结果，透明底 |
| `out/<组>.png` | 整组预览：3× 和 1×，放在网页面板色上 |

### 骨架

骨架只是坐标约定，同一骨架的部件能互相拼。单位是像素，x 右、y 下、z 朝观众，画布中心是原点。

| 骨架 | 用途 | 关键位置 |
|---|---|---|
| `doll` | 队员（二次元 Q 版：大头、细颈、斜肩、手臂从肩出） | 颅心 (0,-7,-0.5)，眼 y≈-2，颈 y 3.5–10.5，肩心 (0,16.5,-1) |
| `person` | 人形敌人（路灯人、巡逻机傀）；队员换到 `doll` 前的旧头像 | 颅心 (0,-6,0)，眼 y≈-4.4，颈 y 2–12，肩心 (0,19.5,-1) |
| `beast` | 四足兽的头（犬） | 颅心 (0,-6,-2)，吻部朝 +z |
| `orb` | 浮游体 | 球心 (0,-3,0)，半径约 11.5 |

### 图层（文件名前缀）

`base` 地基 → `body` 头型和肩、楼体 → `outfit` 衣领肩部 → `face` 五官 → `hair` 头发 → `roof` 屋顶 → `head` 帽、盔、兜帽 → `gear` 眼镜、天线、口罩这类小件、烟囱 → `sign` 招牌和徽记 → `fx` 光环、火星。

形体之间的前后由三维位置决定，图层顺序只管“上色”：同一点上排后面的图层的上色盖住前面的。

### 换色槽

部件里的颜色写 `1`–`6`，配方的 `slots` 把它换成色阶名；也可以直接写色阶名（如 `leather`、`glass`）。

| 槽 | 约定 |
|---|---|
| 1 | 主色：衣服；兽毛；浮游体外壳 |
| 2 | 副色：领子、帽子、围巾 |
| 3 | 金属、晶簇、甲 |
| 4 | 皮肤（种族就靠它和 body 区分） |
| 5 | 头发、眉 |
| 6 | 眼睛；发光件用 `glow-*` |

### 部件格式

```json
{
  "note": "这件是什么、用了哪些槽",
  "shapes": [
    { "ellipsoid": [0, -6, 0], "r": [9, 10.5, 9.5], "mat": "4" },
    { "op": "sub", "sphere": [3.6, -4.6, 9.4], "r": 1.7, "blend": 1.2, "mirror": true },
    { "op": "paint", "ellipsoid": [0, 1.9, 8], "r": [2.4, 0.65, 3], "shade": -2, "on": ["4"] }
  ]
}
```

- 形体：`sphere`（r）、`ellipsoid`（r 三轴）、`box`（size 半边长、round 圆角）、`capsule`（[起点, 终点]，r 可写 [起, 终] 做锥）、`cylinder`（竖轴，r、h 半高、round）、`torus`（竖轴，R 大半径、r 管粗）、`octa`（八面体，r、tall 拉长，晶体用）。
- `rot`：[绕 x, 绕 y, 绕 z] 度数；`mirror`：左右各一个。
- `op`：不写是加上；`sub` 挖掉（眼窝、兜帽开口）；`isect` 取交；`paint` 不加体积，只给落在它里面的表面上色。
- `blend`：和本部件前面的形体圆滑接上（数越大接缝越软）。
- `pattern`：纹理，缝里的表面往里推一点，出图是一道暗线。`{"type": "rows"|"cols"|"planks"|"bricks"|"cobble", "p": 间距, "w": 缝宽, "L": 砖长, "o": 原点}`（毛衣罗纹用 `cols`）。
- 上色的参数：`mat` 换颜色；`shade` 在算出的明暗上加减几级（嘴缝、接缝用 -2）；`tone` 直接定死第几级；`on` 只画在这些颜色上（比如只画在皮肤 `4` 上，不会画到头发）。

### 配方

```json
{ "id": "human-medic", "rig": "person",
  "parts": ["body-human", "face-plain", "hair-bun", "outfit-medic"],
  "slots": { "1": "cloth-white", "2": "cloth-wine", "3": "brass", "4": "skin-dark", "5": "hair-black", "6": "hair-black" },
  "yaw": 28, "pitch": 6, "offset": 0 }
```

`yaw` 侧转角（默认 28°，兽头用 55° 露出吻部），`pitch` 俯视角（默认 6°），`offset` 镜头上下移（高帽子用负数）。

光和色调（都可以不写）：

- `steps: 3` 三级阴影（亮、中、暗，二次元的平涂感）；`cel: 数` 两级（低于这个亮度是暗）。不写是五级。也可以写在单个摆放的部件上。
- `ink` 墨线用哪条色阶（队员用 `ink-warm` 暖墨）；`outline: "sel"` 墨线改用挨着的那块颜色的最暗级。`outline: "none"` 不描外轮廓（按格拼的墙，相邻两格接缝处不出线）。
- `light` 主光方向（默认 [-0.62, -0.72, 0.55]）；`ambient`、`key`、`bounceK` 环境光、主光、反光的强度（默认 0.2、0.8、0.18）；`points` 点光源 `[{"at": [x,y,z], "k": 强度, "r": 半径}]`。
- `mood` 整张图的色调：`warm` 暖、`dusk` 傍晚、`cold` 冷、`toy` 玩具感。自发光的不混。
- `cut` 切面高度（模型坐标的 y，往下为正）：底座层以外的部件只留 y ≤ cut 的部分，底座照常。棋子半身像用它，身体不从底座里穿出来。

部件可以声明自己占住的空间 `covers`（写法和 `shapes` 一样，加、减、交都行，不带颜色）：配方 `parts` 里排在它前面的部件（先穿上的，底座除外）落进这块空间的部分一律切掉。帽子写帽檐以上那一截，头发就不会从帽顶穿出来；兜帽写“头周围减去脸前开口”；以后外套、护甲、配饰撞了同样处理。所以配方里部件按穿的先后排：身体、脸、头发、帽子、外套……后穿的盖先穿的。没写 `covers` 的部件不切别人。

部件也可以写成摆放：`{"p": "部件名", "at": [x,y,z], "s": 缩放, "yaw": 度数, "slots": {"1": "新色"}}`，一张图里同一个部件可以摆好几份（街区、小地图用）。

### 加部件

1. 想好骨架和图层，起名 `<图层>-<名字>.json`，名字直接说是什么（`head-top-hat`、`gear-respirator`）。
2. 在 `note` 写清楚用了哪些槽。
3. 往 `recipes/` 里对应的组加一个用到它的配方，跑工具看 `out/<组>.png`。1× 下要认得出来。

### 识别规则

- 种族先看轮廓和肤色：夜裔长尖耳、窄脸、红竖眼；晶裔头顶和肩上的晶簇；雾裔没有耳朵，颈肩散成雾团；发条机偶是黄铜球头、镜头眼、齿盘耳；回声体光滑无五官、眼睛发光。
- 职业看肩以下和头上：前卫钢肩甲加防暴盔；医护白大褂加十字；射手高领长大衣加围巾；邮差大檐帽、铜扣、邮包带；技师背带裤；术士高领深袍加发光吊坠。
- 敌人的“族”靠换色加一个头部件：同一只犬，黄铜角是机械族，晶刺是结晶族，线圈是电族。
- 发光只给眼睛、灯、能量，不要大面积用。

### 五官与画布规格

队员（12 个职业）和敌人现在都用 `doll` 骨架、五级阴影（不写 `steps`）、暖墨线；队员在家穿便服，出门做任务换职业服装（同一个配方 id 加 `-out`：`<职业>-out`、`<职业>-out-large`、`squad-<职业>-out`，#292）。棋盘棋子（`board-busts`）是 34×50 的半身像连齐胸底座（`base-plinth-high` 摆放部件 + `cut: 14`），敌人的底座换成锈色和黑（摆放部件的 `slots`）。小地图上的全身小人（`figures`，`fig-<名字>`，30×40，`yaw 22`、`pitch 18`、`zoom 0.66`）和棋子同一套部件和换色；帮派、敌军势力的小人和棋子是 `fig-gang-*`、`fig-soldier-*` / `foe-gang-*`、`foe-soldier-*`（#374）。下面说的是 `person` 骨架的规格。

回归初版 `9dbd275` 的 `48×48`（`zoom: 1, yaw: 28°, pitch: 6°`）圆雕胸像规格：靠三维布尔减法（`op: "sub"`）挖出真实凹陷眼窝承接眉骨投影，眼白采用克制灰调（`eye-white` `tone: 2`），不描浓黑眼线、不叠冗余眼皮与碎发条，保持干净的微缩棋子体块感。编队小卡直接用 `48×48`；详情页用 `member-details` 把模型另渲染成 `96×96`，不放大原 PNG。将该组各图放进 `art/out/portraits/`（保留 `-large` 文件名）。`board-busts` 按 `24×24` 单独渲染，对照棋盘建筑现在约 `30×30`，小一档；网页按配方现算，出的图放在 `out/board-busts/` 作对照。

## 建筑（`parts/building`）

全部 9 类建筑部件均自带石砌底座（消除落盘悬空感）。只做等轴一种视角（正交那一组已删）：

- **`recipes/buildings.json` → `out/buildings/`**：`size: 40, yaw: 45°, pitch: 30°, offset: 2`，常态立于 `2:1` 菱形格，切入街区规划时在客户端收拢为扁平菱形类别印章。
- 楼体部件：`body-hall` 厂房、`body-dynamo` 发电机、`body-clinic` 诊所、`body-lamppost` 煤气路灯、`body-tower` 瞭望塔、`body-stalls` 集市摊位、`body-archive` 档案馆、`body-house` 民居、`body-hq` 总部钟楼；屋顶、烟囱、电弧另做部件（`roof-sawtooth`、`gear-chimney`、`fx-arc`）。
- 配方 id 与网页设施 id 对齐（`fac-workshop`、`fac-housing`、`fac-archive`、`tile-hq` 等），接入时直接按 id 引用。
- 小地图营地建筑（#374，占位）：`camp-barricade` 路障、`camp-fire` 篝火、`camp-lookout` 瞭望点、`camp-tent` 医疗帐篷，部件 `body-camp-*`，没有石砌底座（直接贴在格子顶面）。

## 反应图标（`parts/token`）

反应是“两样东西碰在一起”，图标就画两件东西撞上：

- **标签反应**（短路、锁定、溃烂……）：左边一件、右边一件靠前，中间一颗白热火花（`fx-burst`）。每个标签一个固定形体，不只靠颜色：电击＝蓝色发光八面体，侵蚀＝带蚀坑的锈球，标记＝红色准星环，加固＝钢盾板，过载＝琥珀光球加铜环。左右各一份（`body-<标签>`、`gear-<标签>`），任意两两组合就是一个反应。
- **相邻加成**（工坊挨着集市……）：两栋小楼（`body-lot`、`gear-lot`，槽 1、2 是两个街区的颜色）之间一道青光（`fx-link`）。
- **同类叠加**（学术 ×2、×4……）：同色地块板摞起来（`body-stack-2`、`body-stack-4`）。
- **旧址**：石地基上一栋雾色旧楼虚影（`body-ghost`）。
- 配方 id 是 `react-<反应 id，下划线换成连字符>`。

## 16×16 图标（`../icons/`）

现有图标还是旧的“民防 × 锈蚀”风格（已弃用），格式和工具见 `icons/README.md`。翻新时改用这里的立体像素做法（像反应图标那样），排在头像之后。

## 3D 等轴地形、沉降圆章与像素九宫格 UI 贴图（`parts/terrain` & `out/ui`）

- **`recipes/terrain.json` → `out/terrain/`**：5 类 3D 石崖地块（`slab-dist1`、`slab-dist2`、`slab-wild`、`slab-rift`、`slab-fog`，`74×60`，顶面精确 `64×32` 2:1 等轴网格）、9 类街区规划沉降浮雕圆章（`tok-*`）、格缝正负铆钉（`pin-plus` / `pin-minus`）及 3D 火漆印章（`wax-seal`）。小地图地形覆盖层 `ov-water`（积水）、`ov-poison`（毒雾）、`ov-ruins`（废墟）只画顶面上的东西、不带石崖，和石崖同尺寸同锚点，叠在格子上用（#374）。
- **`out/ui/`**：同色板像素阶梯切角九宫格边框贴图（`parchment.png` 旧羊皮纸卷宗、`stone.png` 黑石铜钉条、`niche.png` 暗石肖像龛、`seal-btn.png` 朱砂按键、`bone-btn.png` 骨白按键）。
