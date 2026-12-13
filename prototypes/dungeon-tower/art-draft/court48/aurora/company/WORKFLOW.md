# 月蚀王庭 · 六人衣橱

双击打开 `out/company/index.html`。上方角色卡切换整套，下面的面部、发型、衣装、肤色和金环可分别更换。手机下滑时试装区会保留缩略图。保存搭配得到 JSON，导入后恢复服装和外观，预览回到整套待机。预览页离线运行，无需加载网络资源。

## 这次改了什么

* 六人默认使用上版原画。伊凡、莱雅、齐安、薇奥来自 aurora/expedition/source/quartet.png，保留原来的下颌、马尾和嘴线。弥拉、苏梨来自 aurora/studio/source/duo.png。两批均沿用原先各视图 8 × 8 的候选采样和固定坐标。
* 备选稿仅用于折叠的对照区。aurora/company/source 下的 revised.png 和 master.png 记录两轮试画，同名 JSON 保存 ImageGen 提示词和参考路径。备选稿采用 16 × 16 个网格位置，每格以 25 个点取样。只在新稿的唇部采用第 18 百分位的原色。备选稿输出在 out/company/four 下，不进入默认图集或搭配存档。
* 两批头像的近眼基准相差一格。换发时平移发型、遮挡掩码与耳饰。原版长马尾已经贴近画布边缘时，整组发型只在有空间的方向平移。小人采用相同发顶留白，避免抬头后描边超出画布。衣领上方与主发束分离的细小描边归还给衣装层。可在 `catalog.json` 中查看各角色的 collarEdits 索引，格子从左上角零起计数，每行 48 格。
* 角色仍为单一朝右视角。发饰跟随发型，金环独立。动作是待机、抬头、低头与简短踏步预览。游戏接入及完整动作见[实战工作流](../battle/WORKFLOW.md)。当前未接入 Spine。新母图仍要标定五官、鬓角和衣领，自动检查无法代替原寸美术复核。

## 输出

所有 PNG 采用透明底，展示板与试装截图除外。

| 文件 | 内容 |
| --- | --- |
| index.html | 内嵌图集和渲染代码的试装页 |
| board.png、comparison.png | 六人试装板与三人备选稿与原版对照 |
| bust.png、doll.png | 默认头像和小人，六人横排，每格 48 × 48 |
| *-heads.png | 独立头模，两种比例 |
| *-parts.png | 图层图集，列按角色，行按 catalog.json 的 files 对应项排列 |
| *-swap.png | 六行固定不同的脸，六列分别使用六套发型，衣装循环错开两位 |
| actions.png | 行按角色，列为待机、左步、待机、右步、抬头、低头。前四帧可循环 |
| renderer.cjs、catalog.json | 组装函数、外观和动作参数及图层顺序 |
| checks.json | 全组合测试统计和独立头模范围 |

配置用角色 ID 标记面部、发型及衣装来源，分别存入 face、hair、dress。hair 可为空。skin 从 0 到 3 依次为暖杏、浅桃、赤陶、栗棕。earring 为 gold 或空值。示例采用弥拉的面部、莱雅的发型、伊凡的衣装和栗棕色阶。

```json
{"version":1,"face":"mira","hair":"lyra","dress":"ivan","skin":3,"earring":"gold"}
```

## 复现与检查

在包根目录或仓库的 `prototypes/dungeon-tower/art-draft/court48` 中使用 Node.js 20 以上版本。原版双人和四人流程仍可分别执行，六人输出位于单独目录。

```sh
npm ci
npm run workshop:company
```

可选浏览器测试需要 Playwright 和 Chromium。已有本机浏览器时可设置环境变量 CHROME 指向可执行文件，省去下载浏览器的步骤。

```sh
npm install --no-save --package-lock=false playwright
npx playwright install chromium
npm run test:company
```

各批次的 sources.sha256 与 review.sha256 记录生成来源与选稿。截图不参与逐字节校验，系统字体和浏览器版本可能影响截图。

检查范围为 6 张脸 × 7 种发型状态（含无发）× 6 套衣装 × 4 种肤色 × 2 种耳饰状态，共 2,016 组外观。其中 1,600 组有来自另一批的发型、衣装或耳饰。每组验证 3 帧头像、5 帧小人，核对五官、头颈接触、衣装与小人画布边界。另对不随肤色变化的透明度轮廓检查 1,512 帧头像的连通性。导出的图层逐格回读，默认造型须与本轮两批各自的装配一致。
