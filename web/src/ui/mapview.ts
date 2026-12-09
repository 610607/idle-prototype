// 地图画面的共用部分（#288：小地图和大地图是同一个地图画面）：整数倍的缩放档、捏合 / 触控板 / 滚轮
// 缩放停在最近的整档、鼠标拖动平移、四周留白让任何一格都能拉到看得见的地方。大地图（Board.tsx）和
// 小地图（SkirmishBoard.tsx）都用这里，手感一样。
//
// 地图画面的结构：`.stage` 里一个 `.board-frame > .board-scroll > .board-world > svg`，上面浮着
// `.pills`（顶上），下面浮着 `.dock`（底下）；看得见的那块（`clearRect`）按这两样算。
import { useEffect, useLayoutEffect, useRef, useState, type RefObject } from 'react';
import { reducedMotion } from './Fx';

const ZOOM_KEY = 'idle-proto/v2/iso-zoom';
/** 鼠标按下后挪过这么多像素就是拖动，不是点。 */
export const DRAG_SLOP = 5;

const dpr = () => (typeof window !== 'undefined' && window.devicePixelRatio) || 1;
/** Zoom levels: whole device pixels per map pixel, from about half a screen pixel to four. */
export function zoomLevels(): number[] {
  const d = dpr();
  const out: number[] = [];
  for (let k = 1; k <= Math.round(4 * d); k++) if (k / d >= 0.45) out.push(k / d);
  return out.length ? out : [1];
}
function snapZoom(z: number): number {
  return zoomLevels().reduce((a, b) => (Math.abs(b - z) < Math.abs(a - z) ? b : a));
}
/** Where a pinch (or a wheel) that went from `from` to `z` comes to rest: the next whole level
 *  the way it was going, so a short pinch still gets somewhere; a slight one stays put. */
function settleZoom(z: number, from: number): number {
  const lv = zoomLevels();
  if (Math.abs(z / from - 1) < 0.08) return snapZoom(from);
  return z > from ? (lv.find((x) => x >= z - 1e-6) ?? lv[lv.length - 1]!) : ([...lv].reverse().find((x) => x <= z + 1e-6) ?? lv[0]!);
}
/** The next level in, or out, at least a fifth bigger or smaller (a phone's device pixels step
 *  finely: a third of a screen pixel each). */
export function stepZoom(z: number, dir: 1 | -1): number {
  const lv = zoomLevels();
  const far = dir > 0 ? lv.find((x) => x >= z * 1.2 - 1e-6) : [...lv].reverse().find((x) => x <= z / 1.2 + 1e-6);
  return far ?? (dir > 0 ? lv[lv.length - 1]! : lv[0]!);
}
export function savedZoom(): number | null {
  try {
    const z = Number(localStorage.getItem(ZOOM_KEY));
    return z > 0 ? snapZoom(z) : null;
  } catch {
    return null;
  }
}
export function saveZoom(z: number) {
  try {
    localStorage.setItem(ZOOM_KEY, String(z));
  } catch {
    // not remembered
  }
}
/** A length in screen pixels on the device grid. */
export const dev = (v: number) => Math.round(v * dpr()) / dpr();
export const instantScroll = () => reducedMotion() || Boolean(typeof window !== 'undefined' && (window as { __audit?: unknown }).__audit);

/** Where, on screen, what covers the bottom of the map starts: the bar, the plan or a sheet over
 *  the map, else the nav keys. */
export function coverTop(el: HTMLElement): number {
  const dock = el.closest('.stage')?.querySelector('.dock');
  const play = dock?.querySelector('.dock-play')?.getBoundingClientRect();
  if (play && play.height > 0) return play.top;
  return dock?.getBoundingClientRect().top ?? el.getBoundingClientRect().bottom;
}

