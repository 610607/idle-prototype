# 地表与地下 1 层试玩记录

## 切层与布置

在 Chromium 用 390×844 触屏视口和 1280×800 桌面视口，从三房岔路的同一份夜间存档开始。先选钉板，在可落牌的房间上滑动切层，再点背景里的房间或酒馆。两种尺寸都能看见前后两层，背层以 28% 不透明度合成。切层前后的楼梯落在同一屏幕坐标，两次操作后的游戏存档与开始时逐字一致。

- 手机上滑下楼、下滑上楼，短滑和横拖可平移。双指缩放后留一指继续拖、长按家具、从手牌拖宝箱到空房，都能完成原来的操作。
- 桌面滚轮双向切层，一串连续滚动只切一层。地图外的滚轮仍能滚动列表，Ctrl 或 ⌘ 加滚轮能缩放地图。
- 酒馆在入口后方的固定地块。从酒馆打开传闻再回地下，能选中具体房间。开天后夜间传闻操作收起。[手机地表与酒馆](phone-iso-tavern.png)

## 从岔路跟到钉板

种子 3，第 2 天开天前，把钉板放在入口左侧的房间。12 号来客的预演从入口走右支改为走左支。开天后，7 号来客在左房第一个槽位触发钉板。截取真实触发帧时，钉板底座仍在槽位，前排尖刺从来客鞋尖前方升起。复验同时对照了引擎发出的房号、槽位、目标来客和画面上的脚底坐标。[手机夜间摆卡](phone-iso-fork.png) · [手机白天触发](phone-iso-spike-frame.png) · [桌面三房岔路](desktop-iso-fork.png)

地表和地下共用现有冒险者四方向图。检查绘制时从图集中实际取出的帧，46 号来客从城外向右走，下楼后受惊，沿原路上楼，再往左走出城门。逐拍核对了转弯前后的方向，另用 60 号来客复查了地下四个方向。[两层四方向实帧](iso-four-directions.png)

## 性能抽样

共享 Chromium 环境中，用七个已开房间的存档连续横拖，按 4 倍 CPU 限速各测一轮。每帧地图绘制的中位耗时为鼠标 8.0 毫秒、触屏 9.7 毫秒，P95 分别为 40.9 和 51.2 毫秒。后台地形用了缓存，连续拖图仍会出现长帧。手机真机帧率待测。

## 复跑

在仓库根目录执行以下命令。网页测试需要 Python Playwright 和 Chromium。

```sh
cargo build --release --target wasm32-unknown-unknown --manifest-path prototypes/dungeon/Cargo.toml
python3 prototypes/dungeon/web/build.py
python3 prototypes/dungeon/playtest/iso_map_check.py
python3 prototypes/dungeon/web/forecast_check.py
```
