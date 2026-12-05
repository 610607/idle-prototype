# 评估报告

目标：`eval/goals.json`（24 条）。门槛只由 greedy 判，其他人格超出区间记为观察。

| 运行 | 种子 | 小时 | 补丁 | 版本 | 基线 |
|---|---|---|---|---|---|
| greedy | 8 | 168 | - | 72ce4b82 | `eval/baseline/greedy.json`（版本 95ed0884，8 个种子 × 168 小时） |
| explorer | 8 | 168 | - | 72ce4b82 | `eval/baseline/explorer.json`（版本 95ed0884，8 个种子 × 168 小时） |
| builder | 8 | 168 | - | 72ce4b82 | `eval/baseline/builder.json`（版本 95ed0884，8 个种子 × 168 小时） |
| turtle | 8 | 168 | - | 72ce4b82 | `eval/baseline/turtle.json`（版本 95ed0884，8 个种子 × 168 小时） |
| scholar | 8 | 168 | - | 72ce4b82 | `eval/baseline/scholar.json`（版本 95ed0884，8 个种子 × 168 小时） |
| tactician | 8 | 168 | - | 72ce4b82 | `eval/baseline/tactician.json`（版本 95ed0884，8 个种子 × 168 小时） |
| tutorial+greedy | 8 | 72 | - | 72ce4b82 | `eval/baseline/tutorial+greedy.json`（版本 95ed0884，8 个种子 × 72 小时） |

**结论**：设计目标 **不过** 1，无法判断 3，未达（观察） 10，过 7；自检目标 无法判断 2，过 1；另有自动自检提示 7 条；没人用过的命令 12 个；和基线比显著变化 0 项。不过的门槛：tutorial_chapter2。

## 一、设计目标

### `week_cycle` 过 · 门槛

一局 2～3 天：参考玩家约 72 小时占满主流打法占得到的地（第 5 环以内加少许更深的），之后基本停住；第 5 环以后的深度留给爆发套路和跨局成长（依据：设计者 2026-12-05 定（#197，原来的“一轮约一周、进第 r 环约 4r(r−1)+1 小时”作废）；docs/balance-model.md“正式局的价格曲线”）

| 指标 | 人格 | 统计 | 值 | 区间 | 结果 | 基线 | 变化（90% 区间） |
|---|---|---|---|---|---|---|---|
| `owned.h168` | greedy | p50 | 133（8/8） | [-, 160] | 过 | 133 | 0 [0, 0] |
| `owned.h48` | greedy | p50 | 93（8/8） | [70, 110] | 过 | 93 | 0 [0, 0] |
| `owned.h72` | greedy | p50 | 123（8/8） | [100, 140] | 过 | 123 | 0 [0, 0] |
| `reach_h.r5` | greedy | p50 | 30.1（8/8） | [-, 48] | 过 | 30.1 | 0 [0, 0] |

### `combat_gate` 未达（观察） · 观察

（2026-12-05 起只观察：节奏改由经营控制，#197）下一环有一部分打得过、再下一环大多打不过，一轮里有墙要破（依据：docs/balance-eval.md 已定；docs/balance-model.md 反推）

| 指标 | 人格 | 统计 | 值 | 区间 | 结果 | 基线 | 变化（90% 区间） |
|---|---|---|---|---|---|---|---|
| `deep_win.h24` | greedy | p50 | 0.73（4/8） | [-, 0.30] | 未达（观察） | 0.73 | 0 [0, 0] |
| `frontier_win.h24` | greedy | p50 | 1（8/8） | [0.30, 0.80] | 未达（观察） | 1 | 0 [0, 0] |
| `payoff.frontier.margin.h120` | greedy | p50 | -（0/8） | [-, 1.50] | 无法判断 | - | - |
| `payoff.frontier.margin.h72` | greedy | p50 | 2.58（3/8） | [-, 1.50] | 未达（观察） | 2.58 | 0 [0, 0] |
| `payoff.wall.count` | greedy | p50 | 1（8/8） | [1, -] | 过 | 1 | 0 [0, 0] |
| `deep_win.h24` | explorer | p50 | 0（5/8） | [-, 0.30] | 过 | 0 | 0 [0, 0] |
| `frontier_win.h24` | explorer | p50 | 0.06（8/8） | [0.30, 0.80] | 未达（观察） | 0.06 | 0 [0, 0] |
| `payoff.frontier.margin.h120` | explorer | p50 | -（0/8） | [-, 1.50] | 无法判断 | - | - |
| `payoff.frontier.margin.h72` | explorer | p50 | -（0/8） | [-, 1.50] | 无法判断 | - | - |
| `payoff.wall.count` | explorer | p50 | 4（8/8） | [1, -] | 过 | 4 | 0 [0, 0] |
| `deep_win.h24` | builder | p50 | 1（5/8） | [-, 0.30] | 未达（观察） | 1 | 0 [0, 0] |
| `frontier_win.h24` | builder | p50 | 1（8/8） | [0.30, 0.80] | 未达（观察） | 1 | 0 [0, 0] |
| `payoff.frontier.margin.h120` | builder | p50 | -（0/8） | [-, 1.50] | 无法判断 | - | - |
| `payoff.frontier.margin.h72` | builder | p50 | 2.54（2/8） | [-, 1.50] | 未达（观察） | 2.54 | - |
| `payoff.wall.count` | builder | p50 | 1（8/8） | [1, -] | 过 | 1 | 0 [0, 0] |
| `deep_win.h24` | turtle | p50 | 0（7/8） | [-, 0.30] | 过 | 0 | 0 [0, 0] |
| `frontier_win.h24` | turtle | p50 | 0.75（8/8） | [0.30, 0.80] | 过 | 0.75 | 0 [0, 0] |
| `payoff.frontier.margin.h120` | turtle | p50 | 2.04（2/8） | [-, 1.50] | 未达（观察） | 2.04 | - |
| `payoff.frontier.margin.h72` | turtle | p50 | 0.74（4/8） | [-, 1.50] | 过 | 0.74 | 0 [0, 0] |
| `payoff.wall.count` | turtle | p50 | 1（8/8） | [1, -] | 过 | 1 | 0 [0, 0] |
| `deep_win.h24` | scholar | p50 | 1（4/8） | [-, 0.30] | 未达（观察） | 1 | 0 [0, 0] |
| `frontier_win.h24` | scholar | p50 | 1（8/8） | [0.30, 0.80] | 未达（观察） | 1 | 0 [0, 0] |
| `payoff.frontier.margin.h120` | scholar | p50 | -（0/8） | [-, 1.50] | 无法判断 | - | - |
| `payoff.frontier.margin.h72` | scholar | p50 | 2.58（3/8） | [-, 1.50] | 未达（观察） | 2.58 | 0 [0, 0] |
| `payoff.wall.count` | scholar | p50 | 0（8/8） | [1, -] | 未达（观察） | 0 | 0 [0, 0] |
| `deep_win.h24` | tactician | p50 | 1（5/8） | [-, 0.30] | 未达（观察） | 1 | 0 [0, 0] |
| `frontier_win.h24` | tactician | p50 | 1（8/8） | [0.30, 0.80] | 未达（观察） | 1 | 0 [0, 0] |
| `payoff.frontier.margin.h120` | tactician | p50 | 3.04（1/8） | [-, 1.50] | 未达（观察） | 3.04 | - |
| `payoff.frontier.margin.h72` | tactician | p50 | 2.40（3/8） | [-, 1.50] | 未达（观察） | 2.40 | 0 [0, 0] |
| `payoff.wall.count` | tactician | p50 | 1（8/8） | [1, -] | 过 | 1 | 0 [0, 0] |
| `deep_win.h24` | tutorial+greedy | p50 | 0（6/8） | [-, 0.30] | 过 | 0 | 0 [0, 0] |
| `frontier_win.h24` | tutorial+greedy | p50 | 0（8/8） | [0.30, 0.80] | 未达（观察） | 0 | 0 [0, 0] |
| `payoff.frontier.margin.h120` | tutorial+greedy | p50 | 没有这项指标 | [-, 1.50] | 无法判断 | - | - |
| `payoff.frontier.margin.h72` | tutorial+greedy | p50 | -（0/8） | [-, 1.50] | 无法判断 | - | - |
| `payoff.wall.count` | tutorial+greedy | p50 | 1.50（8/8） | [1, -] | 过 | 1.50 | 0 [0, 0] |

