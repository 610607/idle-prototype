# 晨星小队 · 独立头模与 48 × 48 纸娃娃

本轮批量试作见 [远行者四人工作流](../expedition/WORKFLOW.md)。
这次试做弥拉和苏梨。第一步先看 `out/studio/index.html` 的独立头模。选择浅底，检查头顶、耳后、后脑下缘和下巴。展开「查看或下载独立头模原图」，可以看到去底的高清补图。再选戴发头部和整套试装，逐步检查鬓发、耳饰与衣领。切换面部会保留肤色和装备，恢复整套可查看原配。

## 从输入到交付

```mermaid
flowchart TD
    A[风格样图与光影规范] --> C[ImageGen 生成完整角色母图]
    B[头颈标定和衣装人台] --> C
    C --> D{母图缩小后是否仍能看清眼鼻唇}
    D -- 否 --> C
    D -- 是 --> E[保存请求与原图并冻结五官]
    E --> F[高清标注面部边界与遮挡关系]
    E --> G[生成独立整头、后发与衣领补图]
    F --> H[在高清坐标上确定各层归属]
    G --> H
    H --> I[头像 48 × 48 候选]
    H --> J[小人 48 × 48 候选]
    I --> K[评分并输出候选图]
    J --> K
    K --> L{原寸与放大复核}
    L -- 需要重画 --> C
    L -- 标注偏移 --> F
    L -- 保留 --> M[锁定网格、色阶和输入摘要]
    M --> N[导出整头与可替换图层]
    N --> O[按关节偏移组装动作]
    O --> P{完整性与交叉换装检查}
    P -- 不通过 --> F
    P -- 通过 --> Q[离线试装和原寸复核]
    Q -. 审定后 .-> R[接入游戏]
```

## 原画与分层

* 风格参考来自 `aurora/light-study/connected.png`，人台来自 `aurora/raw/team-sockets.png`。使用左上光，受光面、中间色、耳根到下颌的转折阴影应有足够面积。鼻下暗点与短唇线要分开。若缩小后只剩一块肤色，优先修改母图的光影和线宽。
* `aurora/studio/source/` 每一张 PNG 都有同名 JSON，引用路径以该 JSON 所在目录为准。先生成 `duo`，以它生成 `under` 和 `rear`，再以 `under` 生成 `cranium`。保存原始生成结果才能逐像素复现，重复发送提示词可能得到不同的图。
* `duo` 决定露出的五官与轮廓。无发胸像 `under` 只提供颈部与后领参考。独立头部 `cranium` 必须去掉颈部和衣领，轮廓闭合，四周留白。后发由 `rear` 补足遮挡处。前发、鬓发、发际阴影从母图拆出。弥拉的月牙夹和苏梨的头巾随发型切换，金耳环可单独开关。
* `rig.cjs` 的坐标以各自 887 像素方格左上角为原点。`layers.cjs` 按高清位置和颜色判定归属。头像与小人独立取样，每个视图内各层共享网格。每格在 5 × 5 个位置采样，去掉背景后按亮度取第 36 百分位附近的原色，避免均值模糊眼线。
* `visage` 为可见脸，`fill` 为整头补区。两者互斥，合起来须覆盖独立头模。裸头关闭发型遮挡。戴发时按后发、衣装和颈部、头部、发际投影、前发、鬓发、耳饰的顺序叠放，`safe` 保护五官。换肤使用八阶索引。原配保留母图面部的原色。小人与独立头模在合成后加一格外描边。

## 复现

在包含 `package.json` 的目录运行。仓库中该目录为 `prototypes/dungeon-tower/art-draft/court48`。只需 Node.js 20 以上和 pngjs 7。已有结果可离线查看。

```sh
npm ci
npm run workshop:studio
```

可选的浏览器测试另需 Playwright 与 Chromium。已经安装浏览器时可设置环境变量 `CHROME` 指向可执行文件。

```sh
npm install --no-save --package-lock=false playwright
npx playwright install chromium
npm run test:studio
```

| 输出，均在 out/studio 下 | 用途 |
| --- | --- |
| hd/*-head.png | 高清独立头模去底，保留 887 × 887 对位画布 |
| bust/*-head.png 与 doll/*-head.png | 两种比例的独立头部，透明底 48 × 48 |
| bust/ 与 doll/ 其他 PNG | 可见面、补区、各部件、索引、保护区、原始采样与组装图 |
| ranks.json、candidates.png | 每人每个视图 64 组候选及前六名预览 |
| manifest.json、checks.json | 取样参数、图层路径、色阶、动作和实测结果 |
| check.png、parts.png、index.html | 交叉试装、图层对照、离线复核页 |
| proof.png、view-*.png | 浏览器测试生成的原寸对照与页面截图 |

## 复核与换批

1. 输入摘要保存在 `sources.sha256`。新批次重新检查参考图和提示词后，在 `aurora/studio` 下执行下列前两条命令。先看候选图和 `ranks.json`，再将各视图的 [dx, dy] 写入 `selection.json`。本轮弥拉小人选择第二名，原因是下颌更清楚，嘴线更稳。其余三个视图采用第一名。
2. 选择完成后再执行最后一条命令锁定网格、色阶和标注，回到包根目录重建。浏览器与导出共用 `assemble.cjs`。这一批的人数、脸形边界、肤色阈值和服装手部区域已手工标定。换角色仍需重新标注并复核。

```sh
sha256sum source/*.json source/*.png ../light-study/connected.png ../raw/team-sockets.png > sources.sha256
node candidates.cjs
# 先复核并更新 selection.json
sha256sum sources.sha256 registry.json rig.cjs selection.json ../guide.cjs scan.cjs > review.sha256
```

3. 高清独立头和未描边的两种比例头部均检查四邻接连通、内部孔洞和裁边。另查头顶、后脑、下颌补区及导出文件。96 种搭配来自 2 张脸、3 种头发状态（含无发）、2 套衣装、4 种肤色和 2 种耳饰状态。每组测 3 帧头像、5 帧小人，检查五官、颈部接触、肤色索引和越界。
4. 两张默认头像逐像素还原母图直接采样。弥拉小人有两格后发被蓝披风遮挡，苏梨为零。几何检查无法评价神态与光影，需再看原寸和深浅底。动作仅用于观察关节与遮挡，当前仅有朝右三分之四视角，尚未接入游戏。
