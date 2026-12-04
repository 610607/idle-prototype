// 爽点级别：网页按它给事件配演出（docs/art-style.md 第九节，设计者 2026-12-04 定：按级别分四档，自动挂）。
// 级别只有一处来源：评估工具的事件分类 `engine/eval/payoff_classes.json`（每个事件 key 一个 tier：
// 0 涓流、1 小、2 大、3 巨大）。新事件在那里归类，演出就跟着来，网页不按事件 key 写死。
import classes from '../../../engine/eval/payoff_classes.json';
import type { GameEvent } from '../types';

export type Tier = 0 | 1 | 2 | 3;

const keys = (classes as { keys: Record<string, { tier: number }> }).keys;

/** 这一条事件的爽点级别。规章代做（kind `rule`）一律算涓流，和评估工具一致。 */
export function tierOf(e: Pick<GameEvent, 'kind' | 'key'>): Tier {
  if (e.kind === 'rule') return 0;
  const n = keys[e.key]?.tier ?? 0;
  return (n >= 3 ? 3 : n <= 0 ? 0 : n) as Tier;
}