### `growth_in_cycle` 过 · 观察

局内有成长：研究是主线，一周能研究约 9 次，小队强度在一轮里明显变强；军械在后半周还有突破（依据：docs/payoff-pacing-research.md 八、一周骨架；docs/balance-model.md 研究时刻；docs/prototype-v2.md 军械）

| 指标 | 人格 | 统计 | 值 | 区间 | 结果 | 基线 | 变化（90% 区间） |
|---|---|---|---|---|---|---|---|
| `armory.breaks.h168` | greedy | p50 | 13（8/8） | [6, -] | 过 | 13 | 0 [0, 0] |
| `payoff.growth.power` | greedy | p50 | 3.97（8/8） | [1, -] | 过 | 3.97 | 0 [0, 0] |
| `payoff.research.ladder_gain` | greedy | p50 | 33.5（8/8） | [1, -] | 过 | 33.5 | 0 [0, 0] |
| `research.draws` | greedy | p50 | 19（8/8） | [9, -] | 过 | 19 | 0 [0, 0] |
| `armory.breaks.h168` | explorer | p50 | 13（8/8） | [6, -] | 过 | 13 | 0 [0, 0] |
| `payoff.growth.power` | explorer | p50 | 3.83（8/8） | [1, -] | 过 | 3.83 | 0 [0, 0] |
| `payoff.research.ladder_gain` | explorer | p50 | 37.5（8/8） | [1, -] | 过 | 37.5 | 0 [0, 0] |
| `research.draws` | explorer | p50 | 19（8/8） | [9, -] | 过 | 19 | 0 [0, 0] |
| `armory.breaks.h168` | builder | p50 | 13（8/8） | [6, -] | 过 | 13 | 0 [0, 0] |
| `payoff.growth.power` | builder | p50 | 3.95（8/8） | [1, -] | 过 | 3.95 | 0 [0, 0] |
| `payoff.research.ladder_gain` | builder | p50 | 41（8/8） | [1, -] | 过 | 41 | 0 [0, 0] |
| `research.draws` | builder | p50 | 19（8/8） | [9, -] | 过 | 19 | 0 [0, 0] |
| `armory.breaks.h168` | turtle | p50 | 13（8/8） | [6, -] | 过 | 13 | 0 [0, 0] |
| `payoff.growth.power` | turtle | p50 | 3.98（8/8） | [1, -] | 过 | 3.98 | 0 [0, 0] |
| `payoff.research.ladder_gain` | turtle | p50 | 44.5（8/8） | [1, -] | 过 | 44.5 | 0 [0, 0] |
| `research.draws` | turtle | p50 | 19（8/8） | [9, -] | 过 | 19 | 0 [0, 0] |
| `armory.breaks.h168` | scholar | p50 | 13（8/8） | [6, -] | 过 | 13 | 0 [0, 0] |
| `payoff.growth.power` | scholar | p50 | 3.97（8/8） | [1, -] | 过 | 3.97 | 0 [0, 0] |
| `payoff.research.ladder_gain` | scholar | p50 | 26.5（8/8） | [1, -] | 过 | 26.5 | 0 [0, 0] |
| `research.draws` | scholar | p50 | 19（8/8） | [9, -] | 过 | 19 | 0 [0, 0] |
| `armory.breaks.h168` | tactician | p50 | 13（8/8） | [6, -] | 过 | 13 | 0 [0, 0] |
| `payoff.growth.power` | tactician | p50 | 3.96（8/8） | [1, -] | 过 | 3.96 | 0 [0, 0] |
| `payoff.research.ladder_gain` | tactician | p50 | 28.5（8/8） | [1, -] | 过 | 28.5 | 0 [0, 0] |
| `research.draws` | tactician | p50 | 19（8/8） | [9, -] | 过 | 19 | 0 [0, 0] |
| `armory.breaks.h168` | tutorial+greedy | p50 | 没有这项指标 | [6, -] | 无法判断 | - | - |
| `payoff.growth.power` | tutorial+greedy | p50 | 4.10（8/8） | [1, -] | 过 | 4.10 | 0 [0, 0] |
| `payoff.research.ladder_gain` | tutorial+greedy | p50 | 41.5（8/8） | [1, -] | 过 | 41.5 | 0 [0, 0] |
| `research.draws` | tutorial+greedy | p50 | 21（8/8） | [9, -] | 过 | 21 | 0 [0, 0] |

### `hook` 过 · 观察

开局 1 小时内就有可感的收获（依据：docs/payoff-pacing-research.md 七、指标和候选区间）

| 指标 | 人格 | 统计 | 值 | 区间 | 结果 | 基线 | 变化（90% 区间） |
|---|---|---|---|---|---|---|---|
| `payoff.hook_h` | greedy | p50 | 0.01（8/8） | [-, 1] | 过 | 0.01 | 0 [0, 0] |
| `payoff.hook_h` | explorer | p50 | 0.01（8/8） | [-, 1] | 过 | 0.01 | 0 [0, 0] |
| `payoff.hook_h` | builder | p50 | 0.01（8/8） | [-, 1] | 过 | 0.01 | 0 [0, 0] |
| `payoff.hook_h` | turtle | p50 | 0.01（8/8） | [-, 1] | 过 | 0.01 | 0 [0, 0] |
| `payoff.hook_h` | scholar | p50 | 0.01（8/8） | [-, 1] | 过 | 0.01 | 0 [0, 0] |
| `payoff.hook_h` | tactician | p50 | 0.01（8/8） | [-, 1] | 过 | 0.01 | 0 [0, 0] |
| `payoff.hook_h` | tutorial+greedy | p50 | 0.06（8/8） | [-, 1] | 过 | 0.06 | 0 [0, 0] |

