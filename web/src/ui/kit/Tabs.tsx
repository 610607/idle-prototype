// 页签和分段（docs/ui-kit.md）：换页用 Tabs，同一页里切筛选或视角用 Segmented。
import type { ReactNode } from 'react';
import { Icon } from '../../icons';
import { cx } from './cx';

export interface TabItem<K extends string> {
  id: K;
  name: ReactNode;
  icon?: string;
  /** 页签上的角标（Badge）。 */
  badge?: ReactNode;
}

/** 页签：`.work-tabs` + `.tab`，role=tablist。 */
export function Tabs<K extends string>({
  items,
  current,
  onPick,
  className,
  hidden,
}: {
  items: TabItem<K>[];
  current: K;
  onPick: (id: K) => void;
  className?: string;
  hidden?: boolean;
}) {
  return (
    <div className={cx('work-tabs', className)} role="tablist" hidden={hidden}>
      {items.map((x) => (
        <button key={x.id} className="tab" role="tab" aria-selected={current === x.id} onClick={() => onPick(x.id)}>
          {x.icon ? (
            <>
              <Icon id={x.icon} />{' '}
            </>
          ) : null}
          {x.name}
          {x.badge}
        </button>
      ))}
    </div>
  );
}

/** 分段：`.seg`，一排挨着的键，按下的那个朱砂色（aria-pressed）。 */
export function Segmented<K extends string>({
  items,
  current,
  onPick,
  label,
}: {
  items: { id: K; name: ReactNode; title?: string }[];
  current: K;
  onPick: (id: K) => void;
  /** 给读屏的名字（这一排切的是什么）。 */
  label?: string;
}) {
  return (
    <div className="seg" role={label ? 'group' : undefined} aria-label={label}>
      {items.map((x) => (
        <button key={x.id} aria-pressed={current === x.id} title={x.title} onClick={() => onPick(x.id)}>
          {x.name}
        </button>
      ))}
    </div>
  );
}
