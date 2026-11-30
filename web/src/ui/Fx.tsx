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
  | { kind: 'reaction'; fight: string; name: string; a: string; b: string; chain: number };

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
/** How long the strip stays after the last reaction it called out, and how long it takes to go. */
const STRIP_MS = 1500;
const STRIP_OUT_MS = 250;

/** Tag reactions called out across the screen. One strip per fight: the reactions of one fight
 *  come into the same strip one after another (the one before stays readable beside it, with the
 *  chain count), so a quick chain never wipes a name before it can be read. */
interface Strip {
  id: number;
  fight: string;
  /** Bumped on each reaction that comes into the strip (replays its entrance). */
  k: number;
  name: string;
  prev?: string;
  a: string;
  b: string;
  chain: number;
  leaving: boolean;
}
const FLY_MS = 820;

export function FxLayer() {
  const [banners, setBanners] = useState<Banner[]>([]);
  const [strip, setStrip] = useState<Strip | null>(null);
  const layer = useRef<HTMLDivElement>(null);
  const seq = useRef(0);
  const stripTimers = useRef<number[]>([]);

  useEffect(() => {
    const on: Listener = (e) => {
      if (e.kind === 'reaction') {
        const k = ++seq.current;
        setStrip((s) =>
          s && s.fight === e.fight
            ? { ...s, k, name: e.name, prev: s.name !== e.name ? s.name : s.prev, a: e.a, b: e.b, chain: e.chain, leaving: false }
            : { id: k, fight: e.fight, k, name: e.name, a: e.a, b: e.b, chain: e.chain, leaving: false },
        );
        stripTimers.current.forEach((x) => window.clearTimeout(x));
        stripTimers.current = [
          window.setTimeout(() => setStrip((s) => (s?.k === k ? { ...s, leaving: true } : s)), STRIP_MS),
          window.setTimeout(() => setStrip((s) => (s?.k === k ? null : s)), STRIP_MS + STRIP_OUT_MS),
        ];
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
      stripTimers.current.forEach((x) => window.clearTimeout(x));
    };
  }, []);

  return (
    <div className="fx-layer" ref={layer} aria-hidden={banners.length === 0}>
      {strip ? (
        <div
          key={strip.id}
          className={'rx-strip' + (strip.leaving ? ' leaving' : '')}
          style={{ ['--rx-a' as string]: `var(--tag-${strip.a})`, ['--rx-b' as string]: `var(--tag-${strip.b})` }}
        >
          {strip.prev ? (
            <span key={'p' + strip.k} className="rx-prev">
              {t('fx.rx_prev', { name: strip.prev })}
            </span>
          ) : null}
          <span key={'a' + strip.k} className="rx-a">
            <Icon id={`tag-${strip.a}`} size={32} />
          </span>
          <span key={'n' + strip.k} className="rx-name">
            {strip.name}
          </span>
          <span key={'b' + strip.k} className="rx-b">
            <Icon id={`tag-${strip.b}`} size={32} />
          </span>
          {strip.chain > 1 ? (
            <span key={'c' + strip.k} className="rx-chain">
              {t('fx.chain', { n: strip.chain })}
            </span>
          ) : null}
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