### `every_visit` 未达（观察） · 观察

每次回来都有东西可看：每 4 小时、每 8 小时回访一次，大多数回访窗口里有可感爽点（依据：docs/payoff-pacing-research.md 七、指标和候选区间）

| 指标 | 人格 | 统计 | 值 | 区间 | 结果 | 基线 | 变化（90% 区间） |
|---|---|---|---|---|---|---|---|
| `payoff.visit_hit.h4` | greedy | p50 | 0.69（8/8） | [0.80, -] | 未达（观察） | 0.69 | 0 [0, 0] |
| `payoff.visit_hit.h8` | greedy | p50 | 0.76（8/8） | [0.90, -] | 未达（观察） | 0.76 | 0 [0, 0] |
| `payoff.visit_hit.h4` | explorer | p50 | 0.55（8/8） | [0.80, -] | 未达（观察） | 0.55 | 0 [0, 0] |
| `payoff.visit_hit.h8` | explorer | p50 | 0.67（8/8） | [0.90, -] | 未达（观察） | 0.67 | 0 [0, 0] |
| `payoff.visit_hit.h4` | builder | p50 | 0.62（8/8） | [0.80, -] | 未达（观察） | 0.62 | 0 [0, 0] |
| `payoff.visit_hit.h8` | builder | p50 | 0.76（8/8） | [0.90, -] | 未达（观察） | 0.76 | 0 [0, 0] |
| `payoff.visit_hit.h4` | turtle | p50 | 0.77（8/8） | [0.80, -] | 未达（观察） | 0.77 | 0 [0, 0] |
| `payoff.visit_hit.h8` | turtle | p50 | 0.86（8/8） | [0.90, -] | 未达（观察） | 0.86 | 0 [0, 0] |
| `payoff.visit_hit.h4` | scholar | p50 | 0.62（8/8） | [0.80, -] | 未达（观察） | 0.62 | 0 [0, 0] |
| `payoff.visit_hit.h8` | scholar | p50 | 0.71（8/8） | [0.90, -] | 未达（观察） | 0.71 | 0 [0, 0] |
| `payoff.visit_hit.h4` | tactician | p50 | 0.69（8/8） | [0.80, -] | 未达（观察） | 0.69 | 0 [0, 0] |
| `payoff.visit_hit.h8` | tactician | p50 | 0.83（8/8） | [0.90, -] | 未达（观察） | 0.83 | 0 [0, 0] |
| `payoff.visit_hit.h4` | tutorial+greedy | p50 | 1（8/8） | [0.80, -] | 过 | 1 | 0 [0, 0] |
| `payoff.visit_hit.h8` | tutorial+greedy | p50 | 1（8/8） | [0.90, -] | 过 | 1 | 0 [0, 0] |

### `peaks_rise` 未达（观察） · 观察

爽点峰值不递减：后几天每天都有“大”爽点，最后一天有全轮的高潮（依据：docs/payoff-pacing-research.md 七、八）

| 指标 | 人格 | 统计 | 值 | 区间 | 结果 | 基线 | 变化（90% 区间） |
|---|---|---|---|---|---|---|---|
| `payoff.finale` | greedy | p50 | 0（8/8） | [0.50, -] | 未达（观察） | 0 | 0 [0, 0] |
| `payoff.gap_max_h.big.d4_7` | greedy | p50 | 112（8/8） | [-, 24] | 未达（观察） | 112 | 0 [0, 0] |
| `payoff.peak_rank` | greedy | p50 | -0.93（8/8） | [0, -] | 未达（观察） | -0.93 | 0 [0, 0] |
| `payoff.finale` | explorer | p50 | 0（8/8） | [0.50, -] | 未达（观察） | 0 | 0 [0, 0] |
| `payoff.gap_max_h.big.d4_7` | explorer | p50 | 129（8/8） | [-, 24] | 未达（观察） | 129 | 0 [0, 0] |
| `payoff.peak_rank` | explorer | p50 | -0.93（8/8） | [0, -] | 未达（观察） | -0.93 | 0 [0, 0] |
| `payoff.finale` | builder | p50 | 0（8/8） | [0.50, -] | 未达（观察） | 0 | 0 [0, 0] |
| `payoff.gap_max_h.big.d4_7` | builder | p50 | 110（8/8） | [-, 24] | 未达（观察） | 110 | 0 [0, 0] |
| `payoff.peak_rank` | builder | p50 | -0.92（8/8） | [0, -] | 未达（观察） | -0.92 | 0 [0, 0] |
| `payoff.finale` | turtle | p50 | 0（8/8） | [0.50, -] | 未达（观察） | 0 | 0 [0, 0] |
| `payoff.gap_max_h.big.d4_7` | turtle | p50 | 94（8/8） | [-, 24] | 未达（观察） | 94 | 0 [0, 0] |
| `payoff.peak_rank` | turtle | p50 | -0.99（8/8） | [0, -] | 未达（观察） | -0.99 | 0 [0, 0] |
| `payoff.finale` | scholar | p50 | 0（8/8） | [0.50, -] | 未达（观察） | 0 | 0 [0, 0] |
| `payoff.gap_max_h.big.d4_7` | scholar | p50 | 116（8/8） | [-, 24] | 未达（观察） | 116 | 0 [0, 0] |
| `payoff.peak_rank` | scholar | p50 | -0.95（8/8） | [0, -] | 未达（观察） | -0.95 | 0 [0, 0] |
| `payoff.finale` | tactician | p50 | 0（8/8） | [0.50, -] | 未达（观察） | 0 | 0 [0, 0] |
| `payoff.gap_max_h.big.d4_7` | tactician | p50 | 103（8/8） | [-, 24] | 未达（观察） | 103 | 0 [0, 0] |
| `payoff.peak_rank` | tactician | p50 | -0.91（8/8） | [0, -] | 未达（观察） | -0.91 | 0 [0, 0] |
| `payoff.finale` | tutorial+greedy | p50 | 0（8/8） | [0.50, -] | 未达（观察） | 0 | 0 [0, 0] |
| `payoff.gap_max_h.big.d4_7` | tutorial+greedy | p50 | -（0/8） | [-, 24] | 无法判断 | - | - |
| `payoff.peak_rank` | tutorial+greedy | p50 | -1（8/8） | [0, -] | 未达（观察） | -1 | 0 [0, 0] |

### `novelty_paced` 未达（观察） · 观察

新东西先密后疏但不断档：第 2、3 天还有新系统，后几天至少两条成长线在给爽点（依据：docs/payoff-pacing-research.md 三、七）

