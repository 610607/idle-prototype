import { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { t } from '../i18n';
import { BoardIcon } from '../icons';
import type { TileView, View } from '../types';
import { adjacent, board, xy } from '../board';
import { facilityDef, shows, SQUAD_HEX, useCtx } from './common';
import { loopRoute, planFocus, planLocks } from './Plan';
import type { Game } from '../engine/client';
import { FightLayer, fightTiles } from './Fight';
import { fx } from './Fx';
import { BoardFloats } from './Floats';
import { Term } from './Term';

const C = 32; // cell size: one 16px pixel icon sits at 1:1 in the middle
const M = 14; // margin for coordinates
// Screen pixels per map pixel. The map pans under the controls and zooms by pinch, ctrl+wheel or
// the two buttons; the chosen scale is remembered on this device.
const ZOOM_DEFAULT = typeof window !== 'undefined' && window.matchMedia('(min-width: 901px)').matches ? 2 : 1.5;
const ZOOM_MIN = 0.75;
const ZOOM_MAX = 3;
const ZOOM_STEP = 1.25;
const ZOOM_KEY = 'idle-proto/v1/map-zoom';
const DRAG_SLOP = 5; // a mouse press that moves further than this pans instead of clicking
const clampZoom = (z: number) => Math.max(ZOOM_MIN, Math.min(ZOOM_MAX, z));
function savedZoom(): number {
  try {
    const z = Number(localStorage.getItem(ZOOM_KEY));
    return z > 0 ? clampZoom(z) : ZOOM_DEFAULT;
  } catch {
    return ZOOM_DEFAULT;
  }
}

/** District paint; the values live in style.css (--wash-0 … --wash-9). */
export const WASH = Array.from({ length: 10 }, (_, k) => `var(--wash-${k})`);

/** Board colours, all CSS variables from style.css. */
const COL = {
  sunk: 'var(--map-bg)',
  ink: 'var(--ink)',
  ink2: 'var(--ink-2)',
  ink3: 'var(--ink-3)',
  hazard: 'var(--hazard)',
  bad: 'var(--bad)',
  good: 'var(--good)',
  rift: 'var(--rift-lt)',
  riftDk: 'var(--rift-dk)',
  token: 'var(--map-token)',
  ground: 'var(--map-ground)',
};

function center(i: number): [number, number] {
  const [x, y] = xy(i);
  return [x * C + C / 2, y * C + C / 2];
}

/** Hover text of a tile: its label, then whether it is ours and whether it is on alert. */
function tileTitle(tile: TileView, game: Game): string {
  const former = tile.former ? (tile.former === 'housing' ? t('tile.former.housing') : t('tile.former.facility', { name: facilityDef(game, tile.former)?.name ?? tile.former })) : '';
  return `${tile.label}${former ? t('board.tile.former', { former }) : ''}${tile.owned ? t('board.tile.owned') : ''}${tile.alert ? t('board.tile.alert') : ''}`;
}

function tileIcon(t: TileView, game: Game): string | null {
  if (!t.revealed && t.terrain !== 'barrier') return null;
  switch (t.terrain) {
    case 'hq':
      return 'tile-hq';
    case 'rift':
      return t.rift ? `rift-${t.rift.kind}` : 'tile-rift';
    case 'special':
      return t.special ? `sp-${t.special}` : 'unknown';
    case 'barrier':
      return null;
    case 'city':
      if (t.owned) {
        if (t.usage === 'housing') return 'housing';
        if (t.usage === 'none') return null;
        // From the content: a scripted building stands before the build menu opens.
        return facilityDef(game, t.usage)?.icon ?? 'unknown';
      }
      return t.enemies[0]?.[0]?.icon ?? null;
    default:
      return null;
  }
}

/** Smallest square frame around the known tiles, a margin of fog around them, inside the board. */
const FRAME_MARGIN = 2;
const FRAME_MIN = 7;
function knownBounds(tiles: TileView[]): { x: number; y: number; w: number; h: number } {
  const { w, h } = board();
  let [x0, y0, x1, y1] = [w, h, -1, -1];
  for (const t of tiles) {
    if (!t.revealed && !t.owned) continue;
    const [x, y] = xy(t.i);
    [x0, y0, x1, y1] = [Math.min(x0, x), Math.min(y0, y), Math.max(x1, x), Math.max(y1, y)];
  }
  if (x1 < 0) return { x: 0, y: 0, w, h };
  const side = Math.min(w, h, Math.max(FRAME_MIN, x1 - x0 + 1 + FRAME_MARGIN * 2, y1 - y0 + 1 + FRAME_MARGIN * 2));
  const fit = (lo: number, hi: number, n: number) => Math.max(0, Math.min(n - side, Math.round((lo + hi) / 2 - (side - 1) / 2)));
  return { x: fit(x0, x1, w), y: fit(y0, y1, h), w: side, h: side };
}

/** Four L-shaped corner marks, like a viewfinder. */
function Brackets({ x, y, color, className }: { x: number; y: number; color: string; className?: string }) {
  const a = 7;
  const w = 2;
  const s = C - 1;
  return (
    <g className={className} fill={color} pointerEvents="none">
      <rect x={x - 1} y={y - 1} width={a} height={w} />
      <rect x={x - 1} y={y - 1} width={w} height={a} />
      <rect x={x + s - a + 1} y={y - 1} width={a} height={w} />
      <rect x={x + s - 1} y={y - 1} width={w} height={a} />
      <rect x={x - 1} y={y + s - 1} width={a} height={w} />
      <rect x={x - 1} y={y + s - a + 1} width={w} height={a} />
      <rect x={x + s - a + 1} y={y + s - 1} width={a} height={w} />
      <rect x={x + s - 1} y={y + s - a + 1} width={w} height={a} />
    </g>
  );
}

export function Board() {
  const { view, now, pages, plan, setPlan, planPreview, placing, setPlacing, run, focusTile, selectedTile, selectTile, game, toast } = useCtx();
  // A fixed map uses only part of the board: draw that rectangle (coordinates stay the board's).
  // A random map frames what is known so far (plus a margin), so the early game is not a speck
  // in a whole board of fog; the frame widens as the squads uncover more.
  const b = useMemo(() => view.bounds ?? knownBounds(view.tiles), [view.bounds, view.tiles]);
  const inside = (i: number) => {
    const [x, y] = xy(i);
    return x >= b.x && x < b.x + b.w && y >= b.y && y < b.y + b.h;
  };
  const tiles = view.tiles;
  const shown = tiles.filter((t) => inside(t.i));
  const top = pages[pages.length - 1];
  const district = top?.kind === 'district' ? top.district : null;
  const fighting = useMemo(() => fightTiles(view), [view]);
  const flashes = useTileFlashes(tiles);

  // Loot flies from a tile's centre on screen.
  const svgRef = useRef<SVGSVGElement>(null);
  const tilePoint = (i: number) => {
    const svg = svgRef.current;
    const m = svg?.getScreenCTM();
    if (!svg || !m || !svg.getClientRects().length) return null;
    const [x, y] = center(i);
    const p = new DOMPoint(x, y).matrixTransform(m);
    return { x: p.x, y: p.y };
  };
  useEffect(() => {
    fx.setTilePoint(tilePoint);
    return () => fx.setTilePoint(() => null);
  }, []); // eslint-disable-line react-hooks/exhaustive-deps

  // First predicted outcome per border tile from the 12h tide table.
  const nextTide = useMemo(() => {
    const m = new Map<number, { held: boolean; t: number }>();
    for (const e of view.tide) if (!m.has(e.tile) && !e.skipped) m.set(e.tile, { held: e.held, t: e.t });
    return m;
  }, [view.tide]);

  const edges = useMemo(() => {
    const district: string[] = [];
    const territory: string[] = [];
    for (const t of tiles) {
      const [x, y] = xy(t.i);
      if (x < b.x || x >= b.x + b.w || y < b.y || y >= b.y + b.h) continue;
      const right = x + 1 < b.x + b.w ? tiles[t.i + 1] : undefined;
      const down = y + 1 < b.y + b.h ? tiles[t.i + board().w] : undefined;
      for (const [o, dir] of [
        [right, 'r'],
        [down, 'd'],
      ] as const) {
        if (!o) continue;
        const seg = dir === 'r' ? `M${(x + 1) * C - 0.5} ${y * C}V${(y + 1) * C}` : `M${x * C} ${(y + 1) * C - 0.5}H${(x + 1) * C}`;
        if (t.owned !== o.owned) territory.push(seg);
        else if ((t.revealed || o.revealed) && t.district !== o.district) district.push(seg);
      }
    }
    return { district: district.join(''), territory: territory.join('') };
  }, [tiles, b.x, b.y, b.w, b.h]);

  const onTile = (tile: TileView) => {
    if (placing?.startsWith('@')) {
      // 重摆: the building on that tile comes here (two buildings change places).
      if (run({ cmd: 'move_building', from: Number(placing.slice(1)), to: tile.i }, t('tile.layout.moved'))) {
        setPlacing(null);
        selectTile(tile.i);
      }
      return;
    }
    if (placing) {
      // The buildings tab handed over a facility: this tap says where it goes.
      if (run({ cmd: 'build', tile: tile.i, facility: placing }, t('tile.build.done'))) {
        setPlacing(null);
        selectTile(tile.i);
      }
      return;
    }
    if (plan) {
      // 出击规划: a tap puts an anchor down; a tap on one takes it off (the others join up again).
      if (plan.anchors.includes(tile.i)) {
        setPlan({ ...plan, anchors: plan.anchors.filter((x) => x !== tile.i) });
        return;
      }
      const next = [...plan.anchors, tile.i];
      const loopOpen = shows(view, 'routes');
      const fits = (anchors: number[]) => {
        if (!anchors.length) return { ok: true, locks: [] as { tile: number; name: string }[], error: undefined as string | undefined };
        const a = game.previewSortie(plan.squad, anchors, false);
        if (a.ok || !loopOpen) return a;
        const b = game.previewSortie(plan.squad, anchors, true);
        return b.ok ? b : { ...a, locks: [...a.locks, ...b.locks] };
      };
      const after = fits(next);
      const lock = after.ok ? undefined : after.locks.find((l) => l.tile === tile.i);
      // A tile another squad holds, or one that breaks a plan that worked: the anchors stay as
      // they were and a line says why. A plan still being put together takes any tile.
      if (lock || (!after.ok && fits(plan.anchors).ok)) {
        toast(lock ? t('plan.locked', { tile: tile.label, name: lock.name }) : (after.error ?? t('app.cannot')));
        return;
      }
      setPlan({ ...plan, anchors: next });
      return;
    }
    // A second click on the selected tile puts its actions away.
    selectTile(selectedTile === tile.i ? null : tile.i);
  };

  const routes = view.squads
    // A one-off (出击一趟) is not drawn as a route: the squad marker shows where it goes; its
    // standing route, if any, still is. The squad being planned for shows the plan instead.
    .map((s, si) => ({ s, si, route: plan?.squad === s.id ? [] : loopRoute(s) }))
    .filter((r) => r.route.length > 0);
  const planSi = plan ? view.squads.findIndex((s) => s.id === plan.squad) : -1;

  const [ox, oy, wide, high] = [b.x * C, b.y * C, b.w * C, b.h * C];

  // The map is the bottom layer: it keeps its scale and pans under the floating controls.
  // It opens centred on the headquarters; when the drawn rectangle grows, what was on screen stays put.
  const scrollRef = useRef<HTMLDivElement>(null);
  const drawn = useRef<{ x: number; y: number } | null>(null);
  const [zoom, setZoom] = useState(savedZoom);
  const zoomRef = useRef(zoom);
  // Zooming keeps the map point under the fingers (or the pointer, or the middle) where it was.
  const anchor = useRef<{ u: number; v: number; cx: number; cy: number } | null>(null);
  const zoomTo = (z: number, cx?: number, cy?: number) => {
    const [el, svg] = [scrollRef.current, svgRef.current];
    const next = clampZoom(z);
    if (!el || !svg || next === zoomRef.current) return;
    const [sr, er] = [svg.getBoundingClientRect(), el.getBoundingClientRect()];
    const [px, py] = [cx ?? er.left + er.width / 2, cy ?? er.top + er.height / 2];
    anchor.current = { u: (px - sr.left) / zoomRef.current, v: (py - sr.top) / zoomRef.current, cx: px, cy: py };
    zoomRef.current = next;
    setZoom(next);
    try {
      localStorage.setItem(ZOOM_KEY, String(next));
    } catch {
      // not remembered
    }
  };
  useLayoutEffect(() => {
    const [el, svg, a] = [scrollRef.current, svgRef.current, anchor.current];
    anchor.current = null;
    if (!el || !svg || !a) return;
    const sr = svg.getBoundingClientRect();
    el.scrollLeft += sr.left + a.u * zoom - a.cx;
    el.scrollTop += sr.top + a.v * zoom - a.cy;
  }, [zoom]);

  // Pinch with two fingers, ctrl+wheel (a trackpad pinch), and dragging with the mouse.
  const dragged = useRef(false);
  useEffect(() => {
    const el = scrollRef.current;
    if (!el) return;
    let pinch: { d: number; z: number } | null = null;
    const span = (e: TouchEvent) => Math.hypot(e.touches[0].clientX - e.touches[1].clientX, e.touches[0].clientY - e.touches[1].clientY);
    const onStart = (e: TouchEvent) => {
      if (e.touches.length === 2) pinch = { d: span(e), z: zoomRef.current };
    };
    const onMove = (e: TouchEvent) => {
      if (!pinch || e.touches.length !== 2) return;
      e.preventDefault();
      zoomTo((pinch.z * span(e)) / Math.max(1, pinch.d), (e.touches[0].clientX + e.touches[1].clientX) / 2, (e.touches[0].clientY + e.touches[1].clientY) / 2);
    };
    const onEnd = (e: TouchEvent) => {
      if (e.touches.length < 2) pinch = null;
    };
    const onWheel = (e: WheelEvent) => {
      if (!e.ctrlKey && !e.metaKey) return;
      e.preventDefault();
      zoomTo(zoomRef.current * Math.exp(-e.deltaY / 300), e.clientX, e.clientY);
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
    // The click that ends a drag is not a tap on a tile.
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

  // The chosen tile stays in sight: when the bar or the sheet over the bottom of the map (or the
  // pills at the top) would cover it, the map slides just far enough to clear it.
  // While planning, what is kept in sight is the whole plan: its anchors and the way between them.
  const planRoute = planFocus(planPreview)?.route ?? [];
  const planStart = plan ? planHome(view, planRoute) : undefined;
  const keptTiles = plan ? [...plan.anchors, ...planRoute, ...(planStart !== undefined ? [planStart] : [])] : selectedTile !== null ? [selectedTile] : [];
  const kept = keptTiles.length
    ? keptTiles.map(xy).reduce(([x0, y0, x1, y1], [x, y]) => [Math.min(x0, x), Math.min(y0, y), Math.max(x1, x), Math.max(y1, y)], [Infinity, Infinity, -Infinity, -Infinity])
    : null;
  const keptKey = kept?.join(',') ?? '';
  useEffect(() => {
    const el = scrollRef.current;
    if (!el || kept === null) return;
    const [x0, y0, x1, y1] = kept;
    const stage = el.closest('.stage');
    const dock = stage?.querySelector('.dock');
    const reveal = () => {
      const svg = svgRef.current;
      const m = svg?.getScreenCTM();
      if (!svg || !m) return;
      const a = new DOMPoint(x0 * C, y0 * C).matrixTransform(m);
      const z = new DOMPoint((x1 + 1) * C, (y1 + 1) * C).matrixTransform(m);
      const er = el.getBoundingClientRect();
      const pad = 12;
      const top = (stage?.querySelector('.pills')?.getBoundingClientRect().bottom ?? er.top) + pad;
      const cover = dock?.querySelector('.dock-play')?.getBoundingClientRect().top ?? dock?.getBoundingClientRect().top ?? er.bottom;
      // A sheet taller than the room left for the map: the tile goes right under the pills.
      const bottom = Math.max(top + (z.y - a.y), Math.min(er.bottom, cover) - pad);
      // Taller or wider than the room: its top (left) edge wins.
      const dy = z.y > bottom ? Math.min(z.y - bottom, a.y - top) : a.y < top ? a.y - top : 0;
      const dx = z.x > er.right - pad ? Math.min(z.x - (er.right - pad), a.x - (er.left + pad)) : a.x < er.left + pad ? a.x - (er.left + pad) : 0;
      if (dx || dy) el.scrollBy({ left: dx, top: dy, behavior: 'smooth' });
    };
    const raf = requestAnimationFrame(reveal);
    const ro = dock && typeof ResizeObserver !== 'undefined' ? new ResizeObserver(reveal) : null;
    if (ro && dock) ro.observe(dock);
    return () => {
      cancelAnimationFrame(raf);
      ro?.disconnect();
    };
  }, [keptKey]); // eslint-disable-line react-hooks/exhaustive-deps
  useLayoutEffect(() => {
    const el = scrollRef.current;
    if (!el) return;
    const before = drawn.current;
    drawn.current = { x: b.x, y: b.y };
    if (before) {
      el.scrollLeft += (before.x - b.x) * C * zoomRef.current;
      el.scrollTop += (before.y - b.y) * C * zoomRef.current;
      return;
    }
    const hq = tiles.find((t) => t.terrain === 'hq');
    const svg = svgRef.current;
    if (!hq || !svg) return;
    const [cx, cy] = center(hq.i);
    const cs = getComputedStyle(el);
    const [pt, pb, pl, pr] = [cs.paddingTop, cs.paddingBottom, cs.paddingLeft, cs.paddingRight].map((v) => parseFloat(v) || 0);
    const [sr, er] = [svg.getBoundingClientRect(), el.getBoundingClientRect()];
    el.scrollLeft += sr.left - er.left + (cx - ox + M) * zoomRef.current - (pl + (el.clientWidth - pl - pr) / 2);
    el.scrollTop += sr.top - er.top + (cy - oy + M) * zoomRef.current - (pt + (el.clientHeight - pt - pb) / 2);
  }, [b.x, b.y]); // eslint-disable-line react-hooks/exhaustive-deps

  return (
    <div className="board-frame">
      <div className="board-scroll" ref={scrollRef}>
      <svg ref={svgRef} className="board" style={{ width: (wide + M + 2) * zoom, height: (high + M + 2) * zoom }} viewBox={`${ox - M} ${oy - M} ${wide + M + 2} ${high + M + 2}`} role="img" aria-label={t('board.map_label')}>
        <defs>
          {/* fog: one continuous sheet with a faint diagonal hatch, darker than anything known */}
          <pattern id="fog" width="6" height="6" patternUnits="userSpaceOnUse">
            <rect width="6" height="6" fill="var(--map-fog)" />
            <rect x="0" y="5" width="1" height="1" fill="var(--map-fog-2)" />
            <rect x="1" y="4" width="1" height="1" fill="var(--map-fog-2)" />
            <rect x="2" y="3" width="1" height="1" fill="var(--map-fog-2)" />
            <rect x="3" y="2" width="1" height="1" fill="var(--map-fog-2)" />
            <rect x="4" y="1" width="1" height="1" fill="var(--map-fog-2)" />
            <rect x="5" y="0" width="1" height="1" fill="var(--map-fog-2)" />
          </pattern>
          {/* rubble: chunky broken concrete inside a raised block */}
          <pattern id="rubble" width="9" height="9" patternUnits="userSpaceOnUse">
            <rect width="9" height="9" fill="var(--map-barrier)" />
            <rect x="0" y="0" width="4" height="3" fill="var(--map-chunk)" />
            <rect x="0" y="3" width="4" height="1" fill="var(--map-chunk-dk)" />
            <rect x="5" y="1" width="3" height="3" fill="var(--map-chunk-dk)" />
            <rect x="1" y="5" width="3" height="3" fill="var(--map-chunk)" />
            <rect x="1" y="8" width="3" height="1" fill="var(--map-chunk-dk)" />
            <rect x="6" y="6" width="3" height="2" fill="var(--map-chunk-dk)" />
            <rect x="5" y="5" width="1" height="1" fill="var(--map-barrier-hi)" />
          </pattern>
          {/* concrete grain over owned ground */}
          <pattern id="grain" width="6" height="6" patternUnits="userSpaceOnUse">
            <rect x="1" y="1" width="1" height="1" fill="#000" opacity="0.18" />
            <rect x="4" y="3" width="1" height="1" fill="#fff" opacity="0.07" />
            <rect x="2" y="5" width="1" height="1" fill="#000" opacity="0.12" />
          </pattern>
          {/* rift: violet cracks */}
          <pattern id="crack" width="8" height="8" patternUnits="userSpaceOnUse">
            <rect x="1" y="2" width="2" height="1" fill="var(--map-crack)" opacity="0.7" />
            <rect x="3" y="3" width="1" height="2" fill="var(--map-crack)" opacity="0.7" />
            <rect x="5" y="6" width="2" height="1" fill="var(--map-crack)" opacity="0.5" />
          </pattern>
          <pattern id="alert" width="8" height="8" patternUnits="userSpaceOnUse" patternTransform="rotate(45)">
            <rect width="3" height="8" fill={COL.bad} opacity="0.4" />
          </pattern>
          <pattern id="hq" width="6" height="6" patternUnits="userSpaceOnUse" patternTransform="rotate(45)">
            <rect width="3" height="6" fill={COL.hazard} />
            <rect x="3" width="3" height="6" fill="var(--hazard-ink)" />
          </pattern>
        </defs>

        {/* coordinates */}
        {Array.from({ length: b.w }, (_, k) => (
          <text key={'cx' + k} x={(b.x + k) * C + C / 2} y={oy - 4} textAnchor="middle" className="label">
            {String.fromCharCode(65 + b.x + k)}
          </text>
        ))}
        {Array.from({ length: b.h }, (_, k) => (
          <text key={'cy' + k} x={ox - 4} y={(b.y + k) * C + C / 2 + 3.5} textAnchor="end" className="label">
            {b.y + k + 1}
          </text>
        ))}

        <rect x={ox - 1} y={oy - 1} width={wide + 1} height={high + 1} fill={COL.sunk} />

        {/* tiles */}
        {shown.map((t) => {
          const [x, y] = xy(t.i);
          const px = x * C;
          const py = y * C;
          const w = C - 1;
          const hidden = !t.revealed && t.terrain !== 'barrier';
          const wash = t.district !== undefined ? WASH[t.district % WASH.length]! : 'var(--steel)';
          // A tile being fought over draws its enemy in the fight layer.
          const icon = fighting.has(t.i) && !t.owned && t.terrain === 'city' ? null : tileIcon(t, game);
          const tide = nextTide.get(t.i);
          const soon = t.next_surge !== undefined && t.next_surge - now < 1800;
          let ground: React.ReactNode;
          // Fog fills the whole cell so the unknown reads as one sheet; known tiles keep a 1px gutter.
          if (hidden) ground = <rect x={px} y={py} width={C} height={C} fill="url(#fog)" />;
          else if (t.terrain === 'barrier')
            ground = (
              <>
                <rect x={px} y={py} width={w} height={w} fill="url(#rubble)" />
                <rect x={px} y={py} width={w} height={2} fill="var(--map-barrier-hi)" />
                <rect x={px} y={py} width={2} height={w} fill="var(--map-barrier-hi)" />
                <rect x={px} y={py + w - 3} width={w} height={3} fill="var(--map-barrier-lo)" />
                <rect x={px + w - 2} y={py} width={2} height={w} fill="var(--map-barrier-lo)" />
              </>
            );
          else if (t.terrain === 'rift')
            ground = (
              <>
                <rect x={px} y={py} width={w} height={w} fill={t.owned ? 'var(--map-rift-own)' : 'var(--map-rift)'} />
                <rect x={px} y={py} width={w} height={w} fill="url(#crack)" />
                <rect x={px + 0.5} y={py + 0.5} width={w - 1} height={w - 1} fill="none" stroke="var(--map-crack)" strokeOpacity={0.45} />
              </>
            );
          else if (t.terrain === 'hq')
            ground = (
              <>
                <rect x={px} y={py} width={w} height={w} fill="url(#hq)" />
                <rect x={px + 3} y={py + 3} width={w - 6} height={w - 6} fill="var(--map-hq)" />
                <rect x={px + 3} y={py + 3} width={w - 6} height={1} fill="#fff" opacity={0.18} />
              </>
            );
          else if (t.owned)
            // our land: the district's paint at full strength, lit from the top-left like a plate
            ground = (
              <>
                <rect x={px} y={py} width={w} height={w} fill={wash} />
                <rect x={px} y={py} width={w} height={w} fill="url(#grain)" />
                <rect x={px} y={py} width={w} height={1} fill="#fff" opacity={0.16} />
                <rect x={px} y={py} width={1} height={w} fill="#fff" opacity={0.08} />
                <rect x={px} y={py + w - 1} width={w} height={1} fill="#000" opacity={0.3} />
              </>
            );
          else
            // known ground, not ours: flat concrete with a hint of the district's paint
            ground = (
              <>
                <rect x={px} y={py} width={w} height={w} fill={COL.ground} />
                <rect x={px} y={py} width={w} height={w} fill={wash} opacity={0.3} />
                <rect x={px} y={py} width={w} height={1} fill="#fff" opacity={0.05} />
              </>
            );
          // icon colour by what the thing is: enemies violet, points of interest hazard, our buildings enamel
          const enemy = !t.owned && t.terrain === 'city' && !!icon;
          const iconColor =
            t.terrain === 'hq'
              ? 'var(--hazard-ink)'
              : t.terrain === 'special'
                ? COL.hazard
                : t.terrain === 'rift'
                  ? COL.rift
                  : enemy
                    ? COL.rift
                    : t.usage === 'housing'
                      ? COL.ink2
                      : COL.ink;
          return (
            <g key={t.i} className="tile" onClick={() => onTile(t)}>
              {ground}
              {t.alert ? <rect x={px} y={py} width={w} height={w} fill="url(#alert)" /> : null}
              {icon ? (
                // Beaten (claimable) ground keeps only a ghost of what lived there.
                <g opacity={enemy && t.claimable ? 0.3 : undefined}>
                  {/* enemies sit on a dark token so the otherworld reads as pieces on the board */}
                  {enemy ? <rect x={px + 6.5} y={py + 3.5} width={19} height={19} fill={COL.token} stroke={COL.riftDk} strokeWidth={1} /> : null}
                  <BoardIcon id={icon} x={px + C / 2} y={py + C / 2 - 3} size={16} color={iconColor} accent={t.terrain === 'hq' ? 'var(--hazard-ink)' : undefined} />
                </g>
              ) : null}
              {/* wardenship: progress toward claim on unowned tiles, stability on owned ones */}
              {t.revealed && t.terrain !== 'barrier' && t.terrain !== 'hq' && (t.owned || t.warden > 0) ? (
                <g pointerEvents="none">
                  <rect x={px + 4} y={py + C - 7} width={C - 9} height={4} fill={COL.sunk} />
                  <rect
                    className={'warden' + (flashes.get(t.i) === 'warden' ? ' up' : '')}
                    x={px + 5}
                    y={py + C - 6}
                    style={{ width: Math.round(((C - 11) * Math.max(0, Math.min(100, t.warden))) / 100) }}
                    height={2}
                    fill={t.owned ? (t.warden <= 25 ? COL.bad : COL.ink2) : COL.good}
                  />
                </g>
              ) : null}
              {/* next surge: a dog-ear in the top-left corner, red when it is predicted lost */}
              {tide && !t.alert && (!tide.held || soon) ? (
                <path d={`M${px} ${py}h9l-9 9z`} fill={tide.held ? COL.ink3 : COL.bad} pointerEvents="none" />
              ) : null}
              {t.garrison !== undefined ? (
                <g pointerEvents="none">
                  <rect x={px + C - 9} y={py + 3} width={1} height={8} fill={COL.ink} />
                  <rect x={px + C - 8} y={py + 3} width={5} height={4} fill={COL.hazard} />
                </g>
              ) : null}
              {/* building level: one pip per level above the first, bottom-left */}
              {t.upgrade && t.upgrade.level > 1 && !t.alert ? (
                <g pointerEvents="none">
                  {Array.from({ length: t.upgrade.level - 1 }, (_, k) => (
                    <rect key={k} x={px + 3 + k * 5} y={py + w - 7} width={4} height={4} fill={COL.good} stroke={COL.sunk} strokeWidth={1} />
                  ))}
                </g>
              ) : null}
              {t.claimable ? (
                <rect x={px + 2} y={py + 2} width={w - 4} height={w - 4} fill="none" stroke={COL.good} strokeWidth={2} strokeDasharray="4 3" className="pulse" pointerEvents="none" />
              ) : null}
              {t.alert ? (
                <g className="pulse" pointerEvents="none">
                  <rect x={px + C - 11} y={py + 1} width={9} height={11} fill={COL.bad} />
                  <rect x={px + C - 7} y={py + 3} width={2} height={5} fill={COL.ink} />
                  <rect x={px + C - 7} y={py + 9} width={2} height={2} fill={COL.ink} />
                </g>
              ) : null}
              <rect className="hover" x={px + 0.5} y={py + 0.5} width={w - 1} height={w - 1} fill="none" stroke={COL.ink} strokeWidth={1} pointerEvents="none" />
              <title>{tileTitle(t, game)}</title>
            </g>
          );
        })}

        {/* 邻格联动: a dot on the seam between two buildings that work on each other */}
        {view.tiles.flatMap((t) =>
          (t.links ?? []).map((l) => {
            const [ax, ay] = center(t.i);
            const [bx, by] = center(l.near);
            const [x, y] = [(ax + bx) / 2, (ay + by) / 2];
            const up = l.pct >= 0;
            return (
              <g key={`l${t.i}-${l.near}`} pointerEvents="none">
                <rect x={x - 4} y={y - 4} width={8} height={8} fill={up ? COL.good : COL.bad} stroke={COL.sunk} strokeWidth={1} />
                <rect x={x - 2} y={y - 0.5} width={4} height={1} fill={COL.sunk} />
                {up ? <rect x={x - 0.5} y={y - 2} width={1} height={4} fill={COL.sunk} /> : null}
              </g>
            );
          }),
        )}

        {/* district and territory lines */}
        <path d={edges.district} stroke={COL.ink3} strokeOpacity={0.55} strokeWidth={1} fill="none" strokeDasharray="2 2" pointerEvents="none" />
        <path d={edges.territory} stroke="var(--hazard-ink)" strokeWidth={4} fill="none" strokeLinecap="square" pointerEvents="none" />
        <path d={edges.territory} stroke={COL.hazard} strokeWidth={2} fill="none" strokeLinecap="square" pointerEvents="none" />

        {/* transit-map routes */}
        {routes.map(({ s, si, route }) => {
          const off = (si === 0 ? -1 : 1) * (routes.length > 1 ? 3 : 0);
          const pts = route.map((i) => center(i)).map(([x, y]) => [x + off, y + off] as const);
          const color = SQUAD_HEX[si % SQUAD_HEX.length];
          const d = pts.map(([x, y], k) => `${k ? 'L' : 'M'}${x} ${y}`).join('');
          return (
            <g key={'r' + s.id} pointerEvents="none" opacity={plan ? 0.45 : undefined}>
              {pts.length > 1 ? <path d={d} stroke={COL.sunk} strokeWidth={7} fill="none" strokeLinecap="square" strokeLinejoin="miter" /> : null}
              {pts.length > 1 ? <path d={d} stroke={color} strokeWidth={3} fill="none" strokeLinecap="square" strokeLinejoin="miter" /> : null}
              {pts.map(([x, y], k) => {
                const last = k === pts.length - 1;
                const r = last ? 5 : 4;
                return <rect key={k} x={x - r} y={y - r} width={r * 2} height={r * 2} fill={last ? color : COL.sunk} stroke={color} strokeWidth={2} />;
              })}
            </g>
          );
        })}

        {/* squads on the move, fights played back on their tiles */}
        <FightLayer game={game} view={view} />

        {/* 出击规划 (over the fights): the way the engine filled in, the anchors numbered, the tiles other squads hold */}
        {plan && planSi >= 0 ? <PlanLayer plan={plan} color={SQUAD_HEX[planSi % SQUAD_HEX.length]!} view={view} preview={planPreview} /> : null}

        {/* a tile just claimed flips to our colour with a flash */}
        {[...flashes].map(([i, kind]) =>
          kind === 'claim' ? (
            <g key={'f' + i} pointerEvents="none">
              <rect className="fx-claim" x={xy(i)[0] * C} y={xy(i)[1] * C} width={C - 1} height={C - 1} fill="var(--hazard)" />
              <rect className="fx-ring" x={xy(i)[0] * C} y={xy(i)[1] * C} width={C - 1} height={C - 1} fill="none" stroke="var(--hazard)" strokeWidth={2} />
            </g>
          ) : null,
        )}

        {district !== null
          ? tiles
              .filter((t) => t.district === district)
              .map((t) => (
                <rect key={'d' + t.i} x={xy(t.i)[0] * C + 1} y={xy(t.i)[1] * C + 1} width={C - 3} height={C - 3} fill={COL.hazard} fillOpacity={0.12} stroke={COL.hazard} strokeWidth={2} pointerEvents="none" />
              ))
          : null}
        {selectedTile !== null && !plan ? <Brackets x={xy(selectedTile)[0] * C} y={xy(selectedTile)[1] * C} color={COL.hazard} /> : null}
        {focusTile !== null && focusTile !== selectedTile ? <Brackets x={xy(focusTile)[0] * C} y={xy(focusTile)[1] * C} color={COL.ink} className="pulse" /> : null}
      </svg>
      </div>
      {/* reactions rising beside their tiles */}
      <BoardFloats scrollRef={scrollRef} point={tilePoint} half={(C / 2) * zoom} />
      <Legend view={view} />
      <div className="map-zoom">
        <button type="button" onClick={() => zoomTo(zoomRef.current * ZOOM_STEP)} disabled={zoom >= ZOOM_MAX} aria-label={t('board.zoom.in')} title={t('board.zoom.in')}>
          <svg width="14" height="14" viewBox="0 0 14 14" aria-hidden><path d="M2 6h10v2H2zM6 2h2v10H6z" fill="currentColor" /></svg>
        </button>
        <button type="button" onClick={() => zoomTo(zoomRef.current / ZOOM_STEP)} disabled={zoom <= ZOOM_MIN} aria-label={t('board.zoom.out')} title={t('board.zoom.out')}>
          <svg width="14" height="14" viewBox="0 0 14 14" aria-hidden><path d="M2 6h10v2H2z" fill="currentColor" /></svg>
        </button>
      </div>
    </div>
  );
}

/** Squares as a path through tile centres, each step along one axis (an L between two tiles that
 *  are not in a line), so a closing leg reads as a walk over the grid. */
function gridPath(pts: [number, number][], downFirst = false): string {
  let d = '';
  pts.forEach(([x, y], k) => {
    if (!k) d += `M${x} ${y}`;
    else if (downFirst) d += `V${y}H${x}`;
    else {
      const [px] = pts[k - 1]!;
      if (px !== x) d += `H${x}`;
      d += `V${y}`;
    }
  });
  return d;
}

/** Where a planned way sets out from: a tile of ours beside its first tile (none when that is ours). */
function planHome(view: View, route: number[]): number | undefined {
  const first = route[0];
  return first === undefined || view.tiles[first]!.owned ? undefined : view.tiles.find((x) => x.owned && adjacent(x.i, first))?.i;
}

/** The plan on the board: the route the engine filled in (solid), back to our ground as a ring
 *  when it closes or as a dashed line beside it when it walks back the same way, a numbered pin on
 *  each anchor, and the tiles other squads hold darkened with a padlock in their colour. */
function PlanLayer({ plan, color, view, preview }: { plan: { squad: number; anchors: number[] }; color: string; view: View; preview: import('./Plan').PlanView | null }) {
  const focus = planFocus(preview);
  const route = focus?.route ?? [];
  const locks = planLocks(preview);
  // Where it sets out from: a tile of ours beside the first tile of the way. A ring comes back to
  // it over our ground (drawn as a step down or up, then across).
  const home = planHome(view, route);
  const out = (home !== undefined ? [home, ...route] : route).map((i) => center(i));
  const go = gridPath(out);
  const back = focus?.closed
    ? gridPath([out[out.length - 1]!, out[0]!], true)
    : gridPath(out.map(([x, y]) => [x + 5, y + 5] as [number, number]).reverse());
  const anchors = new Set(plan.anchors);
  const stopped = focus?.stopped;
  return (
    <g pointerEvents="none" className="plan-layer">
      {[...locks].map(([tile, l]) => {
        const [x, y] = xy(tile);
        const [px, py] = [x * C, y * C];
        const lc = SQUAD_HEX[Math.max(0, view.squads.findIndex((s) => s.id === l.squad)) % SQUAD_HEX.length];
        return (
          <g key={'k' + tile}>
            <rect x={px} y={py} width={C - 1} height={C - 1} fill={COL.sunk} opacity={0.65} />
            {/* padlock: shackle over a body, in the holding squad's colour */}
            <rect x={px + C - 16} y={py + 1} width={14} height={15} fill={COL.sunk} stroke={lc} strokeWidth={1} />
            <rect x={px + C - 12} y={py + 3} width={6} height={6} fill="none" stroke={lc} strokeWidth={2} />
            <rect x={px + C - 14} y={py + 8} width={10} height={6} fill={lc} />
            <rect x={px + C - 10} y={py + 10} width={2} height={2} fill={COL.sunk} />
          </g>
        );
      })}
      {out.length > 1 ? (
        <>
          <path d={back} stroke={COL.sunk} strokeWidth={6} fill="none" strokeLinecap="square" opacity={focus?.closed ? 1 : 0.6} />
          <path d={back} stroke={color} strokeWidth={focus?.closed ? 3 : 2} fill="none" strokeLinecap="square" strokeDasharray={focus?.closed ? undefined : '4 3'} />
          <path d={go} stroke={COL.sunk} strokeWidth={7} fill="none" strokeLinecap="square" strokeLinejoin="miter" />
          <path d={go} stroke={color} strokeWidth={3} fill="none" strokeLinecap="square" strokeLinejoin="miter" />
        </>
      ) : null}
      {route.map((i) => {
        if (anchors.has(i)) return null;
        const [x, y] = center(i);
        return <rect key={'w' + i} x={x - 3} y={y - 3} width={6} height={6} fill={COL.sunk} stroke={color} strokeWidth={2} />;
      })}
      {stopped !== undefined ? <Brackets x={xy(stopped)[0] * C} y={xy(stopped)[1] * C} color={COL.bad} /> : null}
      {plan.anchors.map((i, k) => {
        const [x, y] = center(i);
        return (
          <g key={'a' + i}>
            <rect x={x - 7} y={y - 7} width={14} height={14} fill={color} stroke={COL.sunk} strokeWidth={2} />
            <text x={x} y={y + 4.5} textAnchor="middle" fontSize="13" fontFamily="VT323, monospace" fill={COL.sunk}>
              {k + 1}
            </text>
          </g>
        );
      })}
    </g>
  );
}

/** A little tile for the legend, painted with the board's own patterns. */
function Swatch({ children }: { children: React.ReactNode }) {
  return (
    <svg width="16" height="16" viewBox="0 0 16 16" shapeRendering="crispEdges" aria-hidden>
      {children}
    </svg>
  );
}

function Legend({ view }: { view: View }) {
  // Only what this map can show: no surges, garrisons or rifts before their systems open.
  const threat = !!view.threat;
  const rifts = view.tiles.some((x) => x.terrain === 'rift' && (x.revealed || x.owned));
  const row = (swatch: React.ReactNode, text: React.ReactNode) => (
    <span>
      {swatch}
      {text}
    </span>
  );
  // Folded by default: the map itself comes first.
  return (
    <details className="legend">
      <summary>{t('board.legend.title')}</summary>
      <div className="board-legend">
      {row(
        <Swatch>
          <rect width="16" height="16" fill="url(#fog)" />
        </Swatch>,
        t('terrain.unknown'),
      )}
      {row(
        <Swatch>
          <rect width="16" height="16" fill={COL.ground} />
          <rect width="16" height="16" fill={WASH[1]} opacity={0.3} />
        </Swatch>,
        t('terrain.city'),
      )}
      {row(
        <Swatch>
          <rect width="16" height="16" fill={WASH[1]} />
          <rect width="16" height="1" fill="#fff" opacity={0.16} />
          <path d="M1 16V1H16" stroke={COL.hazard} strokeWidth="2" fill="none" />
        </Swatch>,
        t('board.legend.owned'),
      )}
      {row(
        <Swatch>
          <rect width="16" height="16" fill="url(#rubble)" />
          <rect width="16" height="2" fill="var(--map-barrier-hi)" />
          <rect width="2" height="16" fill="var(--map-barrier-hi)" />
          <rect y="13" width="16" height="3" fill="var(--map-barrier-lo)" />
        </Swatch>,
        t('terrain.barrier'),
      )}
      {rifts && row(
        <Swatch>
          <rect width="16" height="16" fill="var(--map-rift)" />
          <rect width="16" height="16" fill="url(#crack)" />
          <rect x="0.5" y="0.5" width="15" height="15" fill="none" stroke="var(--map-crack)" strokeOpacity={0.5} />
        </Swatch>,
        t('terrain.rift'),
      )}
      {row(
        <Swatch>
          <rect x="0.5" y="0.5" width="15" height="15" fill={COL.token} stroke={COL.riftDk} />
          <rect x="5" y="4" width="6" height="8" fill={COL.rift} />
          <rect x="6" y="6" width="1" height="2" fill={COL.token} />
          <rect x="9" y="6" width="1" height="2" fill={COL.token} />
        </Swatch>,
        t('board.legend.enemy'),
      )}
      <i className="sep" />
      {row(
        <Swatch>
          <rect x="2" y="2" width="12" height="12" fill="none" stroke={COL.good} strokeWidth="2" strokeDasharray="3 2" />
        </Swatch>,
        t('board.legend.claimable'),
      )}
      {threat && row(
        <Swatch>
          <rect x="3" y="2" width="9" height="12" fill={COL.bad} />
          <rect x="7" y="4" width="2" height="5" fill={COL.ink} />
          <rect x="7" y="10" width="2" height="2" fill={COL.ink} />
        </Swatch>,
        <Term id="word.alert">{t('board.legend.alert')}</Term>,
      )}
      {threat && row(
        <Swatch>
          <rect width="16" height="16" fill={COL.ground} />
          <path d="M0 0h9l-9 9z" fill={COL.bad} />
        </Swatch>,
        t('board.legend.lost'),
      )}
      {shows(view, 'garrison') && row(
        <Swatch>
          <rect x="4" y="2" width="1" height="12" fill={COL.ink} />
          <rect x="5" y="2" width="7" height="5" fill={COL.hazard} />
        </Swatch>,
        t('board.legend.garrison'),
      )}
      {row(
        <Swatch>
          <rect x="0" y="6" width="16" height="4" fill={COL.sunk} />
          <rect x="1" y="7" width="9" height="2" fill={COL.good} />
        </Swatch>,
        <Term id="word.warden">{t('board.legend.warden')}</Term>,
      )}
      {(view.squads.length > 1 || shows(view, 'routes')) && row(
        <Swatch>
          <rect x="0" y="6" width="16" height="4" fill={SQUAD_HEX[0]} />
        </Swatch>,
        t('board.legend.squad_a'),
      )}
      {view.squads.length > 1 && row(
        <Swatch>
          <rect x="0" y="6" width="16" height="4" fill={SQUAD_HEX[1]} />
        </Swatch>,
        t('board.legend.squad_b'),
      )}
      </div>
    </details>
  );
}

/** Tiles that just changed for the better: claimed, or their wardenship went up. Each mark lasts
 *  long enough for its animation (style.css) and is then dropped. */
function useTileFlashes(tiles: TileView[]): Map<number, 'claim' | 'warden'> {
  const prev = useRef<Map<number, { owned: boolean; warden: number }> | null>(null);
  const [marks, setMarks] = useState<Map<number, 'claim' | 'warden'>>(new Map());
  useEffect(() => {
    const before = prev.current;
    prev.current = new Map(tiles.map((t) => [t.i, { owned: t.owned, warden: t.warden }]));
    if (!before) return;
    const fresh = new Map<number, 'claim' | 'warden'>();
    for (const t of tiles) {
      const b = before.get(t.i);
      if (!b) continue;
      if (t.owned && !b.owned) fresh.set(t.i, 'claim');
      else if (!t.owned && t.warden > b.warden) fresh.set(t.i, 'warden');
    }
    if (!fresh.size) return;
    setMarks((m) => new Map([...m, ...fresh]));
    // Not cleared on the next change: the view is rebuilt every tick and the mark must still go.
    window.setTimeout(
      () =>
        setMarks((m) => {
          const n = new Map(m);
          for (const k of fresh.keys()) n.delete(k);
          return n;
        }),
      1400,
    );
  }, [tiles]);
  return marks;
}