/** The part of the map left in sight between the pills at the top, any open workspace sheet, and what covers the bottom. */
export function clearRect(el: HTMLElement): { left: number; right: number; top: number; bottom: number } {
  const er = el.getBoundingClientRect();
  const pills = el.closest('.stage')?.querySelector('.pills')?.getBoundingClientRect();
  const top = Math.max(er.top, pills?.bottom ?? er.top);
  const work = el.closest('.main')?.querySelector('.work')?.getBoundingClientRect();
  let right = er.right;
  let bottom = Math.min(er.bottom, coverTop(el));
  if (work && work.width > 0 && work.height > 0) {
    if (work.left > er.left + 80) right = Math.min(right, work.left);
    else if (work.top > top) bottom = Math.min(bottom, work.top);
  }
  return { left: er.left, right: Math.max(er.left + 1, right), top, bottom: Math.max(top + 1, bottom) };
}

/** The largest whole zoom that fits a map-pixel box in sight (between the pills and the bar). */
export function fitZoom(box: { w: number; h: number }, el: HTMLElement | null, widthOnly = false): number {
  const lv = zoomLevels();
  const c = el ? clearRect(el) : { left: 0, right: 390, top: 0, bottom: 600 };
  const [w, h] = [c.right - c.left - 16, c.bottom - c.top - 16];
  return [...lv].reverse().find((x) => box.w * x <= w && (widthOnly || box.h * x <= h)) ?? lv[0]!;
}

/** 缩放：现在的档、换档（`zoomTo`，屏幕上的一点或画面中间不动）。`anchor` 给要自己定不动点的
 *  地方用（设好再 `setZoom`）。`onZoom` 在玩家换档时调（大地图用它退出“全图”）。`remember`：换的档
 *  记在这台设备上、下次从它开始（大地图）；小地图每次进来按整张放得下的档开，不记。 */
export function useMapZoom(scrollRef: RefObject<HTMLDivElement | null>, svgRef: RefObject<SVGSVGElement | null>, onZoom?: () => void, remember = true) {
  const [zoom, setZoom] = useState(() => (remember ? (savedZoom() ?? 0) : 0));
  const zoomRef = useRef(zoom);
  // Zooming keeps the map point under the fingers (or the pointer, or the middle) where it was.
  const anchor = useRef<{ u: number; v: number; cx: number; cy: number } | null>(null);
  const zoomTo = (z: number, cx?: number, cy?: number, keep = true) => {
    const [el, svg] = [scrollRef.current, svgRef.current];
    const lv = zoomLevels();
    const next = Math.max(lv[0]!, Math.min(lv[lv.length - 1]!, z));
    if (!el || !svg || next === zoomRef.current) return;
    const [sr, er] = [svg.getBoundingClientRect(), el.getBoundingClientRect()];
    const [px, py] = [cx ?? er.left + er.width / 2, cy ?? er.top + er.height / 2];
    anchor.current = { u: (px - sr.left) / zoomRef.current, v: (py - sr.top) / zoomRef.current, cx: px, cy: py };
    zoomRef.current = next;
    setZoom(next);
    onZoom?.();
    if (keep && remember) saveZoom(next);
  };
  useLayoutEffect(() => {
    const [el, svg, a] = [scrollRef.current, svgRef.current, anchor.current];
    anchor.current = null;
    if (!el || !svg || !a) return;
    const sr = svg.getBoundingClientRect();
    el.scrollLeft += sr.left + a.u * zoom - a.cx;
    el.scrollTop += sr.top + a.v * zoom - a.cy;
  }, [zoom]); // eslint-disable-line react-hooks/exhaustive-deps
  return { zoom, setZoom, zoomRef, zoomTo, anchor };
}

/** Room on every side, in whole screen pixels, so any tile can be pulled clear of the pills, the
 *  bar and an open sheet (style.css has the same in viewport units as a first guess). Below, the
 *  room grows by what covers the map's bottom (the bar, the plan): the last row can still be
 *  pulled up into the part left in sight above it. */