| 指标 | 人格 | 统计 | 值 | 区间 | 结果 | 基线 | 变化（90% 区间） |
|---|---|---|---|---|---|---|---|
| `payoff.lines.d4_7` | greedy | p50 | 3（8/8） | [2, -] | 过 | 3 | 0 [0, 0] |
| `payoff.novelty.d2` | greedy | p50 | 2.50（8/8） | [1, -] | 过 | 2.50 | 0 [0, 0] |
| `payoff.novelty.d3` | greedy | p50 | 0（8/8） | [1, -] | 未达（观察） | 0 | 0 [0, 0] |
| `payoff.lines.d4_7` | explorer | p50 | 3（8/8） | [2, -] | 过 | 3 | 0 [0, 0] |
| `payoff.novelty.d2` | explorer | p50 | 5.50（8/8） | [1, -] | 过 | 5.50 | 0 [0, 0] |
| `payoff.novelty.d3` | explorer | p50 | 0（8/8） | [1, -] | 未达（观察） | 0 | 0 [0, 0] |
| `payoff.lines.d4_7` | builder | p50 | 3（8/8） | [2, -] | 过 | 3 | 0 [0, 0] |
| `payoff.novelty.d2` | builder | p50 | 2（8/8） | [1, -] | 过 | 2 | 0 [0, 0] |
| `payoff.novelty.d3` | builder | p50 | 0（8/8） | [1, -] | 未达（观察） | 0 | 0 [0, 0] |
| `payoff.lines.d4_7` | turtle | p50 | 6（8/8） | [2, -] | 过 | 6 | 0 [0, 0] |
| `payoff.novelty.d2` | turtle | p50 | 6（8/8） | [1, -] | 过 | 6 | 0 [0, 0] |
| `payoff.novelty.d3` | turtle | p50 | 2.50（8/8） | [1, -] | 过 | 2.50 | 0 [0, 0] |
| `payoff.lines.d4_7` | scholar | p50 | 4.50（8/8） | [2, -] | 过 | 4.50 | 0 [0, 0] |
| `payoff.novelty.d2` | scholar | p50 | 5（8/8） | [1, -] | 过 | 5 | 0 [0, 0] |
| `payoff.novelty.d3` | scholar | p50 | 0（8/8） | [1, -] | 未达（观察） | 0 | 0 [0, 0] |
| `payoff.lines.d4_7` | tactician | p50 | 3（8/8） | [2, -] | 过 | 3 | 0 [0, 0] |
| `payoff.novelty.d2` | tactician | p50 | 6（8/8） | [1, -] | 过 | 6 | 0 [0, 0] |
| `payoff.novelty.d3` | tactician | p50 | 0（8/8） | [1, -] | 未达（观察） | 0 | 0 [0, 0] |
| `payoff.lines.d4_7` | tutorial+greedy | p50 | -（0/8） | [2, -] | 无法判断 | - | - |
| `payoff.novelty.d2` | tutorial+greedy | p50 | 4（8/8） | [1, -] | 过 | 4 | 0 [0, 0] |
| `payoff.novelty.d3` | tutorial+greedy | p50 | 0（8/8） | [1, -] | 未达（观察） | 0 | 0 [0, 0] |

### `defense` 过 · 门槛

防线大体守得住：来潮偶尔失守，内圈几乎不丢（2026-12-05 #197 去掉失守率下限：行军加快后守得住是常态）（依据：docs/balance-curves-research.md 目标表）

| 指标 | 人格 | 统计 | 值 | 区间 | 结果 | 基线 | 变化（90% 区间） |
|---|---|---|---|---|---|---|---|
| `surge_lost.all` | greedy | p50 | 0.02（8/8） | [-, 0.25] | 过 | 0.02 | 0 [0, 0] |
| `surge_lost.inside` | greedy | p50 | 0.00（8/8） | [-, 0.05] | 过 | 0.00 | 0 [0, 0] |
| `surge_lost.all` | explorer | p50 | 0.04（8/8） | [-, 0.25] | 过 | 0.04 | 0 [0, 0] |
| `surge_lost.inside` | explorer | p50 | 0.02（8/8） | [-, 0.05] | 过 | 0.02 | 0 [0, 0] |
| `surge_lost.all` | builder | p50 | 0.02（8/8） | [-, 0.25] | 过 | 0.02 | 0 [0, 0] |
| `surge_lost.inside` | builder | p50 | 0.01（8/8） | [-, 0.05] | 过 | 0.01 | 0 [0, 0] |
| `surge_lost.all` | turtle | p50 | 0.06（8/8） | [-, 0.25] | 过 | 0.06 | 0 [0, 0] |
| `surge_lost.inside` | turtle | p50 | 0.02（8/8） | [-, 0.05] | 过 | 0.02 | 0 [0, 0] |
| `surge_lost.all` | scholar | p50 | 0.03（8/8） | [-, 0.25] | 过 | 0.03 | 0 [0, 0] |
| `surge_lost.inside` | scholar | p50 | 0.01（8/8） | [-, 0.05] | 过 | 0.01 | 0 [0, 0] |
| `surge_lost.all` | tactician | p50 | 0.02（8/8） | [-, 0.25] | 过 | 0.02 | 0 [0, 0] |
| `surge_lost.inside` | tactician | p50 | 0.00（8/8） | [-, 0.05] | 过 | 0.00 | 0 [0, 0] |
| `surge_lost.all` | tutorial+greedy | p50 | 0.09（8/8） | [-, 0.25] | 过 | 0.09 | 0 [0, 0] |
| `surge_lost.inside` | tutorial+greedy | p50 | 0.02（8/8） | [-, 0.05] | 过 | 0.02 | 0 [0, 0] |

### `economy_flow` 未达（观察） · 门槛

资源有处花、不堆积：库存折合几小时收入，最长的“无事可花”不超过 4 小时（2026-12-05 #197：一局 2～3 天后主流打法停住、钱自然没处花，最长空档改为只观察）（依据：docs/balance-curves-research.md 目标表）

