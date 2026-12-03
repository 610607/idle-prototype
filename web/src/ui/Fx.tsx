// Feedback that rides on top of the page: loot flying from a tile to the resource gauges, and
// short banners for unlocks, new departments and recruits. Reactions on the map go up beside their
// tile (`Floats.tsx`); they come through here too. Nothing here blocks input (the layer
// ignores the pointer) or waits for anything: commands run first, the show follows.
import { useEffect, useLayoutEffect, useRef, useState, useSyncExternalStore, type CSSProperties } from 'react';
import { Icon } from '../icons';
import { notify, noticeStore } from './layers';

export type BannerTone = 'unlock' | 'good' | 'info';

export type FxEvent =
  | { kind: 'fly'; tile: number; items: { res: string; n: number }[] }
  | { kind: 'banner'; text: string; sub?: string; icon: string; tone: BannerTone }
  /** A reaction on a tile: its name (as on its card) and, short, what it did; `tag` colours it. */
  /** `amount`: the damage it dealt (its `effect` words it), summed when the same one goes off again. */
  | { kind: 'reaction'; tile: number; name: string; effect?: string; amount?: number; tag?: string };

type Listener = (e: FxEvent) => void;
const listeners = new Set<Listener>();

/** Where a tile's centre sits on screen; the board registers it (null while no board is shown). */
let tilePoint: (tile: number) => { x: number; y: number } | null = () => null;

export const fx = {
  emit(e: FxEvent) {
    for (const l of listeners) l(e);
  },
  /** Listen; returns the way to stop. */
  on(l: Listener): () => void {
    listeners.add(l);
    return () => listeners.delete(l);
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

const FLY_MS = 820;

/** Loot flying home. Banners go to the notice area (`notify` in layers.ts), not here. */
export function FxLayer() {
  const layer = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const on: Listener = (e) => {
      if (e.kind === 'reaction') return;
      if (e.kind === 'banner') {
        notify({ kind: 'banner', text: e.text, sub: e.sub, icon: e.icon, tone: e.tone });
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

  return <div className="fx-layer" ref={layer} aria-hidden />;
}

/** How far (px) the notice area keeps from what it sits beside. */
const NOTICE_GAP = 6;
/** Room a notice takes, to tell whether an open page would be under it. */
const NOTICE_ROOM = 96;

const shownRect = (sel: string): DOMRect | null => {
  const el = document.querySelector(sel);
  if (!el || !el.getClientRects().length) return null;
  const r = el.getBoundingClientRect();
  return r.width && r.height ? r : null;
};

/**
 * 通知区：横幅和提示条只在这里出现，一处摆放（docs/design-v2-ui.md 第十三节）。地图上：紧贴底栏
 * 最上面那一块的上沿（规划栏、地块面板出来时跟着让上去），手机上和地图控件相交时收窄；底栏上方压着打开的页面时
 * （手机）：顶栏下面那一条；没有底栏（选图页）：屏幕下沿。层级在面板之上、弹层和对话框之下，不接点击。
 */
export function NoticeArea() {
  const list = useSyncExternalStore(noticeStore.subscribe, noticeStore.get);
  const area = useRef<HTMLDivElement>(null);
  const [place, setPlace] = useState<CSSProperties>({ left: 0, right: 0, bottom: 16 });
  const any = list.length > 0;
  useLayoutEffect(() => {
    if (!any) return;
    const measure = () => {
      const W = window.innerWidth;
      const H = window.innerHeight;
      const dock = document.querySelector('.dock');
      // the topmost block the dock shows (the plan, the tile's panel, the bar, the keys)
      const blocks = dock ? [...dock.querySelectorAll(':scope > .dock-play > *, :scope > .navkeys')].filter((e) => e.getClientRects().length) : [];
      let next: CSSProperties;
      if (dock && blocks.length) {
        const d = dock.getBoundingClientRect();
        const cs = getComputedStyle(dock);
        const left = Math.round(d.left + (parseFloat(cs.paddingLeft) || 0));
        const right = Math.round(W - d.right + (parseFloat(cs.paddingRight) || 0));
        const top = Math.min(...blocks.map((e) => e.getBoundingClientRect().top));
        next = { left, right, bottom: Math.round(H - top + NOTICE_GAP), top: 'auto' };
        // a page over the map right above the dock (phones): the strip under the top bar instead
        const work = shownRect('.work');
        if (work && work.left < W - right && work.right > left && work.bottom > top - NOTICE_ROOM) {
          const pills = shownRect('.pills');
          next = { left, right, top: Math.round((pills?.bottom ?? 0) + NOTICE_GAP), bottom: 'auto' };
        } else if (W <= 900) {
          const controls = shownRect('.map-zoom');
          const bottom = H - Number(next.bottom);
          const height = area.current?.getBoundingClientRect().height ?? 0;
          if (controls && bottom > controls.top && bottom - height < controls.bottom + NOTICE_GAP) {
            next.right = Math.max(right, Math.ceil(W - controls.left + NOTICE_GAP));
          }
        }
      } else next = { left: 16, right: 16, bottom: 16, top: 'auto' };
      setPlace((p) => (JSON.stringify(p) === JSON.stringify(next) ? p : next));
    };
    measure();
    const ro = typeof ResizeObserver !== 'undefined' ? new ResizeObserver(measure) : null;
    if (area.current) ro?.observe(area.current);
    for (const s of ['.dock', '.dock-play', '.work', '.main', '.map-zoom']) {
      const el = document.querySelector(s);
      if (el) ro?.observe(el);
    }
    window.addEventListener('resize', measure);
    return () => {
      ro?.disconnect();
      window.removeEventListener('resize', measure);
    };
  }, [any, list]);
  return (
    <div ref={area} className="notice-area" style={place} role="status" data-layer="hint" aria-hidden={!any}>
      {list.map((n) =>
        n.kind === 'banner' ? (
          <div key={n.id} className={'banner ' + n.tone}>
            <Icon id={n.icon} size={32} />
            <div>
              <div className="banner-text">{n.text}</div>
              {n.sub ? <div className="banner-sub">{n.sub}</div> : null}
            </div>
          </div>
        ) : (
          <div key={n.id} className={'toast' + (n.tone === 'error' ? ' error' : '')}>
            <Icon id={n.icon} />
            {n.text}
          </div>
        ),
      )}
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
