# 月蚀王庭美术生产流程

当前游戏使用 G 版。头像、静态全身、纸娃娃动作帧和物件都在 48 × 48 像素画布上交付。原稿与实际生成请求一起保存。重发提示词会有随机差异，改色、调整采样和检查回归都从保存的原稿开始。

> 母图不在仓库里（#635）：`court48/` 下的生成母图、原始出图和参考图（单张超过 100 KB 的 43 张，约 82 MB）放在项目文件夹 `incremental-lab/tower/court48-masters/`，清单和校验值在 [masters.sha256](court48/masters.sha256)。游戏构建（`web/build.py`）不用它们。
>
> 美术脚本（`npm run` 的各项）先过 [masters.cjs](court48/masters.cjs)（#642）：母图齐了照常跑；缺了而环境变量 `COURT48_MASTERS` 指向 `masters.tar` 所在目录（或 `masters.tar` 本身），先解包、验哈希再跑；两样都没有就打印“跳过”、退出码 0。`.gitignore` 挡住母图，不会再提交。
>
> ```sh
> export COURT48_MASTERS=/path/to/court48-masters   # Windows：set COURT48_MASTERS=D:\court48-masters
> npm run masters                                   # 只还原、检查
> ```
>
> 游戏只读 `web/`：运行要的脚本和数据（动作骨架、战斗适配、头像、舞台、名录、槽位表）由 `npm run release` 从这里拷进 `web/company48/`，同时重写发布清单 `web/company48/manifest.sha256`（发布件和运行脚本的 sha256）。改了这些源文件、或用 `--publish` 重发了 `web/` 下的图，跑一次 `npm run release` 一起提交；`npm run publish:battle` 最后会自动跑。自动检查用 `node aurora/battle/release.cjs` 核对清单，源改了没发布、图换了没记清单都会拦。战斗面板的文字在 `locales/zh.json` 的 `ui` 下（`crew_*`、`dress_*`、`hat_*`）。

## 从名录到画面

```mermaid
flowchart TD
  A[玩法 ID 与角色外观表] --> B[锁定同一批参考图与提示词]
  B --> C[原始 PNG 和请求归档]
  C --> D[分格 找边 去背景 统一脚底]
  D --> E[按角色压色 保留暗线 从原稿恢复口部]
  E --> F[G 版头像与持装全身]
  F --> G[冒险者 身份与动作分层]
  F --> H[层主 部下 传说化身]
  C --> I[道具 图标 兽形和背景切图]
  I --> J[游戏图集]
  G --> J
  H --> J
  J --> K[离线 HTML 手机与桌面验收]
```

| 阶段 | 输入、约定和产物 |
| --- | --- |
| 角色名录 | 用 content/tower.json 的 ID 对齐 [第一卷](court48/src/cast.json)、[冒险者差分](court48/party/people.json) 和 [游戏槽位顺序](court48/treasury/layout.json)。同一人跨形态保留发色、饰品和主色。 |
| 生成 | [第一卷请求](court48/prompts/v1/requests.json) 保存 9 张母图的提示词和参考顺序。新批次始终对照已确认的参考图。头像用四分之三侧脸，全身朝右，约两头身，深紫轮廓，左上光，按整块明暗组织颜色。 |
| 分离 | [sample.cjs](court48/sample.cjs) 在预期行列附近找空隙，去掉绿底，按有效轮廓等比采样。头像长边 47 格，全身长边 43 格，脚底锚点 y=46。透明底物件按 alpha 裁边，长边 46 格。禁止从截图二次缩图。 |
| 压色与脸部 | [palette.cjs](court48/palette.cjs) 让头像与身体共用 62 色预算，手持与图标共用 40 色预算。[G 版规则](court48/faces/README.md) 保留眼睛与刘海，按角色从高清稿局部取回嘴线或齿缝。短线可只占一个像素，胡须和面甲保留。新面孔仍需校准取样框。 |
| 组装 | 先画空手身体，再叠手持和前景遮挡。第一卷 48 人在 out/g，冒险者另有 16 名差分。25 个身份共用一副骨架，按来袭、降服、收编、层主输出 83 套。头像沿用常态脸。装备和姿势见 [纸娃娃说明](court48/party/README.md)。 |
| 游戏分发 | [treasury](court48/treasury/README.md) 用第一卷持装图和四组新进阶形态拼守方，战斗图向左，头像保留原方向。基础兽形保留剪影。[王庭分层](court48/party/court.cjs) 从同一批源图分出骷髅兵、十种进阶人形和七位层主供换装。 |
| 页面 | web/court.py 将命名图块打包并复用相同像素，web/build.py 内嵌游戏图集、纸娃娃和背景。编队用全身，图鉴列表与成长卡用头像，详情用全身。界面从引擎读取进度，渲染不消耗战斗随机数。 |

## 重建与检查

在 prototypes/dungeon-tower 下运行。游戏构建只需要 Python 和 Pillow。美术校验另需 Node、npm，交互检查需要 Playwright 和 Chromium，可用 CHROME 指定浏览器。

```sh
cd art-draft/court48
npm ci --ignore-scripts
export COURT48_MASTERS=/path/to/court48-masters
npm run verify:game
npm run test:gallery
python3 ../../web/build.py
npm run test:party
cd ../..
node --test playtest/ten-minute.test.js
node playtest/court.js /tmp/court-review
node playtest/wardrobe.js /tmp/court-wardrobe
```

- verify:game 校对第一卷提示词、原图、图层合成、两卷面部、纸娃娃图集、三名定稿和静态游戏图集。校验模式不覆盖 web 下的素材。
- 检查 out/g/review.html 的头像与全身、out/g/evolution.png 的四组进阶、party/out/index.html 的换装与动作。party/out/fit.png 每行一个角色，左起为原装和九套职业装。重点看原尺寸的眼口、衣领衔接、轮廓漏绿、持物遮脸和脚底漂移。
- 试玩检查仓库与追踪是否独立、选择状态是否清除、图鉴头像是否对应全身、首次开箱与跨层上阵是否可用。进阶全览使用测试进度，游戏开局没有提前解锁。
- 确认变更后，按影响范围运行 node party/bake.cjs --publish、node party/court.cjs --publish 或 node treasury/bake.cjs --publish，重新构建和校验。历史请求引用的母图应按批次存档。淘汰试稿可从 Git 历史查找，不再进入构建或分发。