| 指标 | 人格 | 统计 | 值 | 区间 | 结果 | 基线 | 变化（90% 区间） |
|---|---|---|---|---|---|---|---|
| `spend_gap.max_h` | greedy | p50 | 76（8/8） | [-, 4] | 未达（观察） | 76 | 0 [0, 0] |
| `stock_h.scrap.h72` | greedy | p50 | 1.99（6/8） | [1, 10] | 过 | 1.99 | 0 [0, 0] |
| `spend_gap.max_h` | explorer | p50 | 55.5（8/8） | [-, 4] | 未达（观察） | 55.5 | 0 [0, 0] |
| `stock_h.scrap.h72` | explorer | p50 | 8.84（6/8） | [1, 10] | 过 | 8.84 | 0 [0, 0] |
| `spend_gap.max_h` | builder | p50 | 73.5（8/8） | [-, 4] | 未达（观察） | 73.5 | 0 [0, 0] |
| `stock_h.scrap.h72` | builder | p50 | 2.24（8/8） | [1, 10] | 过 | 2.24 | 0 [0, 0] |
| `spend_gap.max_h` | turtle | p50 | 50（8/8） | [-, 4] | 未达（观察） | 50 | 0 [0, 0] |
| `stock_h.scrap.h72` | turtle | p50 | 1.45（8/8） | [1, 10] | 过 | 1.45 | 0 [0, 0] |
| `spend_gap.max_h` | scholar | p50 | 58.5（8/8） | [-, 4] | 未达（观察） | 58.5 | 0 [0, 0] |
| `stock_h.scrap.h72` | scholar | p50 | 1.88（7/8） | [1, 10] | 过 | 1.88 | 0 [0, 0] |
| `spend_gap.max_h` | tactician | p50 | 60.5（8/8） | [-, 4] | 未达（观察） | 60.5 | 0 [0, 0] |
| `stock_h.scrap.h72` | tactician | p50 | 1.11（7/8） | [1, 10] | 过 | 1.11 | 0 [0, 0] |
| `spend_gap.max_h` | tutorial+greedy | p50 | 11.5（8/8） | [-, 4] | 未达（观察） | 11.5 | 0 [0, 0] |
| `stock_h.scrap.h72` | tutorial+greedy | p50 | 11.7（5/8） | [1, 10] | 未达（观察） | 11.7 | 0 [0, 0] |

### `three_lines` 未达（观察） · 观察

管理、防守、探索三项成果都有分量（2026-12-05 #197 起只观察：分数怎么偏归游戏层 / 内容层配置，见 eval-search 的读数）（依据：docs/balance-curves-research.md 目标表）

| 指标 | 人格 | 统计 | 值 | 区间 | 结果 | 基线 | 变化（90% 区间） |
|---|---|---|---|---|---|---|---|
| `share.defense` | greedy | p50 | 0.06（8/8） | [0.20, 0.45] | 未达（观察） | 0.06 | 0 [0, 0] |
| `share.exploration` | greedy | p50 | 0.08（8/8） | [0.20, 0.45] | 未达（观察） | 0.08 | 0 [0, 0] |
| `share.management` | greedy | p50 | 0.85（8/8） | [0.20, 0.45] | 未达（观察） | 0.85 | 0 [0, 0] |
| `share.defense` | explorer | p50 | 0.06（8/8） | [0.20, 0.45] | 未达（观察） | 0.06 | 0 [0, 0] |
| `share.exploration` | explorer | p50 | 0.05（8/8） | [0.20, 0.45] | 未达（观察） | 0.05 | 0 [0, 0] |
| `share.management` | explorer | p50 | 0.89（8/8） | [0.20, 0.45] | 未达（观察） | 0.89 | 0 [0, 0] |
| `share.defense` | builder | p50 | 0.07（8/8） | [0.20, 0.45] | 未达（观察） | 0.07 | 0 [0, 0] |
| `share.exploration` | builder | p50 | 0.08（8/8） | [0.20, 0.45] | 未达（观察） | 0.08 | 0 [0, 0] |
| `share.management` | builder | p50 | 0.85（8/8） | [0.20, 0.45] | 未达（观察） | 0.85 | 0 [0, 0] |
| `share.defense` | turtle | p50 | 0.06（8/8） | [0.20, 0.45] | 未达（观察） | 0.06 | 0 [0, 0] |
| `share.exploration` | turtle | p50 | 0.09（8/8） | [0.20, 0.45] | 未达（观察） | 0.09 | 0 [0, 0] |
| `share.management` | turtle | p50 | 0.86（8/8） | [0.20, 0.45] | 未达（观察） | 0.86 | 0 [0, 0] |
| `share.defense` | scholar | p50 | 0.07（8/8） | [0.20, 0.45] | 未达（观察） | 0.07 | 0 [0, 0] |
| `share.exploration` | scholar | p50 | 0.08（8/8） | [0.20, 0.45] | 未达（观察） | 0.08 | 0 [0, 0] |
| `share.management` | scholar | p50 | 0.85（8/8） | [0.20, 0.45] | 未达（观察） | 0.85 | 0 [0, 0] |
| `share.defense` | tactician | p50 | 0.07（8/8） | [0.20, 0.45] | 未达（观察） | 0.07 | 0 [0, 0] |
| `share.exploration` | tactician | p50 | 0.09（8/8） | [0.20, 0.45] | 未达（观察） | 0.09 | 0 [0, 0] |
| `share.management` | tactician | p50 | 0.85（8/8） | [0.20, 0.45] | 未达（观察） | 0.85 | 0 [0, 0] |
| `share.defense` | tutorial+greedy | p50 | 0.07（8/8） | [0.20, 0.45] | 未达（观察） | 0.07 | 0 [0, 0] |
| `share.exploration` | tutorial+greedy | p50 | 0.12（8/8） | [0.20, 0.45] | 未达（观察） | 0.12 | 0 [0, 0] |
| `share.management` | tutorial+greedy | p50 | 0.81（8/8） | [0.20, 0.45] | 未达（观察） | 0.81 | 0 [0, 0] |

### `city_on_the_route` 未达（观察） · 观察

城市是路线的一段：路线经过的己方建筑给的标签真的带进战斗，但不是每一仗都靠它（依据：docs/design-v2-one-vocabulary.md“4 路过场合”；docs/design-v2-city.md 六类途经效果。区间是第一版的估计：一成以下等于没人走建筑，一半以上说明路线离不开建筑、刷屏规则没起作用）

| 指标 | 人格 | 统计 | 值 | 区间 | 结果 | 基线 | 变化（90% 区间） |
|---|---|---|---|---|---|---|---|
| `pass.fight_share` | greedy | p50 | 0.03（8/8） | [0.10, 0.50] | 未达（观察） | 0.03 | 0 [0, 0] |
| `pass.n.guard` | greedy | p50 | 125（8/8） | [1, -] | 过 | 125 | 0 [0, 0] |
| `pass.n.works` | greedy | p50 | 256（8/8） | [1, -] | 过 | 256 | 0 [0, 0] |

### `city_holds_the_border` 未达（观察） · 观察

城里怎么摆影响边界守不守得住：来潮打来时旁边的建筑真的带着类别标签入场，给的标签真的碰出反应（依据：docs/design-v2-one-vocabulary.md“6 守城入场”。区间是第一版的估计：平均不到半座等于边界旁边没人放建筑，入场给的标签几乎碰不出反应说明给的不对路）

