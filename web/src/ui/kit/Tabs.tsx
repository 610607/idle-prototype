// 页签和分段（docs/ui-kit.md）：换页用 Tabs，同一页里切筛选或视角用 Segmented。
import type { CSSProperties, ReactNode } from 'react';
import { Icon } from '../../icons';
import { cx } from './cx';

export interface TabItem<K extends string> {
  id: K;
  name: ReactNode;
  icon?: string;
  /** 页签上的角标（Badge），或名字后面的小字、图标。 */
  badge?: ReactNode;
  /** 名字前的色块（小队色这类），CSS 颜色。 */
  mark?: string;
}

/**
 * 页签：一排 `.tab`，role=tablist。默认装在 `.work-tabs` 里（`.work` 面板顶上换页）；
 * 页面里的一排页签（人物页、小队）用 `row` 换外框的类，页签本身的样子不变。
 */
export function Tabs<K extends string>({
  items,
  current,
  onPick,
  className,
  hidden,
  row = 'work-tabs',
  style,
}: {
  items: TabItem<K>[];
  current: K;
  onPick: (id: K) => void;
  className?: string;
  hidden?: boolean;
  /** 外框的类：默认 `work-tabs`；人物页是 `op-tabs`，小队是 `squad-tabs`。 */
  row?: string;
  style?: CSSProperties;
}) {
  return (
    <div className={cx(row, className)} role="tablist" hidden={hidden} style={style}>
      {items.map((x) => (
        <button key={x.id} className="tab" role="tab" aria-selected={current === x.id} onClick={() => onPick(x.id)}>
          {x.icon ? (
            <>
              <Icon id={x.icon} />{' '}
            </>
          ) : null}
          {x.mark ? <i className="tab-mark" style={{ background: x.mark }} /> : null}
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
