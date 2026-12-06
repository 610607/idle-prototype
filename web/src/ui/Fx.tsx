// Feedback that rides on top of the page: loot flying from a tile to the resource gauges, and
// short banners for unlocks, new departments and recruits. Reactions on the map go up beside their
// tile (`Floats.tsx`); they come through here too. Nothing here blocks input (the layer
// ignores the pointer) or waits for anything: commands run first, the show follows.
import { useEffect, useLayoutEffect, useRef, useState, useSyncExternalStore, type CSSProperties } from 'react';
import { Icon } from '../icons';
import { notify, noticeStore } from './layers';

export type BannerTone = 'unlock' | 'good' | 'info' | 'big';

export type FxEvent =
  | { kind: 'fly'; tile: number; items: { res: string; n: number }[] }
  | { kind: 'banner'; text: string; sub?: string; icon: string; tone: BannerTone }
  /** A reaction on a tile: its name (as on its card) and, short, what it did; `tag` colours it. */
  /** `amount`: the damage it dealt (its `effect` words it), summed when the same one goes off again. */
  | { kind: 'reaction'; tile: number; name: string; effect?: string; amount?: number; tag?: string; tags?: string[]; second?: boolean }
  /** 爽点演出（`payoff.ts` 的级别）：1 小，落点那一格炸开一圈；2 大，再迸火星、棋盘一震；
   *  3 巨大，再加全屏一刻（朱印盖下、事件的话压在印旁）。没有落点的一、二档只靠横幅。 */
  | { kind: 'moment'; tier: 1 | 2 | 3; tile?: number; text?: string; icon?: string }
  /** 出击节奏：点一格，那一格往下一按（一圈菱形收拢）。 */
  | { kind: 'press'; tile: number }
  /** 出击节奏：一条路线按拍一格一格亮过去（出发、规划加站），`color` 是小队的颜色。 */
  | { kind: 'trail'; tiles: number[]; color?: string };

/** 连续出击（#187）：每支小队连赢了几趟（只是演出，不给奖励；页面重开从零记）。输一趟清零。 */
export const streaks = new Map<number, number>();
/** 每支小队已经记过的最后一趟（它的结束时刻）：同一趟只记一次。 */
export const streakSeen = new Map<number, number>();
/** 连胜到这些趟数时演出升一档：值是爽点档。 */
export const STREAK_STEPS: Record<number, 2 | 3> = { 3: 2, 5: 2, 10: 3 };