export function useMapPad(scrollRef: RefObject<HTMLDivElement | null>) {
  const [pad, setPad] = useState<{ x: number; top: number; bottom: number } | null>(null);
  useLayoutEffect(() => {
    const el = scrollRef.current;
    if (!el) return;
    const fit = () => {
      const h = el.clientHeight;
      const cover = Math.max(0, el.getBoundingClientRect().bottom - coverTop(el));
      const next = { x: dev(el.clientWidth * 0.45), top: dev(h * 0.45), bottom: dev(Math.max(h * 0.45, cover + (h - cover) * 0.45)) };
      setPad((p) => (p && p.x === next.x && p.top === next.top && p.bottom === next.bottom ? p : next));
    };
    fit();
    const dock = el.closest('.stage')?.querySelector('.dock');
    const ro = typeof ResizeObserver !== 'undefined' ? new ResizeObserver(fit) : null;
    ro?.observe(el);
    if (dock) ro?.observe(dock);
    return () => ro?.disconnect();
  }, []); // eslint-disable-line react-hooks/exhaustive-deps
  return pad;
}

/** Pinch with two fingers, ctrl+wheel (a trackpad pinch), and dragging with the mouse. A pinch
 *  or a wheel goes through any zoom and settles on the nearest whole one when it stops. Returns
 *  whether the last press was a drag (the click that ends a drag is not a tap on a tile). */
