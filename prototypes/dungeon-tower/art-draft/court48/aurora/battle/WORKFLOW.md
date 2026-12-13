# 月蚀王庭 · 六人地城试玩

常规版构建、角色来源和发布步骤见[制作与发布流程](../WORKFLOW.md)。本页说明如何在独立存档中复核实战。

用浏览器打开 `out/company/battle/game.html` 即可离线试玩。采用单独的存档键 `dicheng-company48-preview-v1`。如需保留进度，请使用同一个浏览器、文件名和目录。部分浏览器会限制本地文件写入存档。

## 试玩路线

开门后保持 1 倍速，第一位来客是银发的伊凡。进「同伴」可以看牢房，也能打开「六人演武」。收编伊凡后，在头像旁换装，再让他上阵。若已放满骷髅，点「第 1 层换人」后选择要调下的那一位，也可以花金币解锁格位。回到战场看同一个人从左向右走入，随后作为守军转身迎敌。

试验开局使用种子 1、500 金币、已通商路、空着的第二个部下位、钉板和传说修女。战斗仍按地城规则运行，改变布阵会影响结果。原型为六个形象循环分配来客编号，后续同名者加序号。演武里展示的职业搭配是示例，实战里的职业随来客生成。一人一套穿戴记录。脸、肤色与默认耳饰跟随身份，手持改变动作外观，战斗数值由引擎决定。

## 从母图重建

使用 Node.js 22 或更新版、Python 3 和 Pillow。在原型根目录执行以下命令。

```sh
cd art-draft/court48
npm ci
npm run workshop:battle
```

已有六人衣橱产物时，运行 `npm run battle:build` 可以只重建战斗版。常规 `python3 ../../web/build.py` 读取已发布的 `web/company48`，沿用常规开局和存档。

| 阶段 | 复用和检查 |
| --- | --- |
| 母图与采样 | studio、expedition、company 的请求、网格、遮罩与角色表留在 aurora 各自目录，母图按 art-draft 的说明从项目文件夹恢复。沿用 classic 的选稿。其他候选只作对照。 |
| 头像 | 从 bust-parts.png 按脸、发型和衣装合成，复用衣橱的 dresser 和 compose。头饰在最后绘制，避开五官保护区。 |
| 小人 | 先保留整脸、鬓角与前发的遮挡关系，后发另存。单独还原衣服、皮肤色阶与完整颈部连接块，再从鞋底、袖口等区域拆分。手臂由骨骼和衣料配色绘制。 |
| 动作与配件 | fitting/motion 的 standard、skeleton、rig 提供整数关节和帧轨迹。头饰来自 attachments/jade，披风来自 wings，手持来自游戏图集。施法、拉弓与近战走各自出手轨迹。当前为一个朝向加镜像。 |
| 游戏 | 用 visitorId 在访客、牢房和收编单位间找回形象。衣橱按单位保存。怪物和未参与试验的角色沿用游戏原渲染器。 |
| 复核图 | proof.png 每行依次为头像、待机、迈步、蓄力、出手、受击、倒地、庆祝。 |

## 验证

```sh
node aurora/battle/test.cjs
node aurora/battle/bench.cjs
npm install --no-save --package-lock=false playwright
CHROME=/usr/bin/chromium npm run test:battle
```

浏览器脚本使用本机 Chromium，可通过 CHROME 指定可执行文件。每个尺寸分别走一次自然俘获流程，另一次先补满队伍，测试换人、解锁格位、同职业换装隔离。后一项在首次自然收编后插入一名同职业俘虏作为测试数据。

测试按 6 张脸 × 6 个发型 × 6 套衣装检查 216 张未戴头饰的头像。战斗测试再遍历 10 种手持状态和 37 帧动作，共 79,920 帧。头饰和披风轮换抽样。逐帧检查受保护面部像素、颈部 3 × 3 连接区及画布边界，另对比 9 种职业共 333 帧的事件和时长。像素检查不能评判姿态与发型是否美观。性能脚本只统计未命中缓存时组装一帧所花的 CPU 时间。

## 人台关键帧与复核图

[标准骨架](../../fitting/motion/standard.js) 定义 15 个关节。近臂、远臂各有肘，前腿、后腿各有膝。改姿势时先改 `keys`，再查 `sequence` 的插值和脚底接触。每行从左到右为胸口、骨盆、后膝、前膝、后脚、前脚、近肘、近手、远肘、握点偏移、肩斜度、披风摆幅。侧卧时握点用绝对坐标。

| 动作 | 关键姿势 | 播放采样数 |
| --- | --- | --- |
| 待机 | rest、inhale | 6 |
| 迈步 | stride、pass、reach、cross | 8 |
| 蓄力、出手 | gather、strike、recover | 共 8 |
| 受击 | recoil | 4 |
| 倒地 | buckle、fallen | 4 |
| 庆祝 | crouch、cheer | 7 |

14 个姿势复用原有 37 帧时钟。蓄力是 attack 的前段，单独复核时往返播放。各职业的出手事件仍由原轨迹触发。倒地第 2、3 帧（从 0 数）为侧卧，头和帽子一起转，四肢单独定位。复核时检查手指是否贴住握点、披风是否随肩起伏、触地时五官和脚尖是否完整。

在改动作前留一份对照。下面两步之间修改美术并重建。快照目录每次换新，避免覆盖原片。

```sh
node aurora/battle/loops.cjs /tmp/court48-before
COURT48_COMPARE=/tmp/court48-before npm run battle:build
```

`out/company/battle/` 下的 proof.png 旁有七组 1 倍和 3 倍 GIF。指定对照目录还会生成 comparison.gif（上旧下新）和 comparison.png（每人左旧右新）。动图统一用每组调色板，逐像素检查用 PNG 或原始帧。对照图和试玩截图放项目文件夹，不提交。

## 手修单帧

先跑一次完整构建。例如给伊凡的出手帧加笔。

```sh
node aurora/battle/overlays.cjs ivan attack 4
npm run battle:build
node aurora/battle/test.cjs
```

- 命令依次接收角色、动作、从 0 开始的帧号，后面可追加 `gear hat cape hair outfit`。默认使用复核图穿戴。换发或换装时指定角色表中的来源 ID。
- 将输出目录的 `*.source.png` 作为参照。只在 `aurora/battle/overlays/` 下的同名透明图上补画，保持 48 × 48。PNG 和 JSON 一起提交。完全透明处保留原像素，半透明处按透明度叠加。相同角色和穿戴共用补画。
- JSON 记录无特效、未补画的源帧 RGBA 的 SHA-256。构建时检查，变化时报“覆盖层过期”。再次执行创建命令只刷新参照，不覆盖已有补画或哈希。逐像素核对并调整补画后，手动更新 JSON 的 sha256 再构建。删除补画时同时移除 PNG 和 JSON。
- 构建只打包非透明像素。运行时在头饰、描边和动作特效完成后叠加，浏览器不读取源图或计算哈希。

## 计时

完成完整构建并装好 Playwright 后执行 `node aurora/battle/timing.cjs`。结果写到 `out/company/battle/timing.json`，示例见[伊凡实测](timing.json)。从现成四人母图、标定和选稿开始，重走采样、切层、组装、打包，直到 Chromium 打开试玩页，伊凡入场并截图。双人批次复用已生成的部件。单人采样与切层时间已计入四人批次，勿重复相加。
