# 地表与地下 1 层试玩记录

## 切层与布置

在 Chromium 用 390×844 触屏视口和 1280×800 桌面视口，从三房岔路的同一份夜间存档开始。先选钉板，在可落牌的房间上滑动切层，再点背景里的房间或酒馆。两种尺寸都能看见前后两层，背层以 30% 不透明度合成。切层前后的楼梯落在同一屏幕坐标，两次操作后的游戏存档与开始时逐字一致。

- 手机上滑下楼、下滑上楼，短滑和横拖可平移。双指缩放后留一指继续拖、长按家具、从手牌拖宝箱到空房，都能完成原来的操作。
- 桌面滚轮双向切层，一串连续滚动只切一层。地图外的滚轮仍能滚动列表，Ctrl 或 ⌘ 加滚轮能缩放地图。
- 酒馆在入口后方的固定地块。从酒馆打开传闻再回地下，能选中具体房间。开天后夜间传闻操作收起。手机地表与酒馆（`repo-media/dungeon-branch/prototypes/dungeon/playtest/phone-iso-tavern.png`）

## 从岔路跟到钉板

种子 3，第 2 天开天前，把钉板放在入口左侧的房间。12 号来客的预演从入口走右支改为走左支。开天后，7 号来客在左房第一个槽位触发钉板。截取真实触发帧时，钉板底座仍在槽位，前排尖刺从来客鞋尖前方升起。复验同时对照了引擎发出的房号、槽位、目标来客和画面上的脚底坐标。手机夜间摆卡（`repo-media/dungeon-branch/prototypes/dungeon/playtest/phone-iso-fork.png`） · 手机白天触发（`repo-media/dungeon-branch/prototypes/dungeon/playtest/phone-iso-spike-frame.png`） · 桌面三房岔路（`repo-media/dungeon-branch/prototypes/dungeon/playtest/desktop-iso-fork.png`）

地表和地下共用现有冒险者四方向图。检查绘制时从图集中实际取出的帧，46 号来客从城外向右走，下楼后受惊，沿原路上楼，再往左走出城门。逐拍核对了转弯前后的方向，另用 60 号来客复查了地下四个方向。两层四方向实帧（`repo-media/dungeon-branch/prototypes/dungeon/playtest/iso-four-directions.png`）

## 从选牌到回看

```mermaid
flowchart TD
    A[点选手牌] --> B{点到哪里}
    B -->|有空槽的房间地面| C[放下手牌]
    B -->|同名同级的家具| U[消耗手牌，原槽升一级]
    U --> H
    B -->|可挖地块| D[查看挖掘费用]
    D -->|再点同一地块| E[开房并继续拿着牌]
    E -->|点新房| C
    B -->|满房地面| F[选一个具体槽位]
    F -->|同名同级| U
    B -->|其他已有家具| G
    F -->|其他物件| G[查看该槽位的变化]
    G -->|决定替换| C
    G -->|另选一件| F
    C --> H[在地图上观察变化]
    H --> I[可选：点明日名单中的来客跟踪]
    H --> J[开天]
    I --> J
    J --> K[来客行走、触发家具、离场入账]
    K --> L[夜晚显示本日实收]
    L --> M[点收益逐人回看]
    L --> N[领取奖励]
    N -->|选牌前也可回看| M
```

触屏实测中，拿着宝箱挖房后点新房即可放置。六房已满时，点手牌会跳过空槽预演。点中同名同级家具，原槽升级；点中其他家具，可以先看该槽的替换结果。拖家具到空地会回原位，只有放进取回区才回到手牌。指定槽位的替换预演（`repo-media/dungeon-branch/prototypes/dungeon/playtest/phone-slot-preview.png`）

390×844 满房里，拿 1 级宝箱指向同级宝箱，原槽升至 2 级，旁边的钉板仍在原槽。还有同级副本时可以接着摆。手机原槽升级（`repo-media/dungeon-branch/prototypes/dungeon/playtest/phone-upgrade-slot.png`）

种子 1 的第一夜，单放宝箱没有联动提示。同房再放钉板后，预演记录同一来客先从宝箱携宝、随后失手，光弧从第一个槽连到第二个槽。开启系统的「减少动态效果」后仍有文字反馈，竖滑松手即可切层。390×844 视口摆牌前后，开天按钮的顶部均在 796 像素处。

种子 3 的首日，7 位来客共带来 4 魔力，加讨伐赏金 20，日结实收 24。用 ×1、×4、×16 自动播放，三次均在第 53 拍停在同一份首领奖励，三份引擎存档逐字段相同。可以在首领三选一里打开这份明细，回到原来的三张牌继续选；领完以后，底部收益入口可再次打开。首日收益与逐人明细（`repo-media/dungeon-branch/prototypes/dungeon/playtest/phone-day-ledger.png`）

## 性能抽样

共享 Chromium 环境中，用七个已开房间的存档连续横拖，按 4 倍 CPU 限速各测一轮。每帧地图绘制的中位耗时为鼠标 8.0 毫秒、触屏 9.7 毫秒，P95 分别为 40.9 和 51.2 毫秒。后台地形用了缓存，连续拖图仍会出现长帧。手机真机帧率待测。

本轮与 `29d9bb24` 交替复测，顺序为旧、新、新、旧。第 4 夜的同一份存档有六房、23 件家具。390×844 触屏视口，DPR 2，Chromium 以 4 倍 CPU 限速，地图横向往返拖动。下表取每轮 P95，再列出两轮的范围，单位为毫秒。

| 测量口径 | 旧版绘制 | 优化后绘制 | 旧版整帧 | 优化后整帧 |
| --- | ---: | ---: | ---: | ---: |
| 固定 780×1112 画布，只换地图绘制代码 | 21–31.7 | 3.1–3.5 | 50–83.4 | 33.4 |
| 使用各自完整界面 | 9.4–16.8 | 2.9–4.9 | 49.9–50.0 | 16.8–49.9 |

完整界面里，操作栏布局也改变了可见画布的高度，从 1112 降到 948 个物理像素。绘制计时只包含 JS 绘图调用；整帧取相邻画面间隔，受浏览器合成与调度影响。完整界面仍偶有约 50 毫秒的长帧。

## 复跑

在仓库根目录执行以下命令。网页测试需要 Python Playwright 和 Chromium。

```sh
cargo build --release --target wasm32-unknown-unknown --manifest-path prototypes/dungeon/Cargo.toml
python3 prototypes/dungeon/web/build.py
python3 prototypes/dungeon/playtest/iso_map_check.py
python3 prototypes/dungeon/playtest/drag_check.py
python3 prototypes/dungeon/playtest/stack_placement_check.py
python3 prototypes/dungeon/web/forecast_check.py
```

> 截图和参考图 2026-12-12 起不进仓库（#621），原样放在项目文件夹 `repo-media/dungeon-branch/` 下，路径和这里相同。