/** 演出的一拍（毫秒）：点、出发、命中、收获都落在这个步长上，同时到的错开一拍。 */
export const BEAT_MS = 120;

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
  /** 这一格现在在不在屏幕里（屏幕外的仗只留飘字，不炸环、不震棋盘）。 */
  onScreen(tile: number): boolean {
    const p = tilePoint(tile);
    return !!p && p.x >= 0 && p.y >= 0 && p.x <= window.innerWidth && p.y <= window.innerHeight;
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
/** 演出各档的时长（毫秒）。 */
const RING_MS = [0, 620, 820, 980] as const;
const SPARK_MS = 640;
const SHAKE_MS = 260;
const MOMENT_MS = 1700;
/** 全屏一刻正在演时，后到的三档只留横幅，不叠第二个印。 */
let momentUntil = 0;

/** 钉在格子上的演出（点格、路线、炸环、火星）：地图平移、缩放时跟着格子走。演完的自己出表。 */
const pinned = new Map<HTMLElement, number>();
/** 钉在格子上的演出画在棋盘里的这一层（`FxMapLayer`），和地图同层：盖在地图上的页面、窗口、栏都压在它上面。
 *  `tilePoint` 给的是屏幕坐标，这里换成这一层里的坐标。 */
let mapHost: HTMLElement | null = null;
function pin(el: HTMLElement, tile: number, at: { x: number; y: number }) {
  const box = mapHost?.getBoundingClientRect();
  el.style.left = `${at.x - (box?.left ?? 0)}px`;
  el.style.top = `${at.y - (box?.top ?? 0)}px`;
  pinned.set(el, tile);
}
/** 按格子现在在屏幕上的位置重摆钉住的演出。 */
function repin() {
  for (const [el, tile] of pinned) {
    if (!el.isConnected) {
      pinned.delete(el);
      continue;
    }
    const at = tilePoint(tile);
    if (!at) continue;
    pin(el, tile, at);
  }
}

/** 一格上炸开一圈（一档起），二档起再迸火星。 */
function burst(host: HTMLElement, tile: number, at: { x: number; y: number }, tier: 1 | 2 | 3) {
  const ring = document.createElement('div');
  ring.className = 'fx-ring t' + tier;
  pin(ring, tile, at);
  host.appendChild(ring);
  const grow = 1.4 + tier * 0.7;
  ring.animate(
    [
      { transform: 'translate(-50%, -50%) scale(0.3)', opacity: 1 },
      { transform: `translate(-50%, -50%) scale(${grow})`, opacity: 0 },
    ],
    { duration: RING_MS[tier], easing: 'steps(6, end)', fill: 'both' },
  ).onfinish = () => ring.remove();
  if (tier < 2) return;
  const n = tier === 3 ? 12 : 8;
  for (let k = 0; k < n; k++) {
    const a = (k / n) * Math.PI * 2 + 0.3;
    const r = 26 + tier * 12 + (k % 3) * 6;
    const sp = document.createElement('div');
    sp.className = 'fx-spark';
    pin(sp, tile, at);
    host.appendChild(sp);
    sp.animate(
      [
        { transform: 'translate(-50%, -50%)', opacity: 1 },
        { transform: `translate(calc(-50% + ${Math.round(Math.cos(a) * r)}px), calc(-50% + ${Math.round(Math.sin(a) * r * 0.6)}px))`, opacity: 0 },
      ],
      { duration: SPARK_MS, easing: 'steps(5, end)', fill: 'both' },
    ).onfinish = () => sp.remove();
  }
}

/** 棋盘一震（二档起）：只挪画面，不动布局。 */
function shake(tier: 2 | 3) {
  const board = document.querySelector<HTMLElement>('.board-frame');
  if (!board) return;
  const d = tier === 3 ? 4 : 2;
  board.animate(
    [{ transform: 'none' }, { transform: `translate(${d}px, 0)` }, { transform: `translate(-${d}px, ${d / 2}px)` }, { transform: `translate(${d / 2}px, -${d / 2}px)` }, { transform: 'none' }],
    { duration: SHAKE_MS, easing: 'steps(4, end)' },
  );
}

/** 全屏一刻（三档）：压暗一下，朱印盖下，事件的话在印下面。不接点击，到时自己散。 */
function stamp(host: HTMLElement, text?: string) {
  const el = document.createElement('div');
  el.className = 'fx-moment';
  const seal = document.createElement('div');
  seal.className = 'fx-seal';
  el.appendChild(seal);
  if (text) {
    const line = document.createElement('div');
    line.className = 'fx-moment-text';
    line.textContent = text;
    el.appendChild(line);
  }
  host.appendChild(el);
  seal.animate(
    [
      { transform: 'scale(2.4) rotate(-8deg)', opacity: 0 },
      { transform: 'scale(0.92) rotate(-8deg)', opacity: 1, offset: 0.16 },
      { transform: 'scale(1) rotate(-8deg)', opacity: 1, offset: 0.22 },
      { transform: 'scale(1) rotate(-8deg)', opacity: 1 },
    ],
    { duration: MOMENT_MS, easing: 'steps(8, end)', fill: 'both' },
  );
  el.animate([{ opacity: 1 }, { opacity: 1, offset: 0.8 }, { opacity: 0 }], { duration: MOMENT_MS, fill: 'both' }).onfinish = () => el.remove();
}

/** 点一格：一圈菱形从外往里收到格子上，两拍。 */
function press(host: HTMLElement, tile: number, at: { x: number; y: number }) {
  const el = document.createElement('div');
  el.className = 'fx-press';
  pin(el, tile, at);
  host.appendChild(el);
  el.animate(
    [
      { transform: 'translate(-50%, -50%) scale(1.7)', opacity: 0.2 },
      { transform: 'translate(-50%, -50%) scale(1)', opacity: 1, offset: 0.6 },
      { transform: 'translate(-50%, -50%) scale(0.9)', opacity: 0 },
    ],
    { duration: BEAT_MS * 2, easing: 'steps(3, end)', fill: 'both' },
  ).onfinish = () => el.remove();
}

/** 一条路线按拍亮过去：每格一个小菱形亮一下。路线长时每格的间隔缩短，整条不超过六拍。 */
function trail(host: HTMLElement, tiles: number[], color: string | undefined) {
  const gap = Math.min(BEAT_MS / 2, (BEAT_MS * 6) / Math.max(1, tiles.length));
  tiles.forEach((tile, k) => {
    const at = tilePoint(tile);
    if (!at) return;
    const el = document.createElement('div');
    el.className = 'fx-step';
    pin(el, tile, at);
    if (color) el.style.setProperty('--step', color);
    host.appendChild(el);
    el.animate(
      [
        { transform: 'translate(-50%, -50%) scale(0.5)', opacity: 0 },
        { transform: 'translate(-50%, -50%) scale(1)', opacity: 1, offset: 0.3 },
        { transform: 'translate(-50%, -50%) scale(1)', opacity: 0 },
      ],
      { duration: BEAT_MS * 3, delay: k * gap, easing: 'steps(3, end)', fill: 'both' },
    ).onfinish = () => el.remove();
  });
}

/** Loot flying home. Banners go to the notice area (`notify` in layers.ts), not here. */
export function FxLayer() {
  const layer = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const on: Listener = (e) => {
      if (e.kind === 'reaction') return;
      if (e.kind === 'press' || e.kind === 'trail') {
        const host = mapHost;
        if (!host || reducedMotion()) return;
        if (e.kind === 'trail') trail(host, e.tiles, e.color);
        else {
          const at = tilePoint(e.tile);
          if (at) press(host, e.tile, at);
        }
        return;
      }
      if (e.kind === 'moment') {
        const host = layer.current;
        const big = e.tier === 3 && Date.now() >= momentUntil;
        // 动画关着：只留横幅，三档的话也走横幅。
        if (!host || reducedMotion()) {
          if (e.tier === 3 && e.text) notify({ kind: 'banner', text: e.text, icon: e.icon ?? 'star', tone: 'big' });
          return;
        }
        const at = e.tile !== undefined ? tilePoint(e.tile) : null;
        if (at && mapHost) burst(mapHost, e.tile!, at, e.tier);
        if (e.tier >= 2) shake(e.tier as 2 | 3);
        if (big) {
          momentUntil = Date.now() + MOMENT_MS;
          stamp(host, e.text);
        } else if (e.tier === 3 && e.text) notify({ kind: 'banner', text: e.text, icon: e.icon ?? 'star', tone: 'big' });
        return;
      }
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
    // 地图平移（滚动）、缩放、窗口变大小：钉在格子上的演出跟着格子挪，一帧挪一次。
    let raf = 0;
    const follow = () => {
      if (raf || !pinned.size) return;
      raf = requestAnimationFrame(() => {
        raf = 0;
        repin();
      });
    };
    document.addEventListener('scroll', follow, { capture: true, passive: true });
    window.addEventListener('resize', follow);
    return () => {
      listeners.delete(on);
      document.removeEventListener('scroll', follow, { capture: true });
      window.removeEventListener('resize', follow);
      cancelAnimationFrame(raf);
    };
  }, []);

  return <div className="fx-layer" ref={layer} aria-hidden />;
}

/** 棋盘里的演出层：点格、路线、炸环、火星画在这里，和反应飘字同一层（压在地图上，压不过面板和栏），
 *  出了地图那一块就裁掉。棋盘（`Board.tsx`）挂它。 */
export function FxMapLayer() {
  const ref = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    mapHost = ref.current;
    return () => {
      if (mapHost === ref.current) mapHost = null;
    };
  }, []);
  return <div className="fx-map" ref={ref} aria-hidden />;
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
 * （手机）：顶栏下面那一条；宽屏底栏在右栏里：地图那一列的下沿；没有底栏（选图页）：屏幕下沿。层级在面板之上、弹层和对话框之下，不接点击。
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
      const stage = shownRect('.stage');
      if (dock?.closest('.work') && stage) {
        // wide screens: the dock is the right column's foot; notices go over the map, at its bottom
        next = { left: Math.round(stage.left + 16), right: Math.round(W - stage.right + 16), bottom: 16, top: 'auto' };
      } else if (dock && blocks.length) {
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
        } else if (W < 1024) {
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
