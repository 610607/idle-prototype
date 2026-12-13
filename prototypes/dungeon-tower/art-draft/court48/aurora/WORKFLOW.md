# 地城冒险者 · 48 × 48 制作与发布

当前游戏使用六人原版。伊凡、莱雅、齐安、薇奥来自 四人母图（`expedition/source/quartet.png`），弥拉、苏梨来自 双人母图（`studio/source/duo.png`）。每人有独立的 48 × 48 头像和战斗小人。朝向由水平镜像处理。保留整脸的光影、嘴线和下颌轮廓，不单独重画眼睛或添加表情。

## 先选入口

| 目的 | 从仓库根目录开始 | 查看 |
| --- | --- | --- |
| 玩常规地城 | `cd prototypes/dungeon-tower` 后运行 `python3 web/build.py` | `dist/index.html`，沿用现有存档和解锁规则 |
| 对比头像和小人 | 进入下文的美术目录，运行 `npm run workshop:company` | `out/company/index.html`，可单独切换肤色、金环和无发状态 |
| 快速复核收编 | 在美术目录运行 `npm run workshop:battle` | `out/company/battle/game.html`，独立存档和预设开局 |
| 复核动作与装备 | 同上 | `out/company/battle/proof.png`，每行从头像到庆祝 |

常规地城需要 Python 3 和 Pillow。首次重建美术时还需要 Node.js 22 或更新版。

```sh
cd prototypes/dungeon-tower/art-draft/court48
npm ci
npm run workshop:battle
node aurora/battle/test.cjs
node aurora/battle/publish.cjs
```

最后一条只核对重建结果与游戏内资源。换了原图或采样后，先看原寸和动作图，确认通过再按下文发布。

## 从参考图到游戏

```mermaid
flowchart TD
    A[标准骨架和人台] --> B[ImageGen 完整角色]
    C[已选风格母图] --> B
    B --> D[独立完整头模和遮挡补图]
    D --> E[高清遮罩与连接点]
    E --> F[分别采样头像和小人]
    F --> G[48 × 48 图层与保护区]
    G --> H[按角色身份和服装组装]
    I[手持 披风 头饰] --> H
    H --> J[动作骨架与逐帧检查]
    J --> K[独立试玩]
    K --> L[发布到常规地城]
```

1. **留住生成起点。** 同名 PNG 和 JSON 一起保存。JSON 记录提示词和参考图相对路径。先从完整角色确定脸型、明暗、鼻尖和唇线，再要求生成未被头发遮挡的头模、完整后发和衣领。重建从已有 PNG 开始，无需调用 ImageGen。见[双人头模](studio/WORKFLOW.md)和[四人批次](expedition/WORKFLOW.md)。
2. **标定后采样。** 每个视图给整组图层共用一套坐标。分别标记近眼、远眼、鼻唇、耳根、下颌和领口。发型保留后发、前发、鬓角和遮挡关系。换发时只平移整组发片与对应掩码。发顶和长马尾须留出动作余量。光影过平、嘴鼻丢失时回查母图和采样位置。
3. **跨批组装。** 以角色的肤色色阶重建裸臂与颈部。单独检查无发头模、无头衣装和交叉换装。衣领和胸甲在头发后面仍须完整。两批合并逻辑在 [company](company/WORKFLOW.md)。该目录的 master、revised 是历史对照，默认选稿只用 quartet 和 duo。
4. **接入动作。** [标准骨架](../fitting/motion/standard.js)提供关节与挂点。战斗版按靴底拆分两腿，袖口和手跟随肘腕，后发跟随头部。五官保护区会挡住头饰越界的像素。近战、施法和拉弓沿用引擎已有事件。详见[实战工作流](battle/WORKFLOW.md)。
5. **核对身份。** 访客、牢房和收编单位通过 visitorId 关联。六套形象会循环使用，同职业多人各自保存穿戴。常规版保留原有稀有来客姓名。已有旧式换装记录的成员继续用原渲染器，恢复原装后可使用新版。试玩版的初始金币、商路和牢房只在 `--company` 构建中启用。

## 验证与发布

在美术目录运行。浏览器测试依赖 Playwright 和 Chromium，可用 CHROME 指定浏览器路径。

```sh
npm install --no-save --package-lock=false playwright
CHROME=/usr/bin/chromium npm run test:battle
```

当前基准为 2,016 套衣橱组合、216 张战斗版头像、79,920 帧动作和 333 帧职业事件。头饰和披风轮换抽样。复核时尤其注意刘海盖眼、鬓角缺口、颈部悬空、手持离手和换人后串装。自动检查无法评判神态和姿态。

有意更新选稿时，先把新批次的母图、请求、引用图、标定和选稿记录一起归档。核对 sources.sha256 与 review.sha256 里的变动，保留旧批次原始记录。待独立试玩通过后执行以下命令，再运行上面的完整测试。

```sh
npm run publish:battle
python3 ../../web/build.py
node ../../playtest/ten-minute.test.js
node ../../playtest/wardrobe.js
node aurora/battle/live.cjs
```

发布会写入 [web/company48](../../../web/company48) 下的 catalog.json、bust-parts.png 和 library.json.gz，再由 `release.cjs` 把运行脚本拷过去、重写 `manifest.sha256`（#642）。Python 构建只读 web/，构建时解压动作库，头像由浏览器按需组装。源文件、发布文件和清单一起提交，out、dist、试玩截图与依赖目录留在本地。批次登记表记录当时的试作状态，当前接入范围以[发布登记](battle/registry.json)为准。