| 指标 | 人格 | 统计 | 值 | 区间 | 结果 | 基线 | 变化（90% 区间） |
|---|---|---|---|---|---|---|---|
| `defend.mark.share.lit` | greedy | p50 | 0.01（8/8） | [0.05, -] | 未达（观察） | 0.01 | 0 [0, 0] |
| `defend.mark.share.watched` | greedy | p50 | 0.29（8/8） | [0.05, -] | 过 | 0.29 | 0 [0, 0] |
| `defend.muster.per_surge` | greedy | p50 | 0.94（8/8） | [0.50, -] | 过 | 0.94 | 0 [0, 0] |
| `defend.reactions.per_surge` | greedy | p50 | 1.63（8/8） | [0.30, -] | 过 | 1.63 | 0 [0, 0] |

### `score_curve` 未达（观察） · 观察

成果速率的峰值落在一轮中段（约第 3–5 天，56–112 小时），开头不是最快的时候（依据：docs/balance-curves-research.md 目标表）

| 指标 | 人格 | 统计 | 值 | 区间 | 结果 | 基线 | 变化（90% 区间） |
|---|---|---|---|---|---|---|---|
| `score_rate.h24_vs_peak` | greedy | p50 | 0.36（8/8） | [-, 0.70] | 过 | 0.36 | 0 [0, 0] |
| `score_rate.peak_h` | greedy | p50 | 69.5（8/8） | [56, 112] | 过 | 69.5 | 0 [0, 0] |
| `score_rate.h24_vs_peak` | explorer | p50 | 0.22（8/8） | [-, 0.70] | 过 | 0.22 | 0 [0, 0] |
| `score_rate.peak_h` | explorer | p50 | 43.5（8/8） | [56, 112] | 未达（观察） | 43.5 | 0 [0, 0] |
| `score_rate.h24_vs_peak` | builder | p50 | 0.39（8/8） | [-, 0.70] | 过 | 0.39 | 0 [0, 0] |
| `score_rate.peak_h` | builder | p50 | 61.5（8/8） | [56, 112] | 过 | 61.5 | 0 [0, 0] |
| `score_rate.h24_vs_peak` | turtle | p50 | 0.30（8/8） | [-, 0.70] | 过 | 0.30 | 0 [0, 0] |
| `score_rate.peak_h` | turtle | p50 | 81（8/8） | [56, 112] | 过 | 81 | 0 [0, 0] |
| `score_rate.h24_vs_peak` | scholar | p50 | 0.36（8/8） | [-, 0.70] | 过 | 0.36 | 0 [0, 0] |
| `score_rate.peak_h` | scholar | p50 | 69（8/8） | [56, 112] | 过 | 69 | 0 [0, 0] |
| `score_rate.h24_vs_peak` | tactician | p50 | 0.38（8/8） | [-, 0.70] | 过 | 0.38 | 0 [0, 0] |
| `score_rate.peak_h` | tactician | p50 | 55.5（8/8） | [56, 112] | 未达（观察） | 55.5 | 0 [0, 0] |
| `score_rate.h24_vs_peak` | tutorial+greedy | p50 | 0.31（8/8） | [-, 0.70] | 过 | 0.31 | 0 [0, 0] |
| `score_rate.peak_h` | tutorial+greedy | p50 | 59.5（8/8） | [56, 112] | 过 | 59.5 | 0 [0, 0] |

### `llm_feel` 无法判断 · 观察

试玩玩家每个阶段都有惊喜，后几天也觉得在变强（依据：docs/eval-interface.md；docs/llm-playtest.md）

没有适用的运行。

### `plateau` 无法判断 · 门槛

分数会停在平台上：参考玩家的本轮成果在各种子上都会停住，不会一直涨，也不会涨到一半崩掉（依据：docs/design-v2-plan.md 阶段 1 节点 M1；docs/design-v2-outline.md 时间不是敌人）

没有适用的运行。

### `hands_off` 未达（观察） · 门槛

放手不管不出事：离开两天，路线一仗不输、地盘一格不丢，局面慢慢停住（依据：docs/design-v2-plan.md 阶段 1 节点 M1（收敛、挂机进攻）；docs/design-v2-combat.md 路线停下）

| 指标 | 人格 | 统计 | 值 | 区间 | 结果 | 基线 | 变化（90% 区间） |
|---|---|---|---|---|---|---|---|
| `handsoff.growth.h72` | greedy | p50 | 0.08（8/8） | [-, 0.05] | 未达（观察） | 0.08 | 0 [0, 0] |
| `handsoff.owned_lost.h24` | greedy | p90 | 0（8/8） | [-, 0] | 过 | 0 | 0 [0, 0] |
| `handsoff.owned_lost.h72` | greedy | p90 | 0（8/8） | [-, 0] | 过 | 0 | 0 [0, 0] |
| `handsoff.trip_lost.h24` | greedy | p90 | 0（8/8） | [-, 0] | 过 | 0 | 0 [0, 0] |
| `handsoff.trip_lost.h72` | greedy | p90 | 0（8/8） | [-, 0] | 过 | 0 | 0 [0, 0] |
| `handsoff.growth.h72` | explorer | p50 | 0.08（8/8） | [-, 0.05] | 未达（观察） | 0.08 | 0 [0, 0] |
| `handsoff.owned_lost.h24` | explorer | p90 | 0（8/8） | [-, 0] | 过 | 0 | 0 [0, 0] |
| `handsoff.owned_lost.h72` | explorer | p90 | 0（8/8） | [-, 0] | 过 | 0 | 0 [0, 0] |
| `handsoff.trip_lost.h24` | explorer | p90 | 0（8/8） | [-, 0] | 过 | 0 | 0 [0, 0] |
| `handsoff.trip_lost.h72` | explorer | p90 | 0（8/8） | [-, 0] | 过 | 0 | 0 [0, 0] |
| `handsoff.growth.h72` | builder | p50 | 0.07（8/8） | [-, 0.05] | 未达（观察） | 0.07 | 0 [0, 0] |
| `handsoff.owned_lost.h24` | builder | p90 | 0（8/8） | [-, 0] | 过 | 0 | 0 [0, 0] |
| `handsoff.owned_lost.h72` | builder | p90 | 0（8/8） | [-, 0] | 过 | 0 | 0 [0, 0] |
| `handsoff.trip_lost.h24` | builder | p90 | 0（8/8） | [-, 0] | 过 | 0 | 0 [0, 0] |
| `handsoff.trip_lost.h72` | builder | p90 | 0（8/8） | [-, 0] | 过 | 0 | 0 [0, 0] |
| `handsoff.growth.h72` | turtle | p50 | 0.10（8/8） | [-, 0.05] | 未达（观察） | 0.10 | 0 [0, 0] |
| `handsoff.owned_lost.h24` | turtle | p90 | 0（8/8） | [-, 0] | 过 | 0 | 0 [0, 0] |
| `handsoff.owned_lost.h72` | turtle | p90 | 0（8/8） | [-, 0] | 过 | 0 | 0 [0, 0] |
| `handsoff.trip_lost.h24` | turtle | p90 | 0（8/8） | [-, 0] | 过 | 0 | 0 [0, 0] |
| `handsoff.trip_lost.h72` | turtle | p90 | 0（8/8） | [-, 0] | 过 | 0 | 0 [0, 0] |
| `handsoff.growth.h72` | scholar | p50 | 0.05（8/8） | [-, 0.05] | 未达（观察） | 0.05 | 0 [0, 0] |
| `handsoff.owned_lost.h24` | scholar | p90 | 0（8/8） | [-, 0] | 过 | 0 | 0 [0, 0] |
| `handsoff.owned_lost.h72` | scholar | p90 | 0（8/8） | [-, 0] | 过 | 0 | 0 [0, 0] |
| `handsoff.trip_lost.h24` | scholar | p90 | 0（8/8） | [-, 0] | 过 | 0 | 0 [0, 0] |
| `handsoff.trip_lost.h72` | scholar | p90 | 0（8/8） | [-, 0] | 过 | 0 | 0 [0, 0] |
| `handsoff.growth.h72` | tactician | p50 | 0.08（8/8） | [-, 0.05] | 未达（观察） | 0.08 | 0 [0, 0] |
| `handsoff.owned_lost.h24` | tactician | p90 | 0（8/8） | [-, 0] | 过 | 0 | 0 [0, 0] |
| `handsoff.owned_lost.h72` | tactician | p90 | 0（8/8） | [-, 0] | 过 | 0 | 0 [0, 0] |
| `handsoff.trip_lost.h24` | tactician | p90 | 0（8/8） | [-, 0] | 过 | 0 | 0 [0, 0] |
| `handsoff.trip_lost.h72` | tactician | p90 | 0（8/8） | [-, 0] | 过 | 0 | 0 [0, 0] |
| `handsoff.growth.h72` | tutorial+greedy | p50 | 0.07（8/8） | [-, 0.05] | 未达（观察） | 0.07 | 0 [0, 0] |
| `handsoff.owned_lost.h24` | tutorial+greedy | p90 | 0（8/8） | [-, 0] | 过 | 0 | 0 [0, 0] |
| `handsoff.owned_lost.h72` | tutorial+greedy | p90 | 0（8/8） | [-, 0] | 过 | 0 | 0 [0, 0] |
| `handsoff.trip_lost.h24` | tutorial+greedy | p90 | 0（8/8） | [-, 0] | 过 | 0 | 0 [0, 0] |
| `handsoff.trip_lost.h72` | tutorial+greedy | p90 | 0（8/8） | [-, 0] | 过 | 0 | 0 [0, 0] |

