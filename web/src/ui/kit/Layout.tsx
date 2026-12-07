// 页面里的块和条（docs/ui-kit.md）：分节 Section、进度条 Bar、生命加护盾 HpShieldBar。原在 common.tsx，那里照旧转出。
import type { ReactNode } from 'react';
import { Icon } from '../../icons';

export function Bar({ value, max, tone }: { value: number; max: number; tone?: 'good' | 'bad' | 'warn' }) {
  const pct = Math.max(0, Math.min(100, (value / Math.max(1, max)) * 100));
  return (
    <div className={'bar ' + (tone ?? '')}>
      <i style={{ width: pct + '%' }} />
    </div>
  );
}

/** Health with the shield on its end, in the shield's colour. Past the top the bar holds health
 *  plus shield, so both squeeze to fit. */
export function HpShieldBar({ hp, max, shield, tone }: { hp: number; max: number; shield: number; tone?: 'good' | 'bad' | 'warn' }) {
  const whole = Math.max(1, max, hp + shield);
  const h = (Math.max(0, hp) / whole) * 100;
  const s = (Math.max(0, shield) / whole) * 100;
  return (
    <div className={'bar ' + (tone ?? '')} style={{ marginTop: 2 }}>
      <i style={{ width: h + '%' }} />
      {s > 0 ? <i className="shield" style={{ left: h + '%', width: s + '%' }} /> : null}
    </div>
  );
}

/** Enamel colour of a section's badge: what kind of thing the plate holds. */
export type Tone = 'hazard' | 'bad' | 'good' | 'rift' | 'elec' | 'rust' | 'steel';

/** A steel plate with a stencilled header. `tone` paints the header badge; `flush` drops the plate
 *  (for sections that sit inside a card of their own). */
export function Section({
  title,
  icon,
  hint,
  tone,
  flush,
  id,
  children,
}: {
  title: ReactNode;
  icon?: string;
  hint?: ReactNode;
  tone?: Tone;
  flush?: boolean;
  id?: string;
  children: ReactNode;
}) {
  return (
    <section id={id} className={'section tone-' + (tone ?? 'steel') + (flush ? ' flush' : '')}>
      <div className="section-title">
        {icon ? (
          <span className="section-badge">
            <Icon id={icon} size={16} />
          </span>
        ) : null}
        <h3>{title}</h3>
        {hint ? <span className="hint">{hint}</span> : null}
      </div>
      <div className="section-body">{children}</div>
    </section>
  );
}
