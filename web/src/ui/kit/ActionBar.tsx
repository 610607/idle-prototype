// 底栏的操作条（docs/ui-kit.md）：左边“更多”键，中间一行标题和一行说明，右边红色主按钮；
// “更多”打开时，往上展开一张 MoreSheet（地块面板这类），主按钮换成那张里的主操作。
import type { ReactNode } from 'react';
import { MoreKey } from './Button';
import { cx } from './cx';

export type BarTone = '' | 'good' | 'warn';

export function ActionBar({
  title,
  sub,
  tone = '',
  keys,
  more,
  className,
}: {
  /** 第一行：在做什么、对哪一格。 */
  title: ReactNode;
  /** 第二行：价钱、预计、缺什么。 */
  sub?: ReactNode;
  /** good：能做；warn：做不了或有代价，说明行跟着变色。 */
  tone?: BarTone;
  /** 右边的键：通常是一个 PrimaryKey，前面可以有一个 alt。 */
  keys?: ReactNode;
  /** “更多”键；不给就不画。 */
  more?: { open: boolean; label: string; onToggle: () => void };
  /** 额外的类（如 tile-actionbar）。 */
  className?: string;
}) {
  return (
    <div className={cx('actionbar', tone, className)}>
      {more ? <MoreKey open={more.open} label={more.label} onClick={more.onToggle} /> : null}
      <div className="bar-text">
        <div className="bar-main">
          <span className="bar-title">{title}</span>
        </div>
        {sub ? <div className="bar-sub">{sub}</div> : null}
      </div>
      {keys}
    </div>
  );
}

/** “更多”往上展开的那一张：`.more-sheet`，盖在操作条上面，限高可滚。放在操作条前面。 */
export function MoreSheet({ children }: { children: ReactNode }) {
  return (
    <div className="more-sheet" data-layer="popover">
      {children}
    </div>
  );
}
