// 按钮（docs/ui-kit.md）：一般按钮、底栏红色主按钮、“更多”键、数量加减。
// 部件只出 style.css 里已有的类和结构，换用前后外观不变。
import { forwardRef, type ButtonHTMLAttributes, type ReactNode } from 'react';
import { Icon } from '../../icons';
import { cx } from './cx';

export type ButtonVariant = 'normal' | 'primary' | 'ghost' | 'danger' | 'selected' | 'break';

export interface ButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  /** 样子：normal 骨白、primary 朱砂（这一块的主操作）、ghost 无底、danger 危险操作、selected 选中、break 斜纹大键。 */
  variant?: ButtonVariant;
  /** 小号（列表行、卡片里的按钮）。 */
  small?: boolean;
  /** 字前的图标 id（icons/pixel/<id>.txt）。 */
  icon?: string;
}

/** 一般按钮：`.btn`。 */
export const Button = forwardRef<HTMLButtonElement, ButtonProps>(function Button({ variant = 'normal', small, icon, className, children, ...rest }, ref) {
  return (
    <button ref={ref} className={cx('btn', small && 'small', variant !== 'normal' && variant, className)} {...rest}>
      {icon ? <Icon id={icon} /> : null}
      {children}
    </button>
  );
});

export interface PrimaryKeyProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  /** 副键（底栏主按钮左边的次要操作，骨白）。 */
  alt?: boolean;
}

/** 底栏右下的红色主按钮：`.bar-go`。一个界面只有一个真正的主按钮（带 data-primary，见 primary.ts）；
 *  `alt` 是挨着它的次要键。 */
export function PrimaryKey({ alt, className, children, ...rest }: PrimaryKeyProps) {
  return (
    <button className={cx('bar-go', alt && 'alt', className)} data-primary={alt ? undefined : true} {...rest}>
      {children}
    </button>
  );
}

/** 底栏左边的“更多”键：`.bar-plus`，开着显示 ×，点开往上展开 `MoreSheet`。 */
export function MoreKey({ open, label, onClick }: { open: boolean; label: string; onClick: () => void }) {
  return (
    <button className={cx('bar-plus', open && 'on')} onClick={onClick} aria-expanded={open} aria-label={label} title={label}>
      <Icon id={open ? 'close' : 'plus'} size={16} />
    </button>
  );
}

/** 数量加减：`.stepper`，两边是 − / + 键，中间是当前值。到头的一边变灰。 */
export function Stepper({
  children,
  onLess,
  onMore,
  lessLabel,
  moreLabel,
  lessOff,
  moreOff,
}: {
  children: ReactNode;
  onLess: () => void;
  onMore: () => void;
  lessLabel: string;
  moreLabel: string;
  lessOff?: boolean;
  moreOff?: boolean;
}) {
  return (
    <span className="stepper">
      <button aria-label={lessLabel} title={lessLabel} onClick={onLess} disabled={lessOff}>
        <Icon id="minus" size={16} />
      </button>
      <span>{children}</span>
      <button aria-label={moreLabel} title={moreLabel} onClick={onMore} disabled={moreOff}>
        <Icon id="plus" size={16} />
      </button>
    </span>
  );
}
