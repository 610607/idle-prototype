// 底栏导航（docs/ui-kit.md）：一排方键，当前页朱砂、其余骨白，键上可以挂角标。
import type { ReactNode } from 'react';
import { Icon } from '../../icons';

export interface NavKeyItem<K extends string> {
  id: K;
  name: ReactNode;
  icon: string;
  badge?: ReactNode;
}

export function NavBar<K extends string>({ items, current, onGo, label }: { items: NavKeyItem<K>[]; current: K; onGo: (id: K) => void; label: string }) {
  return (
    <nav className="navkeys" aria-label={label} data-lane="c">
      {items.map((x) => (
        <NavKey key={x.id} on={x.id === current} icon={x.icon} name={x.name} badge={x.badge} onClick={() => onGo(x.id)} />
      ))}
    </nav>
  );
}

/** 一个导航键：`.nav-key`。 */
export function NavKey({ on, icon, name, badge, onClick, extra }: { on: boolean; icon: string; name: ReactNode; badge?: ReactNode; onClick: () => void; extra?: ReactNode }) {
  return (
    <button className={'nav-key ' + (on ? 'p9-seal' : 'p9-bone')} aria-selected={on} onClick={onClick}>
      <Icon id={icon} size={16} />
      <span className="nav-name">{name}</span>
      {extra}
      {badge}
    </button>
  );
}
