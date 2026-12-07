// 小牌子（docs/ui-kit.md）：状态牌 Chip、数字角标 Badge、顶栏的圆键 RoundKey。
import { forwardRef, type ButtonHTMLAttributes, type HTMLAttributes, type ReactNode } from 'react';
import { cx } from './cx';

export type ChipTone = '' | 'good' | 'warn' | 'bad';

/** 状态牌：`.chip`（实心小牌，写一个词或一个数）。引用游戏里的东西用 RefChip（Term.tsx），不用它。 */
export function Chip({ tone = '', tiny, className, children, ...rest }: { tone?: ChipTone; tiny?: boolean; children: ReactNode } & HTMLAttributes<HTMLSpanElement>) {
  return (
    <span className={cx('chip', tiny && 'tiny', tone, className)} {...rest}>
      {children}
    </span>
  );
}

/** 数字角标：`.badge`（底栏键、页签上的红点数字）。 */
export function Badge({ tone, children, className }: { tone?: 'ink' | 'hazard'; children: ReactNode; className?: string }) {
  return <span className={cx('badge', tone, className)}>{children}</span>;
}

/** 顶栏的圆键：`.pill.round`（暂停、信箱、待办这类）。`on` 是按下去的状态。 */
export const RoundKey = forwardRef<HTMLButtonElement, { on?: boolean; children: ReactNode } & ButtonHTMLAttributes<HTMLButtonElement>>(function RoundKey({ on, className, children, ...rest }, ref) {
  return (
    <button ref={ref} className={cx('pill round', on && 'on', className)} {...rest}>
      {children}
    </button>
  );
});