### `no_sandbagging` 无法判断 · 门槛

压分不占便宜：故意少占地、少盖楼来压住威胁的玩法，一周的成果低于正常玩（依据：docs/design-v2-plan.md 阶段 1 节点 M1（压分））

没有适用的运行。

### `tutorial_chapter1` 过 · 门槛

教学关第一章紧凑：标准走法的机器人一看到能做的就做，一分钟以内打下门；第一章里没有长时间无事可做（这一章每步都有事做，门槛最紧：最长一段 p50 不超过 15 秒，按章的门槛见 docs/balance-eval.md §教学关“每章的闲置门槛”）；第一次因为血量不够停下不在头两仗（依据：docs/design-v2-stage3.md S8、试玩反馈（一）；docs/design-v2-tutorial.md 第一章；docs/balance-eval.md §教学关）

| 指标 | 人格 | 统计 | 值 | 区间 | 结果 | 基线 | 变化（90% 区间） |
|---|---|---|---|---|---|---|---|
| `tutorial.ch1.idle` | tutorial+greedy | p50 | 9（8/8） | [-, 15] | 过 | 9 | 0 [0, 0] |
| `tutorial.ch1.idle` | tutorial+greedy | p90 | 9（8/8） | [-, 20] | 过 | 9 | 0 [0, 0] |
| `tutorial.commands` | tutorial+greedy | p50 | 96（8/8） | [10, 120] | 过 | 96 | 0 [0, 0] |
| `tutorial.first_short` | tutorial+greedy | p10 | 10（8/8） | [3, -] | 过 | 10 | 0 [0, 0] |
| `tutorial.secs.first_short` | tutorial+greedy | p50 | 46（8/8） | [20, 120] | 过 | 46 | 0 [0, 0] |
| `tutorial.secs.gate_won` | tutorial+greedy | p50 | 46（8/8） | [20, 90] | 过 | 46 | 0 [0, 0] |
| `tutorial.secs.gate_won` | tutorial+greedy | p90 | 46（8/8） | [-, 150] | 过 | 46 | 0 [0, 0] |
| `tutorial.secs.low_hp` | tutorial+greedy | p50 | 36（8/8） | [10, 90] | 过 | 36 | 0 [0, 0] |

### `tutorial_chapter2` **不过** · 门槛

教学关第二章（碰）紧凑：标准走法的机器人从打下门到打下巢，中间没有长时间无事可做（有等研究、等推进的空档，最长一段 p50 不超过 15 秒，见 docs/balance-eval.md §教学关“每章的闲置门槛”）（依据：docs/design-v2-tutorial.md 第二章；docs/balance-eval.md §教学关）

| 指标 | 人格 | 统计 | 值 | 区间 | 结果 | 基线 | 变化（90% 区间） |
|---|---|---|---|---|---|---|---|
| `tutorial.ch2.idle` | tutorial+greedy | p50 | 19（8/8） | [-, 15] | **不过** | 19 | 0 [0, 0] |
| `tutorial.ch2.idle` | tutorial+greedy | p90 | 19（8/8） | [-, 45] | 过 | 19 | 0 [0, 0] |

### `tutorial_chapter3` 过 · 门槛

教学关第三章（城市）紧凑：标准走法的机器人从打下巢到守住第一次来潮在几分钟以内；有等来潮这种自然空档，最长一段（连同等来潮）p50 不超过 40 秒；命令十几到五十条（依据：docs/design-v2-tutorial.md 第三章；docs/design-v2-plan.md 阶段 5；docs/balance-eval.md §教学关）

| 指标 | 人格 | 统计 | 值 | 区间 | 结果 | 基线 | 变化（90% 区间） |
|---|---|---|---|---|---|---|---|
| `tutorial.ch3.commands` | tutorial+greedy | p50 | 31（8/8） | [15, 50] | 过 | 31 | 0 [0, 0] |
| `tutorial.ch3.idle` | tutorial+greedy | p50 | 40（8/8） | [-, 40] | 过 | 40 | 0 [0, 0] |
| `tutorial.ch3.idle` | tutorial+greedy | p90 | 40（8/8） | [-, 60] | 过 | 40 | 0 [0, 0] |
| `tutorial.ch3.secs` | tutorial+greedy | p50 | 144（8/8） | [120, 420] | 过 | 144 | 0 [0, 0] |
| `tutorial.ch3.secs` | tutorial+greedy | p90 | 144（8/8） | [-, 600] | 过 | 144 | 0 [0, 0] |
| `tutorial.secs.tide_held` | tutorial+greedy | p50 | 290（8/8） | [200, 600] | 过 | 290 | 0 [0, 0] |

