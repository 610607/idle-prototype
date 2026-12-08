# 存档的旧代码

这里放从游戏里删掉、以后可能还会用的旧系统（设计者 2026-12-08：“都放到 archive，以后可能还会用，但跟现有代码不产生交集”）。

- 不编译、不被引用、不跑测试：引擎和网页都不读这个目录，检查脚本也只查格式。
- 文件是删之前的原样拷贝，路径照原来的写。要拿回来用，照着改，不要直接引用这里。
- 要看删之前完整的代码，用 git：`git show <提交>:<路径>`。

## old-town：旧小镇经济（#453 第 3e 步）

拷自 `main` 的 `e8a95ab`（第 3d 步合并后）。

| 系统 | 主要在哪 | 删于 |
| --- | --- | --- |
| 候选人、招募、辞退、自动招募 | `engine/src/mech/roster.rs`、`economy.rs`（`push_candidate` 等） | 3e-1 |
| 人才、教官、定制招募、混合职阶 | `economy.rs`（`work_out` 第 4 段、`hour_step`）、`roster.rs`（`customize`） | 3e-1 |
| 旧人重逢 | `economy.rs`（`old_face`）、`operative.rs`（`reunite`） | 3e-1 |
| 特别队员到达 | `engine/src/mech/specials.rs` | 3e-1 |
| 网页：招募页签、候选人页、定制招募 | `web/src/ui/Team.tsx`（`RecruitPanel`）、`Sheets.tsx`（`CandidateSheet`、`DistrictCustomize`） | 3e-1 |
| 人口、岗位、职业优先、增长、迁移 | `economy.rs`（`work_out` 第 1 段、`hour_step`） | 3e-2 |
| 街区、信任、分区、政策、连片 | `economy.rs`、`zoning.rs`、`reactions.rs`（街区专精、本街区的行） | 3e-3 |

数值在 `engine/content/balance.json`，职业在 `professions.json`，政策在 `world.json` 的 `policies`。
