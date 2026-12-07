// 卡片和列表行（docs/ui-kit.md）。
import type { ButtonHTMLAttributes, HTMLAttributes, ReactNode } from 'react';
import { cx } from './cx';

export type CardTone = '' | 'good' | 'bad';

/** 卡片：`.card`。flat 平的（分节里的小卡）、striped 顶上一道斜纹、unseen 还没见过（虚的）。 */
export function Card({
  tone = '',
  flat,
  striped,
  unseen,
  className,
  children,
  ...rest
}: { tone?: CardTone; flat?: boolean; striped?: boolean; unseen?: boolean; children: ReactNode } & HTMLAttributes<HTMLDivElement>) {
  return (
    <div className={cx('card', flat && 'flat', striped && 'striped', unseen && 'unseen', tone, className)} {...rest}>
      {children}
    </div>
  );
}

interface RowLook {
  /** 选中的一行（左边一道朱砂）。 */
  selected?: boolean;
  /** 紧凑的一行。 */
  small?: boolean;
}

/** 列表的一行：`.list-item`。只是看的用 ListRow，点了有事的用 ListButton。
 *  一行里通常是：头像或图标、名字和一行说明（`.grow`）、右边的牌子或按钮。 */
export function ListRow({ selected, small, className, children, ...rest }: RowLook & { children: ReactNode } & HTMLAttributes<HTMLDivElement>) {
  return (
    <div className={cx('list-item', small && 'small', selected && 'selected', className)} {...rest}>
      {children}
    </div>
  );
}

export function ListButton({ selected, small, className, children, ...rest }: RowLook & { children: ReactNode } & ButtonHTMLAttributes<HTMLButtonElement>) {
  return (
    <button className={cx('list-item', small && 'small', selected && 'selected', className)} {...rest}>
      {children}
    </button>
  );
}

/** 空状态：`.empty`（“还没有……”一行灰字）。 */
export function Empty({ small, children }: { small?: boolean; children: ReactNode }) {
  return <div className={cx('empty', small && 'small')}>{children}</div>;
}
