// Feedback that rides on top of the page: loot flying from a tile to the resource gauges, and
// short banners for unlocks, new departments and recruits. Nothing here blocks input (the layer
// ignores the pointer) or waits for anything: commands run first, the show follows.
import { useEffect, useRef, useState } from 'react';
import { Icon } from '../icons';
import { t } from '../i18n';

export type BannerTone = 'unlock' | 'good' | 'info';

type FxEvent =
  | { kind: 'fly'; tile: number; items: { res: string; n: number }[] }
  | { kind: 'banner'; text: string; sub?: string; icon: string; tone: BannerTone }
  | { kind: 'reaction'; name: string; a: string; b: string; chain: number };

type Listener = (e: FxEvent) => void;
const listeners = new Set<Listener>();

/** Where a tile's centre sits on screen; the board registers it (null while no board is shown). */
let tilePoint: (tile: number) => { x: number; y: number } | null = () => null;

export const fx = {
  emit(e: FxEvent) {
    for (const l of listeners) l(e);
  },
  setTilePoint(f: typeof tilePoint) {
    tilePoint = f;
  },
};

export function reducedMotion(): boolean {
  return typeof window !== 'undefined' && window.matchMedia('(prefers-reduced-motion: reduce)').matches;
}

/** Amounts still in the air per resource: the gauge shows them when they land, not before. */
const inFlight: Record<string, number> = {};

/** Land `n` on a resource gauge: it bumps and shows the gain. */
function land(res: string, n: number) {
  inFlight[res] = Math.max(0, (inFlight[res] ?? 0) - n);
  document.querySelector(`[data-res="${res}"]`)?.dispatchEvent(new CustomEvent('fx-bump', { detail: n }));
}

interface Banner {
  id: number;
  text: string;
  sub?: string;
  icon: string;
  tone: BannerTone;
}

const BANNER_MS = 3400;
const STRIP_MS = 1500;

/** A tag reaction called out across the screen. One at a time: the next replaces it. */
interface Strip {
  id: number;
  name: string;
  a: string;
  b: string;
  chain: number;
}
const FLY_MS = 820;

export function FxLayer() {
  const [banners, setBanners] = useState<Banner[]>([]);
  const [strip, setStrip] = useState<Strip | null>(null);
  const layer = useRef<HTMLDivElement>(null);
  const seq = useRef(0);

  useEffect(() => {
    const on: Listener = (e) => {
      if (e.kind === 'reaction') {
        const id = ++seq.current;
        setStrip({ id, name: e.name, a: e.a, b: e.b, chain: e.chain });
        window.setTimeout(() => setStrip((s) => (s?.id === id ? null : s)), STRIP_MS);
        return;
      }
      if (e.kind === 'banner') {
        const id = ++seq.current;
        // At most three at once: a burst of unlocks still reads as a burst.
        setBanners((b) => [...b.slice(-2), { id, text: e.text, sub: e.sub, icon: e.icon, tone: e.tone }]);
        window.setTimeout(() => setBanners((b) => b.filter((x) => x.id !== id)), BANNER_MS);
        return;
      }
      const from = tilePoint(e.tile);
      const host = layer.current;
      e.items.forEach((it, k) => {
        const gauge = document.querySelector(`[data-res="${it.res}"]`);
        const to = gauge?.getBoundingClientRect();
        // Nothing to fly from or to (or motion is off): the gauge bumps on its own when the number moves.
        if (!from || !to || !to.width || !host || reducedMotion()) return;
        inFlight[it.res] = (inFlight[it.res] ?? 0) + it.n;
        const el = document.createElement('div');
        el.className = 'fly';
        el.innerHTML = `<span class="num">+${it.n}</span>`;
        el.style.setProperty('--res-color', `var(--res-${it.res}, var(--ink))`);
        host.appendChild(el);
        const dx = to.left + to.width / 2 - from.x;
        const dy = to.top + to.height / 2 - from.y;
        el.style.left = `${from.x}px`;
        el.style.top = `${from.y}px`;
        const a = el.animate(
          [
            { transform: 'translate(-50%, -50%) scale(0.6)', opacity: 0 },
            { transform: 'translate(-50%, -110%) scale(1.25)', opacity: 1, offset: 0.22 },
            { transform: `translate(calc(-50% + ${dx}px), calc(-50% + ${dy}px)) scale(0.8)`, opacity: 0.9 },
          ],
          { duration: FLY_MS, delay: k * 110, easing: 'cubic-bezier(.5,0,.75,.2)', fill: 'both' },
        );
        a.onfinish = () => {
          el.remove();
          land(it.res, it.n);
        };
      });
    };
    listeners.add(on);
    return () => {
      listeners.delete(on);
    };
  }, []);

  return (
    <div className="fx-layer" ref={layer} aria-hidden={banners.length === 0}>
      {strip ? (
        <div key={strip.id} className="rx-strip" style={{ ['--rx-a' as string]: `var(--tag-${strip.a})`, ['--rx-b' as string]: `var(--tag-${strip.b})` }}>
          <span className="rx-a">
            <Icon id={`tag-${strip.a}`} size={32} />
          </span>
          <span className="rx-name">{strip.name}</span>
          <span className="rx-b">
            <Icon id={`tag-${strip.b}`} size={32} />
          </span>
          {strip.chain > 1 ? <span className="rx-chain">{t('fx.chain', { n: strip.chain })}</span> : null}
        </div>
      ) : null}
      <div className="banners" role="status">
        {banners.map((b) => (
          <div key={b.id} className={'banner ' + b.tone}>
            <Icon id={b.icon} size={32} />
            <div>
              <div className="banner-text">{b.text}</div>
              {b.sub ? <div className="banner-sub">{b.sub}</div> : null}
            </div>
          </div>
        ))}
      </div>
    </div>
  );
}

/** A number that bumps (and shows how much it gained) when it goes up, or when asked to. */
export function Gauge({ value, res, children, className, title }: { value: number; res: string; children: React.ReactNode; className?: string; title?: string }) {
  const ref = useRef<HTMLSpanElement>(null);
  const prev = useRef(value);
  const [bump, setBump] = useState<{ k: number; gain: number }>({ k: 0, gain: 0 });
  useEffect(() => {
    // Loot on its way here shows when it lands; the rest of a rise (income) bumps now.
    const gain = value - prev.current - (inFlight[res] ?? 0);
    prev.current = value;
    if (gain > 0) setBump((b) => ({ k: b.k + 1, gain }));
  }, [value, res]);
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    const on = (e: Event) => setBump((b) => ({ k: b.k + 1, gain: (e as CustomEvent<number>).detail ?? 0 }));
    el.addEventListener('fx-bump', on);
    return () => el.removeEventListener('fx-bump', on);
  }, []);
  return (
    <span ref={ref} data-res={res} className={className} title={title}>
      <span key={bump.k} className={'gauge-in' + (bump.k ? ' bump' : '')}>
        {children}
      </span>
      {bump.gain > 0 ? (
        <span key={'g' + bump.k} className="gain num">
          +{bump.gain}
        </span>
      ) : null}
    </span>
  );
}