### `tutorial_chapter4` 过 · 门槛

教学关第四章（玻璃源和折光之心）短而能过：标准走法的机器人从守住来潮到打下折光之心在三分钟以内（设计表是 6 分钟，真人读提示、琢磨的时间机器人量不出来）；中间没有干等，最长一段 p50 不超过 40 秒；命令几条到二十几条（依据：docs/design-v2-tutorial.md 第四章；docs/balance-eval.md §教学关）

| 指标 | 人格 | 统计 | 值 | 区间 | 结果 | 基线 | 变化（90% 区间） |
|---|---|---|---|---|---|---|---|
| `tutorial.ch4.commands` | tutorial+greedy | p50 | 16（8/8） | [2, 25] | 过 | 16 | 0 [0, 0] |
| `tutorial.ch4.idle` | tutorial+greedy | p50 | 4（8/8） | [-, 40] | 过 | 4 | 0 [0, 0] |
| `tutorial.ch4.idle` | tutorial+greedy | p90 | 6（8/8） | [-, 60] | 过 | 6 | 0 [0, 0] |
| `tutorial.ch4.secs` | tutorial+greedy | p50 | 14（8/8） | [5, 180] | 过 | 14 | 0 [0, 0] |
| `tutorial.ch4.secs` | tutorial+greedy | p90 | 14（8/8） | [-, 300] | 过 | 14 | 0 [0, 0] |
| `tutorial.secs.heart_won` | tutorial+greedy | p50 | 304（8/8） | [200, 800] | 过 | 304 | 0 [0, 0] |

## 二、自检

评估工具本身还可不可信。游戏一改，最先出问题的应该是这一节。

### `model_agrees` 过 · 门槛

数学模型和机器人实测差不超过两成（超了要补模型或写明原因）（依据：CLAUDE.md 数值评估；docs/balance-model.md）

| 指标 | 人格 | 统计 | 值 | 区间 | 结果 | 基线 | 变化（90% 区间） |
|---|---|---|---|---|---|---|---|
| `payoff.model_ratio.research` | greedy | p50 | 1（8/8） | [0.80, 1.20] | 过 | 1 | 0 [0, 0] |

### `payoff_calibrated` 无法判断 · 观察

爽点分级贴近玩家感觉：有可感爽点的回访比没有的更常被记为惊喜（依据：docs/eval-interface.md llm.* 指标）

没有适用的运行。

### `interface_usable` 无法判断 · 观察

试玩接口好用：玩家提交的行动很少失败（依据：docs/eval-interface.md llm.invalid）

没有适用的运行。

### 自动发现

- 模拟标尺封顶（greedy）：payoff.ladder.h120、payoff.ladder.h168、payoff.ladder.h72 已经赢满 104 场，之后的成长量不出来。
- 模拟标尺封顶（explorer）：payoff.ladder.h120、payoff.ladder.h168、payoff.ladder.h48、payoff.ladder.h72 已经赢满 104 场，之后的成长量不出来。
- 模拟标尺封顶（builder）：payoff.ladder.h120、payoff.ladder.h168、payoff.ladder.h48、payoff.ladder.h72 已经赢满 104 场，之后的成长量不出来。
- 模拟标尺封顶（turtle）：payoff.ladder.h120、payoff.ladder.h168、payoff.ladder.h72 已经赢满 104 场，之后的成长量不出来。
- 模拟标尺封顶（scholar）：payoff.ladder.h120、payoff.ladder.h168、payoff.ladder.h72 已经赢满 104 场，之后的成长量不出来。
- 模拟标尺封顶（tactician）：payoff.ladder.h120、payoff.ladder.h168、payoff.ladder.h72 已经赢满 104 场，之后的成长量不出来。
- 模拟标尺封顶（tutorial+greedy）：payoff.ladder.h48、payoff.ladder.h72 已经赢满 104 场，之后的成长量不出来。

## 三、覆盖

- 没人用过的命令（它们做的事没被评估）：archive、assault、auto_layout、collapse、fit、heal_all、lock、pin_building、retire、seal、store_building、zone
- 目标里引用、但运行里没有的指标：`payoff.frontier.margin.h120`（combat_gate，tutorial+greedy）、`armory.breaks.h168`（growth_in_cycle，tutorial+greedy）
- 没有适用运行的目标：llm_feel、plateau、no_sandbagging、payoff_calibrated、interface_usable
- 没有目标约束的指标（结果量和局面探针，共 69 类）：`ring.h{N}` `ops.h{N}` `city.links.h{N}` `squad.outpost.h{N}` `squad.buildings.h{N}` `squad.parked.h{N}` `defend.diag.share.{x}` `react.foe.per_fight` `diag.share.{x}` `react.per_fight` `react.second.per_fight` `react.second.fight_share` `squad.outpost.total_h` `squad.ring.total_h` `squad.parked.count` `cycle.exp.c{K}` `cycle.level.c{K}` `cycle.carried.c{K}` `cycle.owned_ratio.c{K}.h{N}` `cycle.score_ratio.c{K}.h{N}` `cycle.stop_h.c{K}` `cycle.score_final.c{K}` `city.upgrades.h{N}` `city.specialty.h{N}` `armory.level.h{N}` `dept.founded_h.{x}` `dispatch.manual` `claim.price_final` `score.peak` `stop.h` `medic.spent.manual` `medic.spent.auto` `medic.downs` `medic.wipes` `medic.stopped_hp_h` `handsoff.surge_lost.h{N}` `handsoff.alerted.h{N}` `handsoff.day2_lost.h{N}` `plateau.score` `intel_in.h{N}` `power.h{N}` `rho_frontier.h{N}` `spend_gap.at_h` `spend_hours.share` `hired` `payoff.count.{class}` `payoff.t.{class}.{k}` `payoff.m.research.{k}` `payoff.flip.research.{k}` `payoff.research.m_max` `payoff.research.flips` `payoff.ladder_gain.research.{k}` `payoff.gap_max_h.{period}` `payoff.gap_p90_h.{period}` `payoff.rate_drop.max` `payoff.auto_share.d{k}` `payoff.self_sufficient.share` `payoff.power.h{N}` `payoff.sawtooth.power` `payoff.ladder.h{N}` `payoff.ladder.size` `payoff.growth.ladder` `tutorial.longest_idle` `tutorial.ch1.secs` `tutorial.ch1.commands` `tutorial.ch2.secs` `tutorial.ch2.commands` `tutorial.{x}.payoff_per_min` `tutorial.{x}.end_tier`

## 四、和基线比

没有可比的基线，或没有显著变化。

