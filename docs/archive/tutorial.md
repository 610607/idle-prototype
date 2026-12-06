# 旧教学关（已退役，2026-12-06）

设计者 2026-12-06：“原来的教学关留个备份，后面直接在大地图测试”（#287，配合 #263、#267）。旧教学关的四章早已搬进家地图开局（`maps.json` 的 `home`，9×9，中间 7×7 就是旧教学关那块），这次把旧教学关本身和只给它用的东西删掉，测试、轨迹、评估、巡检都改跑家地图。

## 备份在哪

删之前的最后一版在 `main` 的提交 **`6215417`**（2026-12-06，#327 合并后、#330 之前）。那一版里旧教学关是完整的：地图、四章编排、章末收束、带走一人一物、档案页、`tests/tutorial.rs`、`trace-tutorial.json`、`eval run --start tutorial`、`eval tutorial`。`main` 的历史不会改写，这个提交一直在。

找回某几个文件（在仓库根目录）：

```bash
git show 6215417:engine/content/maps.json > /tmp/maps-old.json      # 只看，不动工作区
git checkout 6215417 -- engine/tests/tutorial.rs                   # 拿回一个文件到工作区
git worktree add /tmp/old-tutorial 6215417                         # 整个旧版另开一个目录，能编能跑
```

整个旧版能玩：在上面那个工作区里 `cd web && npm run wasm:check && npm run dev`，地址后面加 `?map=tutorial`。

（本来想在这个提交上打一个 `archive/tutorial` 标签，代理不让推标签；设计者或有权限的人可以补一个：`git tag archive/tutorial 6215417 && git push origin archive/tutorial`。）

## 分两步做的

1. **#330**（`5fcd33e`）测试换到家：`tests/tutorial.rs` → `tests/opening.rs`；走法、标准录制、场景（`tutorial_start` → `home_start`，第二到第四章的场景）改跑家地图；`eval run --start tutorial` 删掉，四章的设计目标改读 `--start home`、门槛由 `home+greedy` 判；`trace-tutorial.json` 换成 `trace-opening.json`（同一段 70 秒，在家地图上），评估基线 `tutorial+greedy` 换成 `home+greedy`。
2. **这一步**删旧教学关：
   - 内容：`maps.json` 的 `tutorial` 地图删掉，家不再 `follows` 它，四章的编排直接写在 `home` 里（文字 key 从 `event.hint.tutorial.*`、`map.tutorial.goal.*` 挪到 `home` 下，内容不变）；`follows` 机制一起删；`start.json` 的 `tutorial_map`、`unlocks.json` 的 `tutorial` 档案和 `records` 删掉。
   - 机制：地图的 `ending`（章末）、`Cycle::script.ended`、组织的档案 `Org::records`、命令 `leave_map` 删掉；`SAVE_VERSION` 61，旧存档作废。
   - 界面：章末对话框（整张反应表、本轮成果、带走一人、封存一件）、章末提示条、档案页删掉；文字版的章末菜单、整张反应表、档案行删掉；带走、封存只能写 JSON（收束随机地图前用）。
   - 评估：`evalkit::tutorial` → `evalkit::opening`，`eval tutorial` → `eval opening`，`tutorial_walk.json` → `opening_walk.json`，检查步骤 `tutorial` → `opening`。指标 id `tutorial.*`、设计目标 `tutorial_chapter1`～`4` 没改名（改了要动登记表、目标和基线，意思不变就先不动）。
   - 场景 `chapter4_end` 和巡检里“章末弹窗”那一组删掉。

## 没删的

- 收束（`collapse`）、带走（`carry`）、封存（`seal`）：随机地图一局还在用（`eval run --cycles`），这几样留着。
- 设计文档 `docs/design-v2-tutorial.md`、`design-v2-stage3.md` 等写教学关的历史记录照旧，开头没改；相关的操作说明（`balance-eval.md`、`play-guide.md`、`llm-playtest.md`、`unlocks.md`）标了退役。
- v0.1 基线存档 `engine/eval/baseline-v0.1/` 里的 `tutorial+greedy` 不动（存档）。