export function useMapGestures(
  scrollRef: RefObject<HTMLDivElement | null>,
  zoomRef: RefObject<number>,
  zoomTo: (z: number, cx?: number, cy?: number, keep?: boolean) => void,
  svgRef?: RefObject<SVGSVGElement | null>,
  free = false,
) {
  const freeRef = useRef(free);
  freeRef.current = free;
  const dragged = useRef(false);
  // zoomTo changes every render; the listeners are set up once and call the newest one.
  const zoomToRef = useRef(zoomTo);
  zoomToRef.current = zoomTo;
  useEffect(() => {
    const el = scrollRef.current;
    if (!el) return;
    const zoomTo = (z: number, cx?: number, cy?: number, keep?: boolean) => zoomToRef.current(z, cx, cy, keep);
    let pinch: { d: number; z: number } | null = null;
    let settle = 0;
    // 手势进行中只给整张图（.board-world，小镇里有画布和两层 svg）加一个 CSS 缩放（合成层上放大缩小，不重排不重画），松手或滚轮停了才换成
    // 真的档位（#577）。缩放的原点是手势开始时手指（或指针）下的那一点，换档时它留在原处。
    let preview: { z0: number; z: number; x: number; y: number } | null = null;
    const previewTo = (z: number, x: number, y: number) => {
      const svg = (svgRef?.current?.closest('.board-world') as HTMLElement | null) ?? null;
      const lv = zoomLevels();
      if (!svg) return zoomTo(z, x, y, false);
      if (!preview) {
        const r = svg.getBoundingClientRect();
        preview = { z0: zoomRef.current, z: zoomRef.current, x, y };
        svg.style.transformOrigin = `${x - r.left}px ${y - r.top}px`;
        svg.style.willChange = 'transform';
      }
      preview.z = Math.max(lv[0]!, Math.min(lv[lv.length - 1]!, z));
      svg.style.transform = `scale(${preview.z / preview.z0})`;
    };
    const commit = (x?: number, y?: number) => {
      const svg = (svgRef?.current?.closest('.board-world') as HTMLElement | null) ?? null;
      if (!preview || !svg) return zoomTo(settleZoom(zoomRef.current, pinchFrom ?? zoomRef.current), x, y);
      const p = preview;
      preview = null;
      svg.style.transform = '';
      svg.style.transformOrigin = '';
      svg.style.willChange = '';
      // free：停在手指停的倍数（小镇画布用锐利双线性，不怕两档之间）；否则吸到整档
      zoomTo(freeRef.current ? p.z : settleZoom(p.z, p.z0), p.x, p.y);
    };
    let pinchFrom: number | null = null;
    const settleAt = (x?: number, y?: number) => {
      window.clearTimeout(settle);
      settle = window.setTimeout(() => {
        commit(x, y);
        pinchFrom = null;
      }, 160);
    };
    const span = (e: TouchEvent) => Math.hypot(e.touches[0]!.clientX - e.touches[1]!.clientX, e.touches[0]!.clientY - e.touches[1]!.clientY);
    const onStart = (e: TouchEvent) => {
      if (e.touches.length === 2) pinch = { d: span(e), z: preview?.z ?? zoomRef.current };
    };
    const onMove = (e: TouchEvent) => {
      if (!pinch || e.touches.length !== 2) return;
      e.preventDefault();
      const [x, y] = [(e.touches[0]!.clientX + e.touches[1]!.clientX) / 2, (e.touches[0]!.clientY + e.touches[1]!.clientY) / 2];
      pinchFrom ??= pinch.z;
      previewTo((pinch.z * span(e)) / Math.max(1, pinch.d), x, y);
    };
    const onEnd = (e: TouchEvent) => {
      if (e.touches.length < 2 && pinch) {
        pinch = null;
        commit();
        pinchFrom = null;
      }
    };
    const onWheel = (e: WheelEvent) => {
      if (!e.ctrlKey && !e.metaKey) return;
      e.preventDefault();
      pinchFrom ??= zoomRef.current;
      previewTo((preview?.z ?? zoomRef.current) * Math.exp(-e.deltaY / 300), e.clientX, e.clientY);
      settleAt(e.clientX, e.clientY);
    };
    let drag: { x: number; y: number; l: number; t: number; on: boolean } | null = null;
    const onDown = (e: PointerEvent) => {
      if (e.pointerType !== 'mouse' || e.button !== 0) return;
      dragged.current = false;
      drag = { x: e.clientX, y: e.clientY, l: el.scrollLeft, t: el.scrollTop, on: false };
    };
    const onPointerMove = (e: PointerEvent) => {
      if (!drag) return;
      const [dx, dy] = [e.clientX - drag.x, e.clientY - drag.y];
      if (!drag.on && Math.hypot(dx, dy) < DRAG_SLOP) return;
      drag.on = true;
      dragged.current = true;
      el.classList.add('dragging');
      el.scrollLeft = drag.l - dx;
      el.scrollTop = drag.t - dy;
    };
    const onUp = () => {
      drag = null;
      el.classList.remove('dragging');
    };
    const onClick = (e: MouseEvent) => {
      if (!dragged.current) return;
      dragged.current = false;
      e.stopPropagation();
      e.preventDefault();
    };
    el.addEventListener('touchstart', onStart, { passive: true });
    el.addEventListener('touchmove', onMove, { passive: false });
    el.addEventListener('touchend', onEnd);
    el.addEventListener('touchcancel', onEnd);
    el.addEventListener('wheel', onWheel, { passive: false });
    el.addEventListener('pointerdown', onDown);
    window.addEventListener('pointermove', onPointerMove);
    window.addEventListener('pointerup', onUp);
    el.addEventListener('click', onClick, true);
    return () => {
      window.clearTimeout(settle);
      el.removeEventListener('touchstart', onStart);
      el.removeEventListener('touchmove', onMove);
      el.removeEventListener('touchend', onEnd);
      el.removeEventListener('touchcancel', onEnd);
      el.removeEventListener('wheel', onWheel);
      el.removeEventListener('pointerdown', onDown);
      window.removeEventListener('pointermove', onPointerMove);
      window.removeEventListener('pointerup', onUp);
      el.removeEventListener('click', onClick, true);
    };
  }, []); // eslint-disable-line react-hooks/exhaustive-deps
  return dragged;
}
