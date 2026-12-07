# idle-prototype

一个只给自己玩的挂机游戏原型：小队冒险加基地建设，一边夺回被异界渗透的街区，一边组织探索异界。最新设计是 [v1](docs/design-v1.md)，怎么玩见 [玩法说明](docs/play-guide.md)；之前的 [v0 设计定稿](docs/design-v0.md)、早期概念草案和调研都在 [docs/](docs/README.md) 里。

## 目录

- [engine/](engine/README.md)：v1 规则引擎（Rust）。所有决定结果的规则都在这里：棋盘、路线与驻守、敌袭与敌袭预报、人口与信任、队员与战斗、自动化、轮回。整数运算、种子随机，同一存档同一串命令在任何平台结果一致。编译成 WebAssembly 给网页用，以后用 UniFFI 给 iOS 用。
- [web/](web/)：v1 网页测试客户端（React + Vite）。只渲染引擎给的视图、把玩家操作作为 JSON 命令发回去，不自己算规则。「民防指挥所 × 锈蚀工业」暗色像素风；左栏是地图、潮汐时间带和待办，右侧宽工作区放格子、队员、街区、战报等详情页（可返回），小队路线画成地铁线。
- [icons/](icons/README.md)：共用的 16×16 像素图标（文本格式，界面按 id 读取）。内容数据只存图标 id。
- [locales/](locales/)：玩家看得到的全部文字，按语言分目录。
- [docs/](docs/README.md)：设计、计划、架构和评估文档。

## 运行网页客户端

需要 Node 22、pnpm、Rust（带 `wasm32-unknown-unknown` 目标）和 0.2.130 版的 `wasm-bindgen-cli`。编出来的 WebAssembly（`web/src/engine/pkg/`，美术出图的在 `web/src/art/pkg/`）不进仓库，先编一次再跑；改了引擎之后同样重编：

```bash
cd web && pnpm install && pnpm wasm:check && pnpm dev
```

`pnpm wasm` 是 release 档（编得慢、跑得快，试玩页用它）。

「总部 → 存档与调试」里可以快进 1 小时到 1 天，走的是和离线回来完全一样的模拟路径。
