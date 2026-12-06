import { createPortal } from 'react-dom';
import { memo, useEffect, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { useLayer } from './layers';
import { useToolsSlot } from './slot';
import { t } from '../i18n';
import { Icon } from '../icons';
import type { SurgeDirection, Tag, TileView, View } from '../types';
import { adjacent, board, xy } from '../board';
import { shows, SQUAD_HEX, useCtx } from './common';
import { loopRoute, planFocus, planLocks } from './Plan';
import type { Game } from '../engine/client';
import { FightLayer, fightTiles } from './Fight';
import { fx, reducedMotion } from './Fx';
import { BoardFloats } from './Floats';
import { RefChip, squadRef, TagChip, Term, useGlossary } from './Term';
import { artFor, FOG_SINK, iso, mixHex, onDiamond, shadeHex, slab, slabHit, SX, SY, useArt, type SlabLook } from './iso';
import { BuildingPiece, Diamond, EnemyPiece, MarkPiece, pieceHit, pieceSprites, Px } from './IsoPieces';
import { enemyBust } from './Portrait';
import { heldTiles, lensAvailable, setDistrictLens, useDistrictLens, useDistrictLensOn } from './Lens';

// The board is an isometric pixel island (docs/design-v2-ui.md §七): every tile a 2:1 stone slab,
// buildings and enemies standing on it. One map pixel is a whole number of device pixels: the
// zoom steps through those multiples, a pinch or a trackpad pinch settles on the nearest when it
// ends, and the chosen zoom is remembered on this device.
const ZOOM_KEY = 'idle-proto/v2/iso-zoom';
const DRAG_SLOP = 5; // a mouse press that moves further than this pans instead of clicking
/** Room above the back row for what stands on it, and under the front row for the slabs' sides. */
const HEAD = 52;
const FOOT = 36;
/** Enemy tag plates show their names from this many screen pixels per map pixel (a tile is then
 *  96 screen pixels wide: two plates with short names fit under one enemy without running into
 *  the next one's). */
const NAMES_FROM = 1.5;
/** From here up to the names, the plates keep their icon and colour (a tile is 64 screen pixels:
 *  two icon plates fit); below it, only the coloured squares. */
const ICONS_FROM = 1;

const dpr = () => (typeof window !== 'undefined' && window.devicePixelRatio) || 1;
/** Zoom levels: whole device pixels per map pixel, from about half a screen pixel to four. */
function zoomLevels(): number[] {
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
function stepZoom(z: number, dir: 1 | -1): number {
  const lv = zoomLevels();
  const far = dir > 0 ? lv.find((x) => x >= z * 1.2 - 1e-6) : [...lv].reverse().find((x) => x <= z / 1.2 + 1e-6);
  return far ?? (dir > 0 ? lv[lv.length - 1]! : lv[0]!);
}
function savedZoom(): number | null {
  try {
    const z = Number(localStorage.getItem(ZOOM_KEY));
    return z > 0 ? snapZoom(z) : null;
  } catch {
    return null;
  }
}
/** A length in screen pixels on the device grid. */
const dev = (v: number) => Math.round(v * dpr()) / dpr();
const instantScroll = () => reducedMotion() || Boolean(typeof window !== 'undefined' && (window as { __audit?: unknown }).__audit);

/** Where, on screen, what covers the bottom of the map starts: the bar, the plan or a sheet over
 *  the map, else the nav keys. */
function coverTop(el: HTMLElement): number {
  const dock = el.closest('.stage')?.querySelector('.dock');
  const play = dock?.querySelector('.dock-play')?.getBoundingClientRect();
  if (play && play.height > 0) return play.top;
  return dock?.getBoundingClientRect().top ?? el.getBoundingClientRect().bottom;
}

/** The part of the map left in sight between the pills at the top, any open workspace sheet, and what covers the bottom. */
function clearRect(el: HTMLElement): { left: number; right: number; top: number; bottom: number } {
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

/** Rough extent of what stands on a tile (a bust, a building), around its centre, in map pixels. */
const BODY = { half: 15, up: 24, down: 6 };
/** How far round a tile's ground centre (in map pixels, the diamond's own measure) a tap always
 *  picks that tile, even under the piece in front of it. */
const GROUND_CORE = 8;

/** Colour `k` (`#rrggbb`) of the district palette `content.district_colors`, which is never empty
 *  (the engine refuses content without one: `data::district_colors_check`). */
function paletteHex(game: Game, k: number): string {
  const colors = game.content.district_colors;
  return colors[k % colors.length]!.rgb;
}

/** A district's main colour (`#rrggbb`) from `content.district_colors` (docs/design-v2-ui.md §十二.4). */
export function districtHex(game: Game, view: View, id: number | undefined): string | undefined {
  if (id === undefined) return undefined;
  const d = view.districts.find((x) => x.id === id);
  return paletteHex(game, d?.color ?? id);
}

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

/** Hover text of a tile: its label, then whether it is ours and whether it is on alert. */
function tileTitle(tile: TileView): string {
  const former = tile.former_housing ? t('tile.former.housing') : tile.former_ref ? t('tile.former.facility', { name: tile.former_ref.name }) : '';
  return `${tile.ref.name}${former ? t('board.tile.former', { former }) : ''}${tile.owned ? t('board.tile.owned') : ''}${tile.alert ? t('board.tile.alert') : ''}`;
}

const hiddenTile = (x: TileView) => !x.revealed && x.terrain !== 'barrier';

/** The slab a tile stands on (docs/design-v2-ui.md §十二.3–4): the unknown sunk and dark, rubble,
 *  our districts lightly tinted in their main colour (deepened in the district lens), enemy ground
 *  in dusk violet, neutral ground in olive stone, and old footprints traced on the ground. */
function slabLook(x: TileView, distHex: string | undefined, dlens: boolean): SlabLook {
  if (hiddenTile(x)) return { base: 'slab-wild', paint: '--map-fog-2', strength: 0.8, dim: 0.5 };
  if (x.terrain === 'barrier') return { base: 'slab-fog', dim: 0.62 };
  const former = !!(x.former_housing || x.former_ref);
  const lit = x.former_housing ? x.usage_state === 'housing' : !!x.former_ref && x.usage_ref?.id === x.former_ref.id;
  if (x.owned) {
    if (x.terrain === 'rift') return { base: 'slab-rift', paint: distHex, strength: distHex ? (dlens ? 0.45 : 0.22) : 0, rim: !distHex };
    if (distHex) return { base: 'slab-wild', paint: distHex, strength: dlens ? 0.62 : 0.28, former, lit };
    if (x.terrain === 'hq') return { base: 'slab-wild', paint: '--map-hq', strength: 0.85, rim: true };
    return { base: 'slab-wild', paint: '--map-hq', strength: 0.65, rim: true, former, lit };
  }
  if (x.terrain === 'rift') return { base: 'slab-rift', dim: 0.84 };
  if (x.enemies.length > 0 && !x.claimable) return { base: 'slab-wild', paint: '--rift-dk', strength: 0.68, dim: 0.92, former };
  return { base: 'slab-wild', paint: '--map-ground', strength: 0.55, dim: 0.9, former };
}

type Piece = { kind: 'building' | 'enemy' | 'mark'; icon: string; bust?: string } | null;
function tilePiece(x: TileView): Piece {
  if (hiddenTile(x)) return null;
  switch (x.terrain) {
    case 'hq':
      return { kind: 'building', icon: 'tile-hq' };
    case 'rift':
      return { kind: 'mark', icon: x.rift ? `rift-${x.rift.kind}` : 'tile-rift' };
    case 'special':
      return { kind: 'mark', icon: x.special ? `sp-${x.special}` : 'unknown' };
    case 'city':
      if (x.owned) {
        if (x.usage_state === 'housing') return { kind: 'building', icon: 'housing' };
        return x.usage_ref ? { kind: 'building', icon: x.usage_ref.icon ?? 'unknown' } : null;
      }
      const enemy = x.enemies[0]?.[0];
      return enemy?.ref.icon ? { kind: 'enemy', icon: enemy.ref.icon, bust: enemyBust(enemy.ref.id) } : null;
    default:
      return null;
  }
}

const FACILITY_SEALS: Record<string, string> = {
  archive: 'tok-archive',
  clinic: 'tok-clinic',
  generator: 'tok-power',
  market: 'tok-market',
  streetlamp: 'tok-civic',
  scrapyard: 'tok-work',
  workshop: 'tok-work',
  barricade: 'tok-guard',
  grounding_grid: 'tok-guard',
  outpost: 'tok-guard',
  training_ground: 'tok-guard',
  watchtower: 'tok-guard',
};

function districtSeal(x: TileView): string {
  if (x.terrain === 'hq') return 'tok-hq';
  if (x.usage_state === 'housing') return 'tok-house';
  return (x.usage_ref && FACILITY_SEALS[x.usage_ref.id]) ?? 'tok-civic';
}

/** Smallest square frame around the known tiles (plus any focused/selected tile), a margin of fog around them, inside the board. */
const FRAME_MARGIN = 2;
const FRAME_MIN = 7;
function knownBounds(tiles: TileView[], extra?: number | null): { x: number; y: number; w: number; h: number } {
  const { w, h } = board();
  let [x0, y0, x1, y1] = [w, h, -1, -1];
  for (const t of tiles) {
    if (!t.revealed && !t.owned && t.i !== extra) continue;
    const [x, y] = xy(t.i);
    [x0, y0, x1, y1] = [Math.min(x0, x), Math.min(y0, y), Math.max(x1, x), Math.max(y1, y)];
  }
  if (x1 < 0) return { x: 0, y: 0, w, h };
  const side = Math.min(w, h, Math.max(FRAME_MIN, x1 - x0 + 1 + FRAME_MARGIN * 2, y1 - y0 + 1 + FRAME_MARGIN * 2));
  const fit = (lo: number, hi: number, n: number) => Math.max(0, Math.min(n - side, Math.round((lo + hi) / 2 - (side - 1) / 2)));
  return { x: fit(x0, x1, w), y: fit(y0, y1, h), w: side, h: side };
}

/** Our ground and one ring of tiles around it (inside the drawn rectangle `b`), as a map-pixel box
 *  with room for what stands on it: what the map opens on. Null before anything is ours. */
function homeBox(tiles: TileView[], b: { x: number; y: number; w: number; h: number }) {
  let [x0, y0, x1, y1] = [Infinity, Infinity, -Infinity, -Infinity];
  for (const t of tiles) {
    if (!t.owned) continue;
    const [x, y] = xy(t.i);
    for (const [dx, dy] of [
      [-1, -1],
      [1, 1],
    ] as const) {
      const [gx, gy] = [Math.max(b.x, Math.min(b.x + b.w - 1, x + dx)), Math.max(b.y, Math.min(b.y + b.h - 1, y + dy))];
      const [cx, cy] = gridPt(gx, gy);
      [x0, y0, x1, y1] = [Math.min(x0, cx), Math.min(y0, cy), Math.max(x1, cx), Math.max(y1, cy)];
    }
    // the other two corners of the ring (the diamond's left and right)
    for (const [gx, gy] of [
      [Math.max(b.x, x - 1), Math.min(b.y + b.h - 1, y + 1)],
      [Math.min(b.x + b.w - 1, x + 1), Math.max(b.y, y - 1)],
    ]) {
      const [cx, cy] = gridPt(gx!, gy!);
      [x0, y0, x1, y1] = [Math.min(x0, cx), Math.min(y0, cy), Math.max(x1, cx), Math.max(y1, cy)];
    }
  }
  if (!Number.isFinite(x0)) return null;
  return { x: x0 - SX, y: y0 - SY - 42, w: x1 - x0 + 2 * SX, h: y1 - y0 + 2 * SY + 50 };
}

/** The map-pixel rectangle the drawn tiles take, with room for what stands on them. */
function viewBoxOf(b: { x: number; y: number; w: number; h: number }) {
  const left = (b.x - (b.y + b.h - 1)) * SX - SX - 8;
  const right = (b.x + b.w - 1 - b.y) * SX + SX + 8;
  const top = (b.x + b.y) * SY - SY - HEAD;
  const bottom = (b.x + b.w - 1 + b.y + b.h - 1) * SY + SY + FOOT;
  return { x: left, y: top, w: right - left, h: bottom - top };
}

/** A tile's centre, the unknown a little lower. */
function seat(x: TileView): [number, number] {
  const [cx, cy] = iso(x.i);
  return [cx, cy + (hiddenTile(x) ? FOG_SINK : 0)];
}

/** `var(--x)` → `--x`, for the pixel overlays that read colours from style.css. */
const cssVarName = (c: string) => c.replace(/^var\((--[\w-]+)\)$/, '$1');

/** Grid point (fractional column and row) on the map. */
const gridPt = (gx: number, gy: number): [number, number] => [(gx - gy) * SX, (gx + gy) * SY];

/** A dotted line on the ground through map points: a dark square with a coloured core every
 *  `gap` map pixels, all on whole pixels. */
function Dots({ pts, color, gap = 5, size = 2, dy = 0 }: { pts: [number, number][]; color: string; gap?: number; size?: number; dy?: number }) {
  const out: React.ReactNode[] = [];
  for (let k = 1; k < pts.length; k++) {
    const [[ax, ay], [bx, by]] = [pts[k - 1]!, pts[k]!];
    const n = Math.max(1, Math.round(Math.hypot(bx - ax, by - ay) / gap));
    for (let j = k === 1 ? 0 : 1; j <= n; j++) {
      const [x, y] = [Math.round(ax + ((bx - ax) * j) / n), Math.round(ay + ((by - ay) * j) / n) + dy];
      out.push(
        <g key={`${k}:${j}`}>
          <rect x={x - size / 2 - 1} y={y - size / 2 - 1} width={size + 2} height={size + 2} fill={COL.sunk} />
          <rect x={x - size / 2} y={y - size / 2} width={size} height={size} fill={color} />
        </g>,
      );
    }
  }
  return <g pointerEvents="none">{out}</g>;
}

/** Grid corners of a walk from tile a to tile b along the grid: down the rows, then across. */
function gridWalk(a: number, b: number): [number, number][] {
  const [[ax, ay], [bx, by]] = [xy(a), xy(b)];
  return [gridPt(ax, ay), gridPt(ax, by), gridPt(bx, by)];
}

export function Board() {
  const { view, now, pages, plan, setPlan, planPreview, placing, setPlacing, run, focusTile, flySeq, flyToTile, matterTile, setMatterTile, selectedTile, selectTile, game, toast } = useCtx();
  // 棋子图有的是现算的，晚一点才到：图齐了要让记住的格子重画一遍
  const artReady = useArt();
  const glossary = useGlossary();
  const frameRef = useRef<HTMLDivElement>(null);
  // A fixed map uses only part of the board: draw that rectangle (coordinates stay the board's).
  // A random map frames what is known so far (plus a margin), so the early game is not a speck
  // in a whole board of fog; the frame widens as the squads uncover more.
  const b = useMemo(() => view.bounds ?? knownBounds(view.tiles, focusTile ?? selectedTile), [view.bounds, view.tiles, focusTile, selectedTile]);
  const vb = useMemo(() => viewBoxOf(b), [b]);
  const tiles = view.tiles;
  // Back to front: what stands nearer covers what stands behind it.
  const shown = useMemo(() => {
    const inside = (i: number) => {
      const [x, y] = xy(i);
      return x >= b.x && x < b.x + b.w && y >= b.y && y < b.y + b.h;
    };
    return tiles
      .filter((x) => inside(x.i))
      .sort((p, q) => {
        const [[px, py], [qx, qy]] = [xy(p.i), xy(q.i)];
        return px + py - (qx + qy) || px - qx;
      });
  }, [tiles, b.x, b.y, b.w, b.h]);
  const top = pages[pages.length - 1];
  // 街区镜头: buildings sink into seals, districts show their seams and the studs between neighbours.
  const dlens = useDistrictLens();
  // The district looked at: its page open, or (in the district lens) the selected tile's.
  const district = top?.kind === 'district' ? top.district : dlens && selectedTile !== null ? (tiles[selectedTile]?.district ?? null) : null;
  // 街区镜头: the border tiles the picked building holds when a surge hits them (守城时撑).
  const held = useMemo(() => new Set(dlens && selectedTile !== null && tiles[selectedTile]?.owned ? heldTiles(tiles[selectedTile]) : []), [dlens, selectedTile, tiles]);
  const defending = !plan && !placing && selectedTile !== null ? tiles[selectedTile] : undefined;
  const fighting = useMemo(() => fightTiles(view), [view]);
  // What stands on a tile as drawn (an enemy in a fight is drawn by the fight instead): the board draws
  // this and takes taps on this, so a tap never lands on something that is not there.
  const drawnPiece = (x: TileView): Piece => (fighting.has(x.i) && !x.owned && x.terrain === 'city' ? null : tilePiece(x));
  const drawnSeal = (x: TileView, piece: Piece) => dlens && piece?.kind === 'building' ? districtSeal(x) : undefined;
  const flashes = useTileFlashes(tiles);

  // Loot flies from a tile's centre on screen.
  const svgRef = useRef<SVGSVGElement>(null);
  const tilePoint = (i: number) => {
    const svg = svgRef.current;
    const m = svg?.getScreenCTM();
    if (!svg || !m || !svg.getClientRects().length) return null;
    const [x, y] = iso(i);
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
        if (!anchors.length) return { ok: true, locks: [], error: undefined };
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
        toast(lock ? t('plan.locked', { tile: tile.ref.name, name: lock.squad_ref.name }) : (after.error ?? t('app.cannot')));
        return;
      }
      setPlan({ ...plan, anchors: next });
      fx.emit({ kind: 'press', tile: tile.i });
      return;
    }
    // A second click on the selected tile puts its actions away; a new one goes down under the finger.
    if (selectedTile !== tile.i) fx.emit({ kind: 'press', tile: tile.i });
    selectTile(selectedTile === tile.i ? null : tile.i);
  };

  const districtGround: { tile: TileView; base: string; cx: number; cy: number }[] = [];
  const bodyAt = (x: TileView, cx: number, cy: number, mx: number, my: number) => {
    const piece = drawnPiece(x);
    return piece && !veiled.has(x.i) && !((lens || dlens) && piece.kind === 'building')
      && pieceHit(pieceSprites(piece.kind, piece.icon, piece.bust), cx, cy, mx, my);
  };

  /** The tile under a screen point: front to back, a tile's ground or the upper body of what
   *  stands on it (a tap on a building's roof is a tap on its tile). */
  const pick = (clientX: number, clientY: number): TileView | null => {
    const svg = svgRef.current;
    const m = svg?.getScreenCTM();
    if (!svg || !m) return null;
    const p = new DOMPoint(clientX, clientY).matrixTransform(m.inverse());
    if (dlens) {
      let body: TileView | undefined;
      for (let k = shown.length - 1; k >= 0; k--) {
        const x = shown[k]!;
        if (bodyAt(x, ...seat(x), p.x, p.y)) {
          body = x;
          break;
        }
      }
      if (body && (plan || body.i !== selectedTile)) return body;
      for (let k = districtGround.length - 1; k >= 0; k--) {
        const { tile, base, cx, cy } = districtGround[k]!;
        if (slabHit(base, cx, cy, p.x, p.y)) return tile;
      }
      for (let k = shown.length - 1; k >= 0; k--) {
        const x = shown[k]!;
        if (onDiamond(p.x, p.y, ...seat(x))) return x;
      }
      return body ?? null;
    }
    // Everything under the point, front to back. What has thinned out to show the ground behind
    // it (`veiled`, our buildings under the 行军镜头) does not take a tap on its upper body.
    // The middle of a tile's ground always belongs to that tile, whatever stands in front of it.
    for (const x of shown) {
      const [cx, cy] = seat(x);
      if (Math.abs(p.x - cx) + 2 * Math.abs(p.y - cy) <= GROUND_CORE) return x;
    }
    const hits: { x: TileView; body: boolean }[] = [];
    for (let k = shown.length - 1; k >= 0; k--) {
      const x = shown[k]!;
      const [cx, cy] = seat(x);
      if (onDiamond(p.x, p.y, cx, cy)) hits.push({ x, body: false });
      // what stands on it takes the tap only where it really paints (IsoPieces `pieceHit`)
      else if (bodyAt(x, cx, cy, p.x, p.y)) hits.push({ x, body: true });
    }
    const first = hits[0];
    // 点穿: a tap on the upper body of the tile already selected goes through to the ground behind.
    if (first?.body && !plan && first.x.i === selectedTile) return hits.find((h) => !h.body && h.x.i !== first.x.i)?.x ?? first.x;
    return first?.x ?? null;
  };
  const [hover, setHover] = useState<number | null>(null);

  const routes = view.squads
    // A one-off (出击一趟) is not drawn as a route: the squad marker shows where it goes; its
    // standing route, if any, still is. The squad being planned for shows the plan instead.
    .map((s, si) => ({ s, si, route: plan?.squad === s.id ? [] : loopRoute(s) }))
    .filter((r) => r.route.length > 0);
  const planSi = plan ? view.squads.findIndex((s) => s.id === plan.squad) : -1;
  const planRoute = planFocus(planPreview)?.route ?? [];
  // 规划加一站：从上一站到新的这一站，路线按拍亮过去（出击节奏）。
  const planSeen = useRef<{ anchors: number[]; key: string } | null>(null);
  const planKey = plan ? `${plan.squad}:${plan.anchors.join(',')}:${planRoute.join(',')}` : '';
  useEffect(() => {
    const was = planSeen.current;
    planSeen.current = plan ? { anchors: plan.anchors, key: planKey } : null;
    if (!plan || !was || was.key === planKey || plan.anchors.length <= was.anchors.length) return;
    const added = plan.anchors[plan.anchors.length - 1]!;
    const end = planRoute.indexOf(added);
    if (end < 0) return;
    const prev = plan.anchors.length > 1 ? planRoute.lastIndexOf(plan.anchors[plan.anchors.length - 2]!, end) : -1;
    const home = prev < 0 ? planHome(view, planRoute) : undefined;
    const tiles = [...(home !== undefined ? [home] : []), ...planRoute.slice(Math.max(0, prev), end + 1)];
    const si = view.squads.findIndex((q) => q.id === plan.squad);
    fx.emit({ kind: 'trail', tiles, color: SQUAD_HEX[Math.max(0, si) % SQUAD_HEX.length] });
  }, [planKey]); // eslint-disable-line react-hooks/exhaustive-deps
  const onRoute = new Set([...(plan?.anchors ?? []), ...planRoute]);

  // The map is the bottom layer: it keeps its scale and pans under the floating controls.
  // It opens centred on the headquarters; when the drawn rectangle grows, what was on screen stays put.
  const scrollRef = useRef<HTMLDivElement>(null);
  const drawn = useRef<{ x: number; y: number } | null>(null);
  const [zoom, setZoom] = useState(() => savedZoom() ?? 0);
  const zoomRef = useRef(zoom);
  // What the map opens on: our ground and one ring around it (the whole drawn board before
  // anything is ours).
  const home = useMemo(() => homeBox(tiles, b), [tiles, b]);
  const homeRef = useRef(home);
  homeRef.current = home;
  /** The largest whole zoom that fits a map-pixel box in sight (between the pills and the bar). */
  const fitZoom = (box: { w: number; h: number }, el: HTMLElement | null, widthOnly = false): number => {
    const lv = zoomLevels();
    const c = el ? clearRect(el) : { left: 0, right: 390, top: 0, bottom: 600 };
    const [w, h] = [c.right - c.left - 16, c.bottom - c.top - 16];
    return [...lv].reverse().find((x) => box.w * x <= w && (widthOnly || box.h * x <= h)) ?? lv[0]!;
  };
  // The first zoom: the one remembered, else the largest that shows our ground and a ring around
  // it in sight; the minus key (and 全图) still go out to the whole board.
  useLayoutEffect(() => {
    if (zoomRef.current) return;
    const el = scrollRef.current;
    const z = home ? fitZoom(home, el) : fitZoom(vb, el, true);
    zoomRef.current = z;
    setZoom(z);
  }, []); // eslint-disable-line react-hooks/exhaustive-deps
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
    setWhole(false);
    if (!keep) return;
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

  /** Bring map point (mx, my) to the middle of what is in sight, at zoom `z`. */
  const look = (mx: number, my: number, z: number) => {
    const [el, svg] = [scrollRef.current, svgRef.current];
    if (!el || !svg) return;
    const c = clearRect(el);
    const [px, py] = [(c.left + c.right) / 2, (c.top + c.bottom) / 2];
    if (z !== zoomRef.current) {
      anchor.current = { u: mx - vb.x, v: my - vb.y, cx: px, cy: py };
      zoomRef.current = z;
      setZoom(z);
      try {
        localStorage.setItem(ZOOM_KEY, String(z));
      } catch {
        // not remembered
      }
      return;
    }
    const sr = svg.getBoundingClientRect();
    el.scrollBy({ left: Math.round(sr.left + (mx - vb.x) * z - px), top: Math.round(sr.top + (my - vb.y) * z - py), behavior: 'smooth' });
  };
  /** 全图: the whole drawn board in sight (as far as the zoom goes), then back to our ground. */
  const [whole, setWhole] = useState(false);
  const toggleWhole = () => {
    const el = scrollRef.current;
    const box = !whole || !home ? vb : home;
    const z = !whole || !home ? fitZoom(vb, el) : fitZoom(home, el);
    look(box.x + box.w / 2, box.y + box.h / 2, z);
    setWhole(!whole && !!home);
  };

  // Room on every side, in whole screen pixels, so any tile can be pulled clear of the pills, the
  // bar and an open sheet (style.css has the same in viewport units as a first guess). Below, the
  // room grows by what covers the map's bottom (the bar, the plan): the last row can still be
  // pulled up into the part left in sight above it.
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
  }, []);

  // Pinch with two fingers, ctrl+wheel (a trackpad pinch), and dragging with the mouse. A pinch
  // or a wheel goes through any zoom and settles on the nearest whole one when it stops.
  const dragged = useRef(false);
  useEffect(() => {
    const el = scrollRef.current;
    if (!el) return;
    let pinch: { d: number; z: number; x: number; y: number } | null = null;
    let settle = 0;
    let wheelFrom: number | null = null;
    const settleAt = (x?: number, y?: number) => {
      window.clearTimeout(settle);
      settle = window.setTimeout(() => {
        const from = wheelFrom ?? zoomRef.current;
        wheelFrom = null;
        zoomTo(settleZoom(zoomRef.current, from), x, y);
      }, 160);
    };
    const span = (e: TouchEvent) => Math.hypot(e.touches[0]!.clientX - e.touches[1]!.clientX, e.touches[0]!.clientY - e.touches[1]!.clientY);
    const onStart = (e: TouchEvent) => {
      if (e.touches.length === 2) pinch = { d: span(e), z: zoomRef.current, x: 0, y: 0 };
    };
    const onMove = (e: TouchEvent) => {
      if (!pinch || e.touches.length !== 2) return;
      e.preventDefault();
      const [x, y] = [(e.touches[0]!.clientX + e.touches[1]!.clientX) / 2, (e.touches[0]!.clientY + e.touches[1]!.clientY) / 2];
      pinch.x = x;
      pinch.y = y;
      zoomTo((pinch.z * span(e)) / Math.max(1, pinch.d), x, y, false);
    };
    const onEnd = (e: TouchEvent) => {
      if (e.touches.length < 2 && pinch) {
        const p = pinch;
        pinch = null;
        zoomTo(settleZoom(zoomRef.current, p.z), p.x, p.y);
      }
    };
    const onWheel = (e: WheelEvent) => {
      if (!e.ctrlKey && !e.metaKey) return;
      e.preventDefault();
      wheelFrom ??= zoomRef.current;
      zoomTo(zoomRef.current * Math.exp(-e.deltaY / 300), e.clientX, e.clientY, false);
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

  // The chosen tile stays in sight: when the bar or the sheet over the bottom of the map (or the
  // pills at the top) would cover it, the map slides just far enough to clear it.
  // While planning, what is kept in sight is the whole plan: its anchors and the way between them.
  // A station picked on the route strip is what has to be in sight then.
  const planStart = plan ? planHome(view, planRoute) : undefined;
  const keptTiles = plan
    ? plan.sel !== undefined && onRoute.has(plan.sel)
      ? [plan.sel]
      : [...plan.anchors, ...planRoute, ...(planStart !== undefined ? [planStart] : [])]
    : selectedTile !== null
      ? [selectedTile]
      : [];
  const kept = keptTiles.length
    ? keptTiles.map(iso).reduce(([x0, y0, x1, y1], [x, y]) => [Math.min(x0, x - SX), Math.min(y0, y - SY - 28), Math.max(x1, x + SX), Math.max(y1, y + SY + 24)], [Infinity, Infinity, -Infinity, -Infinity])
    : null;
  const keptKey = kept?.join(',') ?? '';
  useEffect(() => {
    const el = scrollRef.current;
    if (!el || kept === null) return;
    const [x0, y0, x1, y1] = kept;
    const dock = el.closest('.stage')?.querySelector('.dock');
    const reveal = () => {
      const svg = svgRef.current;
      const m = svg?.getScreenCTM();
      if (!svg || !m) return;
      const a = new DOMPoint(x0, y0).matrixTransform(m);
      const z = new DOMPoint(x1, y1).matrixTransform(m);
      const pad = 12;
      const c = clearRect(el);
      const top = c.top + pad;
      // A sheet taller than the room left for the map: the tile goes right under the pills.
      const bottom = Math.max(top + (z.y - a.y), c.bottom - pad);
      // Taller or wider than the room: its top (left) edge wins.
      const dy = z.y > bottom ? Math.min(z.y - bottom, a.y - top) : a.y < top ? a.y - top : 0;
      const dx = z.x > c.right - pad ? Math.min(z.x - (c.right - pad), a.x - (c.left + pad)) : a.x < c.left + pad ? a.x - (c.left + pad) : 0;
      if (dx || dy) el.scrollBy({ left: Math.round(dx), top: Math.round(dy), behavior: instantScroll() ? 'instant' : 'smooth' });
    };
    const raf = requestAnimationFrame(reveal);
    const ro = dock && typeof ResizeObserver !== 'undefined' ? new ResizeObserver(reveal) : null;
    if (ro && dock) ro.observe(dock);
    return () => {
      cancelAnimationFrame(raf);
      ro?.disconnect();
    };
    // Again once the room below has grown with the bar (the last rows can then come up).
  }, [keptKey, pad?.bottom]); // eslint-disable-line react-hooks/exhaustive-deps
  // Explicit coordinate jump (open === 'fly'): centre the target tile inside the clear map viewport,
  // even when it was already selected or while a route plan is open.
  // `flight` is the tile of the jump under way. A jump starts when `flySeq` moves on; while it lasts,
  // what the jump itself moves (the page over the map closing, the bar under it growing, the frame
  // widening to the tile) centres the tile again once it has happened. The jump is over, and later
  // changes of the room round the map or of the frame leave the map where it is, as soon as the
  // player takes hold of the map (a press, a touch, the wheel or a key on it), or when the tile's
  // highlight ends (App clears `focusTile` a few seconds after the jump; another tile focused
  // without a jump ends it too).
  const flight = useRef<number | null>(null);
  const flownSeq = useRef(flySeq);
  useEffect(() => {
    const el = scrollRef.current;
    if (!el) return;
    const hold = () => {
      flight.current = null;
    };
    const kinds = ['pointerdown', 'touchstart', 'wheel', 'keydown'] as const;
    for (const k of kinds) el.addEventListener(k, hold, { passive: true });
    return () => {
      for (const k of kinds) el.removeEventListener(k, hold);
    };
  }, []);
  useLayoutEffect(() => {
    if (flySeq !== flownSeq.current) {
      flownSeq.current = flySeq;
      flight.current = focusTile;
    } else if (flight.current !== focusTile) flight.current = null;
    const el = scrollRef.current;
    const t = flight.current !== null ? tiles[flight.current] : undefined;
    if (!el || !t) return;
    const centerOn = () => {
      const svg = svgRef.current;
      const m = svg?.getScreenCTM();
      if (!svg || !m || flight.current === null) return;
      const [cx, cy] = seat(t);
      const p = new DOMPoint(cx, cy).matrixTransform(m);
      const c = clearRect(el);
      const dx = p.x - (c.left + c.right) / 2;
      const dy = p.y - (c.top + c.bottom) / 2;
      if (Math.abs(dx) > 1 || Math.abs(dy) > 1) {
        el.scrollBy({ left: Math.round(dx), top: Math.round(dy), behavior: instantScroll() ? 'instant' : 'smooth' });
      }
    };
    centerOn();
    const raf = requestAnimationFrame(centerOn);
    return () => cancelAnimationFrame(raf);
  }, [flySeq, focusTile, vb.x, vb.y, pad?.bottom]); // eslint-disable-line react-hooks/exhaustive-deps
  useLayoutEffect(() => {
    const el = scrollRef.current;
    if (!el || !zoom || !pad) return;
    const before = drawn.current;
    drawn.current = { x: vb.x, y: vb.y };
    if (before) {
      el.scrollLeft += (before.x - vb.x) * zoomRef.current;
      el.scrollTop += (before.y - vb.y) * zoomRef.current;
      return;
    }
    // Our ground (and a ring around it) in the middle of what is in sight; else the headquarters.
    const hq = tiles.find((x) => x.terrain === 'hq');
    const svg = svgRef.current;
    const h = homeRef.current;
    if ((!hq && !h) || !svg) return;
    const [cx, cy] = h ? [h.x + h.w / 2, h.y + h.h / 2] : iso(hq!.i);
    const sr = svg.getBoundingClientRect();
    const c = clearRect(el);
    el.scrollLeft += Math.round(sr.left + (cx - vb.x) * zoomRef.current - (c.left + c.right) / 2);
    el.scrollTop += Math.round(sr.top + (cy - vb.y) * zoomRef.current - (c.top + c.bottom) / 2);
  }, [vb.x, vb.y, zoom > 0, pad !== null]); // eslint-disable-line react-hooks/exhaustive-deps

  const z = zoom || 1;
  const [W, H] = [dev(vb.w * z), dev(vb.h * z)];
  const screen = (x: number, y: number) => ({ left: dev((x - vb.x) * z), top: dev((y - vb.y) * z) });

  // 行军镜头: while planning, our buildings thin out so the way on the ground shows, and only the
  // enemies on the way keep their plates; the rest fade.
  const lens = !!plan;
  const foeTags = (i: number): Tag[] => {
    const info = glossary.tiles.find((x) => x.tile === i);
    return [...new Set((info?.tags ?? []).filter((x) => x.from === 'foe' || x.from === 'weather').map((x) => x.tag))];
  };
  // What stands in front of the tiles being looked at (the selected one; the plan's) and hides
  // them thins out, and lets a tap through to the ground behind it.
  const veiled = useMemo(() => {
    const targets = new Set(plan ? [...plan.anchors, ...planRoute, ...(plan.sel !== undefined ? [plan.sel] : [])] : selectedTile !== null ? [selectedTile] : []);
    const out = new Set<number>();
    if (!targets.size) return out;
    const order = new Map(shown.map((x, k) => [x.i, k]));
    const tall = (x: TileView) => !!tilePiece(x);
    for (const ti of targets) {
      const t = tiles[ti];
      const k = order.get(ti);
      if (!t || k === undefined) continue;
      const [tx, ty] = seat(t);
      // the target's ground, and its own piece when it has one
      const top = ty - (tall(t) ? BODY.up : 12);
      for (const p of shown.slice(k + 1)) {
        if (targets.has(p.i) || !tall(p)) continue;
        const [px, py] = seat(p);
        if (Math.abs(px - tx) < BODY.half + SX - 8 && py - BODY.up < ty + 12 && py + BODY.down > top) out.add(p.i);
      }
    }
    return out;
  }, [plan, planRoute.join(','), selectedTile, shown, tiles]); // eslint-disable-line react-hooks/exhaustive-deps

  const plates = shown.filter((x) => {
    const p = tilePiece(x);
    if (p?.kind !== 'enemy' || fighting.has(x.i) || x.claimable) return false;
    return lens ? onRoute.has(x.i) : x.i === selectedTile;
  });

  const ground: React.ReactNode[] = [];
  const standing: React.ReactNode[] = [];
  for (const x of shown) {
    const [cx, cy] = seat(x);
    const dHex = x.owned ? districtHex(game, view, x.district) : undefined;
    const piece = drawnPiece(x);
    const seal = drawnSeal(x, piece);
    const look = slabLook(x, dHex, dlens);
    const token = seal ? slab({ base: seal, former: look.former, lit: look.lit }) : null;
    const s = token ?? slab(look);
    if (dlens && s) districtGround.push({ tile: x, base: token && seal ? seal : look.base, cx, cy });
    const hidden = hiddenTile(x);
    // 四条边上哪几条要描（街区外沿、己方边界、看着的街区），算好了交给格子；格子只在这些变了时重画。
    const sides = (keep: (n: TileView | undefined) => boolean) =>
      (['se', 'sw', 'nw', 'ne'] as const).filter((side) => !keep(neighbour(tiles, x.i, side))).join(',');
    ground.push(
      <GroundTile
        key={x.i}
        i={x.i}
        label={x.ref.name}
        cx={cx}
        cy={cy}
        seal={token ? seal : undefined}
        slabUrl={s?.url}
        slabX={s ? cx + s.dx : 0}
        slabY={s ? cy + s.dy : 0}
        slabW={s?.w ?? 0}
        slabH={s?.h ?? 0}
        stripe={!!view.threat && x.owned && !!x.border && !x.alert}
        alert={!!x.alert}
        dlens={dlens}
        edges={x.owned && dHex ? sides((n) => !!n?.owned && n.district === x.district) : x.owned ? sides((n) => !!n?.owned) : null}
        edgeHex={x.owned && dHex ? shadeHex(dHex, 0.92) : undefined}
        picked={district !== null && x.district === district ? sides((n) => n?.district === district) : null}
        held={held.has(x.i)}
        goal={!!view.goal?.stalled && view.goal.tile === x.i}
        claimable={!!x.claimable}
        hover={hover === x.i && !hidden}
        planLit={!!plan && plan.sel === x.i && onRoute.has(x.i)}
        ring={plan ? plan.sel === x.i && onRoute.has(x.i) : selectedTile === x.i}
        fly={focusTile === x.i ? flySeq : null}
        claimFlash={flashes.get(x.i) === 'claim'}
      />,
    );
    const tide = nextTide.get(x.i);
    const soon = x.next_surge !== undefined && x.next_surge - now < 1800;
    const ghost = piece?.kind === 'enemy' && x.claimable;
    const faded = lens && ((piece?.kind === 'building' && x.terrain !== 'hq') || (piece?.kind === 'enemy' && !onRoute.has(x.i)));
    const veil = veiled.has(x.i);
    standing.push(
      <StandingTile
        key={x.i}
        i={x.i}
        cx={cx}
        cy={cy}
        veil={veil}
        building={piece?.kind === 'building' && !token ? piece.icon : undefined}
        buildingOpacity={veil ? 0.28 : faded ? 0.4 : undefined}
        enemy={piece?.kind === 'enemy' ? piece.icon : undefined}
        bust={piece?.kind === 'enemy' ? piece.bust : undefined}
        artReady={artReady}
        enemyOpacity={veil ? 0.25 : ghost ? 0.3 : faded ? 0.35 : undefined}
        mark={piece?.kind === 'mark' ? piece.icon : undefined}
        markColor={x.terrain === 'special' ? COL.hazard : COL.rift}
        warden={x.revealed && x.terrain !== 'barrier' && x.terrain !== 'hq' && (x.owned || x.warden > 0) ? x.warden : null}
        owned={x.owned}
        wardenUp={flashes.get(x.i) === 'warden'}
        level={x.upgrade && x.upgrade.max > 1 && !x.alert ? x.upgrade.level : null}
        levels={x.upgrade?.max ?? 0}
        pennant={tide && !x.alert && (!tide.held || soon) ? (tide.held ? COL.ink3 : COL.bad) : null}
        kept={x.kept_for !== undefined}
        garrison={x.garrison !== undefined}
        alert={!!x.alert}
      />,
    );
  }

  const activeCoordTile = placing ? null : plan ? (plan.sel !== undefined && onRoute.has(plan.sel) ? plan.sel : null) : selectedTile;
  const hovered = hover !== null ? tiles[hover] : undefined;
  return (
    <div className="board-frame" ref={frameRef}>
      {/* The room goes round the board as its margin, not as the scroller's padding: the room below
          can be more than the screen is tall once a plan covers half of it. */}
      <div className="board-scroll" data-layer="board" ref={scrollRef} style={pad ? { padding: 0 } : undefined}>
        <div className="board-world" style={{ width: W, height: H, ...(pad ? { margin: `${pad.top}px ${pad.x}px ${pad.bottom}px` } : null) }}>
          <svg
            ref={svgRef}
            className="board"
            data-selected={selectedTile ?? ''}
            style={{ width: W, height: H }}
            viewBox={`${vb.x} ${vb.y} ${vb.w} ${vb.h}`}
            role="img"
            aria-label={t('board.map_label')}
            onClick={(e) => {
              const x = pick(e.clientX, e.clientY);
              if (x) onTile(x);
            }}
            onPointerMove={(e) => {
              if (e.pointerType !== 'mouse') return;
              const x = pick(e.clientX, e.clientY);
              setHover(x?.i ?? null);
            }}
            onPointerLeave={() => setHover(null)}
          >
            {hovered ? <title>{tileTitle(hovered)}</title> : null}
            {ground}

            {/* 邻格联动: a stud on the seam between two buildings that work on each other (the
                district lens and placing a building: the plain map stays clear) */}
            {(dlens || placing ? view.tiles : []).flatMap((x) =>
              (x.links ?? []).map((l) => {
                const [ax, ay] = iso(x.i);
                const [bx, by] = iso(l.near);
                const [mx, my] = [Math.round((ax + bx) / 2), Math.round((ay + by) / 2)];
                const url = artPin(l.pct >= 0);
                return url ? <Px key={`l${x.i}-${l.near}`} url={url.url} x={mx - 9} y={my - 8} w={url.w} h={url.h} /> : null;
              }),
            )}

            {/* standing routes, dotted on the ground in their squad's colour */}
            {routes.map(({ s, si, route }) => (
              <g key={'r' + s.id} opacity={plan ? 0.45 : undefined}>
                <Dots pts={route.map(iso).map(([x, y]) => [x, y + (si === 0 ? -2 : 2)] as [number, number])} color={SQUAD_HEX[si % SQUAD_HEX.length]!} />
              </g>
            ))}

            {/* 连续出击（#187）：小队在外时排上的下一趟，稀疏的点和虚线框出目标格，小队的颜色 */}
            {plan
              ? null
              : view.squads.map((s, si) => {
                  const q = s.running ? (s.queued ?? []) : [];
                  const home = view.tiles.find((x) => x.terrain === 'hq')?.i;
                  if (!q.length || home === undefined) return null;
                  const color = SQUAD_HEX[si % SQUAD_HEX.length]!;
                  const last = q[q.length - 1]!;
                  return (
                    <g key={'q' + s.id} pointerEvents="none" className="queued-trip">
                      <Dots pts={[home, ...q].map(iso)} color={color} gap={8} dy={si === 0 ? -2 : 2} />
                      <Diamond cx={iso(last)[0]} cy={iso(last)[1]} cut={{ kind: 'outline', width: 2, dash: 4 }} color={cssVarName(color)} />
                    </g>
                  );
                })}

            {/* 出击规划: the way the engine filled in, the tiles other squads hold */}
            {plan && planSi >= 0 ? <PlanLayer color={SQUAD_HEX[planSi % SQUAD_HEX.length]!} view={view} preview={planPreview} anchors={plan.anchors} /> : null}

            {standing}
            {defending?.surge_direction ? <SurgeMarks tile={defending} direction={defending.surge_direction} /> : null}

            {/* the tile looked at, over whatever stands on it: its ground ring again, and a
                seal-red marker over its head */}
            {(() => {
              const at = plan ? (plan.sel !== undefined && onRoute.has(plan.sel) ? plan.sel : null) : selectedTile;
              const x = at !== null ? tiles[at] : undefined;
              if (!x || placing) return null;
              const [cx, cy] = seat(x);
              const tall = !!tilePiece(x);
              return (
                <g key={at} pointerEvents="none" className="sel-mark">
                  {tall ? <Diamond cx={cx} cy={cy} cut={{ kind: 'outline', width: 1 }} color="--seal" opacity={0.9} /> : null}
                  <SelCaret cx={cx} cy={cy - (tall ? BODY.up + 6 : SY + 5)} />
                </g>
              );
            })()}

            {/* squads on the move, fights played back on their tiles (over the marker of the tile
                looked at: a fight's words must not hide under it) */}
            <FightLayer game={game} view={view} />
          </svg>
          {/* clear lettering over the pixels: the plan's numbered stops, the enemies' tag plates,
              and zoomed-out tiles' most urgent matter icon (docs/design-v2-ui.md §十二.6) */}
          <div className="board-marks">
            {z < NAMES_FROM && !plan && !placing && !dlens
              ? shown.map((x) => {
                  const matters = x.matters;
                  const first = !hiddenTile(x) && matters?.length ? matters[0] : undefined;
                  if (!first || !matters) return null;
                  const [cx, cy] = seat(x);
                  // Yield when the enemy tile right behind is selected and hanging its tag plate here.
                  if (plates.some((p) => foeTags(p.i).length > 0 && seat(p)[0] === cx && Math.abs(cy - seat(p)[1] - 32) < 6)) return null;
                  const dot = z < ICONS_FROM;
                  const label = matters.length > 1 ? t('board.matter.aria_more', { tile: x.ref.name, name: first.name, n: matters.length }) : t('board.matter.aria', { tile: x.ref.name, name: first.name });
                  return (
                    <button
                      type="button"
                      key={'m' + x.i}
                      data-matter-tile={x.i}
                      className={'matter-pin lv-' + first.level + (dot ? ' dot' : '') + (matters.length > 1 ? ' multi' : '') + (matterTile === x.i ? ' on' : '')}
                      style={screen(cx, cy - (dot ? 6 : 12))}
                      aria-expanded={matterTile === x.i}
                      aria-label={label}
                      title={label}
                      onClick={(e) => {
                        e.stopPropagation();
                        setMatterTile(matterTile === x.i ? null : x.i);
                      }}
                    >
                      <Icon id={first.icon} size={16} />
                    </button>
                  );
                })
              : null}
            {plates.map((x) => {
              const tags = foeTags(x.i);
              if (!tags.length) return null;
              const [cx, cy] = seat(x);
              return (
                <span key={'p' + x.i} className={'foe-plate' + (z >= NAMES_FROM ? '' : z >= ICONS_FROM ? ' icons' : ' dots')} style={screen(cx, cy + 10)}>
                  {tags.map((g) => (
                    <TagChip key={g} tag={g} compact={z >= NAMES_FROM ? undefined : z >= ICONS_FROM ? 'icon' : 'dot'} />
                  ))}
                </span>
              );
            })}
            {plan && planSi >= 0
              ? plan.anchors.map((i, k) => {
                  const [cx, cy] = iso(i);
                  return (
                    <span key={'a' + i} className={'iso-pin num' + (z < 1 ? ' small' : '') + (plan.sel === i ? ' on' : '')} style={{ ...screen(cx - 16, cy + 2), '--pin': SQUAD_HEX[planSi % SQUAD_HEX.length] } as React.CSSProperties}>
                      {k + 1}
                    </span>
                  );
                })
              : null}
          </div>
        </div>
      </div>
      <CoordOverlay
        frameRef={frameRef}
        scrollRef={scrollRef}
        svgRef={svgRef}
        tile={activeCoordTile !== null ? tiles[activeCoordTile] : undefined}
        watchKey={`${z}:${vb.x}:${vb.y}:${pad?.top}:${pad?.bottom}:${flySeq}:${pages.length}:${plan ? 1 : 0}`}
        onFly={flyToTile}
      />
      {/* reactions rising beside their tiles */}
      <BoardFloats scrollRef={scrollRef} point={tilePoint} half={36 * z} />
      <MapTools>
      <div className="map-zoom">
        <button type="button" onClick={() => zoomTo(stepZoom(zoomRef.current, 1))} disabled={zoom >= zoomLevels()[zoomLevels().length - 1]!} aria-label={t('board.zoom.in')} title={t('board.zoom.in')}>
          <svg width="14" height="14" viewBox="0 0 14 14" aria-hidden><path d="M2 6h10v2H2zM6 2h2v10H6z" fill="currentColor" /></svg>
        </button>
        <button type="button" onClick={() => zoomTo(stepZoom(zoomRef.current, -1))} disabled={zoom <= zoomLevels()[0]!} aria-label={t('board.zoom.out')} title={t('board.zoom.out')}>
          <svg width="14" height="14" viewBox="0 0 14 14" aria-hidden><path d="M2 6h10v2H2z" fill="currentColor" /></svg>
        </button>
        <button type="button" onClick={toggleWhole} aria-pressed={whole} aria-label={t(whole ? 'board.zoom.home' : 'board.zoom.whole')} title={t(whole ? 'board.zoom.home' : 'board.zoom.whole')}>
          {whole ? (
            <svg width="14" height="14" viewBox="0 0 14 14" aria-hidden><path d="M7 1l6 5h-2v7H8V9H6v4H3V6H1z" fill="currentColor" /></svg>
          ) : (
            <svg width="14" height="14" viewBox="0 0 14 14" aria-hidden><path d="M1 1h5v2H3v3H1zM8 1h5v5h-2V3H8zM1 8h2v3h3v2H1zM11 8h2v5H8v-2h3z" fill="currentColor" /></svg>
          )}
        </button>
        {lensAvailable(view) && !plan && !placing ? <LensKey /> : null}
      </div>
      <Legend game={game} view={view} lens={dlens} />
      </MapTools>
    </div>
  );
}

// The map's keys (zoom, the whole map, the districts' lens, the legend) fold into one key the size
// of the top bar's keys; a tap opens them, a press elsewhere folds them (docs/design-v2-ui.md 十四).
let toolsOpen = false;
function MapTools({ children }: { children: ReactNode }) {
  const [open, setOpenState] = useState(toolsOpen);
  const setOpen = (on: boolean) => {
    toolsOpen = on;
    setOpenState(on);
  };
  const box = useRef<HTMLDivElement>(null);
  useLayer(open, 'popover', () => setOpen(false), () => [box.current]);
  // 平时画进顶栏第二行的空位（slot.ts）；没有顶栏时自己浮在地图右上角
  const slot = useToolsSlot();
  const body = (
    <div className={slot ? 'map-tools' : 'map-rail'} ref={box} data-lane={slot ? undefined : 'r'}>
      <div className="rail-head" data-layer="bar">
        <button type="button" className={'pill round rail-key' + (open ? ' on' : '')} onClick={() => setOpen(!open)} aria-expanded={open} aria-label={t(open ? 'board.tools.close' : 'board.tools.open')} title={t(open ? 'board.tools.close' : 'board.tools.open')}>
          {open ? <Icon id="close" size={16} /> : <Icon id="map" size={16} />}
        </button>
      </div>
      {open ? (
        <div className="rail-tools" data-layer="popover">
          {children}
        </div>
      ) : null}
    </div>
  );
  return slot ? createPortal(body, slot) : body;
}

/** The key that switches the district lens (街区镜头) on and off. */
function LensKey() {
  const on = useDistrictLensOn();
  return (
    <button type="button" className="lens-key" onClick={() => setDistrictLens(!on)} aria-pressed={on} aria-label={t('lens.key')} title={t('lens.key')}>
      <svg width="14" height="14" viewBox="0 0 14 14" aria-hidden>
        <path d="M1 1h5v5H1zM8 1h5v5H8zM1 8h5v5H1zM8 8h5v5H8z" fill="none" stroke="currentColor" strokeWidth="2" />
      </svg>
    </button>
  );
}

/** The tile next to `i` on one side (none off the board). */
function neighbour(tiles: TileView[], i: number, side: 'se' | 'sw' | 'nw' | 'ne'): TileView | undefined {
  const [gx, gy] = xy(i);
  const [nx, ny] = side === 'se' ? [gx + 1, gy] : side === 'sw' ? [gx, gy + 1] : side === 'nw' ? [gx - 1, gy] : [gx, gy - 1];
  return nx >= 0 && ny >= 0 && nx < board().w && ny < board().h ? tiles[ny * board().w + nx] : undefined;
}

/** The art for a 邻格联动 stud (plus or minus). */
function artPin(up: boolean) {
  return artFor(up ? 'pin-plus' : 'pin-minus');
}

const ENTRY_EDGE = {
  north: [SX, -SY],
  east: [SX, SY],
  south: [-SX, SY],
  west: [-SX, -SY],
} as const;

function SurgeMarks({ tile, direction }: { tile: TileView; direction: SurgeDirection }) {
  const [cx, cy] = iso(tile.i);
  const support = new Set(tile.muster?.map((m) => m.tile));
  const arrow = direction === 'here' ? undefined : ENTRY_EDGE[direction];
  return (
    <g pointerEvents="none" aria-hidden="true">
      {Array.from(support, (i) => {
        const [x, y] = iso(i);
        const dx = x - cx;
        const dy = y - cy;
        return (
          <g key={i} data-surge-support={i}>
            {i === tile.i ? (
              <Diamond cx={cx} cy={cy} cut={{ kind: 'outline', width: 2, dash: 4 }} color="--ink" />
            ) : (
              <Dots pts={[[cx + dx * 0.25, cy + dy * 0.25], [x - dx * 0.25, y - dy * 0.25]]} color={COL.ink} />
            )}
          </g>
        );
      })}
      <g data-surge-entry={direction} stroke={COL.sunk} strokeWidth={1.5} fill={COL.bad}>
        {arrow ? (
          <path
            transform={`translate(${cx + arrow[0] / 2} ${cy + arrow[1] / 2}) rotate(${Math.atan2(-arrow[1], -arrow[0]) * 180 / Math.PI})`}
            d="M-9 -3H0V-6L8 0L0 6V3H-9Z"
          />
        ) : (
          <path d={`M${cx} ${cy - 6}l7 6-7 6-7-6Z`} />
        )}
      </g>
    </g>
  );
}

/** The marker over the tile looked at: a seal-red stair triangle pointing down at (cx, cy), with
 *  a dark rim so it reads over any ground. */
function SelCaret({ cx, cy }: { cx: number; cy: number }) {
  const rows = [11, 9, 7, 5, 3, 1];
  return (
    <g className="sel-caret">
      {rows.map((w, k) => (
        <rect key={'o' + k} x={cx - (w + 2) / 2} y={cy - rows.length + k - 1} width={w + 2} height={2} fill={COL.sunk} />
      ))}
      {rows.map((w, k) => (
        <rect key={k} x={cx - w / 2} y={cy - rows.length + k} width={w} height={1} fill="var(--seal)" />
      ))}
    </g>
  );
}

/** A small pixel pennant (a stair triangle) hanging from (cx, cy). */
/** 一格的地面：底板和地面上的描边、标记。只看这些参数（在棋盘的循环里算好），参数不变不重画。 */
const GroundTile = memo(function GroundTile(p: {
  i: number;
  label: string;
  cx: number;
  cy: number;
  seal: string | undefined;
  slabUrl: string | undefined;
  slabX: number;
  slabY: number;
  slabW: number;
  slabH: number;
  stripe: boolean;
  alert: boolean;
  dlens: boolean;
  /** 要描的边（逗号隔开）；街区格用街区色（edgeHex），别的己方格用警戒黄。 */
  edges: string | null;
  edgeHex: string | undefined;
  picked: string | null;
  held: boolean;
  goal: boolean;
  claimable: boolean;
  hover: boolean;
  planLit: boolean;
  ring: boolean;
  /** 镜头飞过来的这一格：第几次飞（换一次重播一次脉冲）。 */
  fly: number | null;
  claimFlash: boolean;
}) {
  const { cx, cy } = p;
  const list = (v: string | null) => (v ? (v.split(',') as ('se' | 'sw' | 'nw' | 'ne')[]) : []);
  return (
    // data-tile / data-seat: where the audit (web/audit/) clicks to check a tap picks this tile.
    <g data-tile={p.i} data-label={p.label} data-seat={`${cx},${cy}`} data-seal={p.seal}>
      {p.slabUrl ? <Px url={p.slabUrl} x={p.slabX} y={p.slabY} w={p.slabW} h={p.slabH} /> : null}
      {p.stripe ? <Diamond cx={cx} cy={cy} cut={{ kind: 'stripe' }} color="--rust" opacity={p.dlens ? 0.62 : 0.45} /> : null}
      {p.alert ? <Diamond cx={cx} cy={cy} cut={{ kind: 'hatch' }} color="--bad" opacity={0.55} /> : null}
      {/* district outer perimeter in a richer stroke of its main colour; non-district HQ keeps its brass frontier */}
      {p.edges !== null
        ? p.edgeHex !== undefined
          ? list(p.edges).map((side) => <Diamond key={'de' + side} cx={cx} cy={cy} cut={{ kind: 'edge', side }} color={p.edgeHex!} opacity={p.dlens ? 1 : 0.85} />)
          : list(p.edges).map((side) => <Diamond key={side} cx={cx} cy={cy} cut={{ kind: 'edge', side }} color="--hazard" />)
        : null}
      {/* picked district (in the district lens or when its sheet is open): bone-white outer outline
          round the whole district, the tiles we do not hold yet included */}
      {p.picked !== null ? list(p.picked).map((side) => <Diamond key={'ds' + side} cx={cx} cy={cy} cut={{ kind: 'edge', side }} color="--ink" />) : null}
      {p.held ? <Diamond cx={cx} cy={cy} cut={{ kind: 'outline', width: 3, dash: 4 }} color="--seal" /> : null}
      {p.goal ? (
        <g pointerEvents="none" data-goal-tile>
          <Diamond cx={cx} cy={cy} cut={{ kind: 'outline', width: 3 }} color="--hazard-lit" className="pulse" />
        </g>
      ) : null}
      {p.claimable ? <Diamond cx={cx} cy={cy} cut={{ kind: 'outline', width: 1.5, dash: 4 }} color="--good" className="pulse" /> : null}
      {p.hover ? <Diamond cx={cx} cy={cy} cut={{ kind: 'outline', width: 1 }} color="--ink" opacity={0.7} /> : null}
      {/* while planning: the station selected on the route strip, lit under the route's ring */}
      {p.planLit ? <Diamond cx={cx} cy={cy} cut={{ kind: 'fill' }} color="--hazard-lit" opacity={0.7} /> : null}
      {p.ring ? <Diamond cx={cx} cy={cy} cut={{ kind: 'outline', width: 2 }} color="--hazard-lit" /> : null}
      {p.fly !== null ? (
        <g key={'fly' + p.fly} pointerEvents="none">
          <Diamond cx={cx} cy={cy} cut={{ kind: 'fill' }} color="--ink" opacity={0.22} className="pulse" />
          <Diamond cx={cx} cy={cy} cut={{ kind: 'outline', width: 2 }} color="--ink" className="pulse" />
        </g>
      ) : null}
      {p.claimFlash ? (
        <g pointerEvents="none">
          <Diamond cx={cx} cy={cy} cut={{ kind: 'fill' }} color="--hazard" className="fx-claim" />
        </g>
      ) : null}
    </g>
  );
});

/** 一格上立着的东西：建筑、敌人、标记，和它脚边的读数。参数不变不重画。 */
const StandingTile = memo(function StandingTile(p: {
  i: number;
  cx: number;
  cy: number;
  veil: boolean;
  building: string | undefined;
  buildingOpacity: number | undefined;
  enemy: string | undefined;
  bust: string | undefined;
  /** 图齐了没有：只为图到了以后重画。 */
  artReady: boolean;
  enemyOpacity: number | undefined;
  mark: string | undefined;
  markColor: string;
  /** 守望进度（没有就是 null）。 */
  warden: number | null;
  owned: boolean;
  wardenUp: boolean;
  /** 建筑等级（不画就是 null），levels 是最高级。 */
  level: number | null;
  levels: number;
  /** 下一次来潮的小旗颜色（不插旗就是 null）。 */
  pennant: string | null;
  kept: boolean;
  garrison: boolean;
  alert: boolean;
}) {
  const { cx, cy } = p;
  return (
    <g pointerEvents="none" className={p.veil ? 'veiled' : undefined} data-piece={p.i}>
      {p.building !== undefined ? <BuildingPiece icon={p.building} cx={cx} cy={cy} opacity={p.buildingOpacity} /> : null}
      {p.enemy !== undefined ? <EnemyPiece icon={p.enemy} bust={p.bust} cx={cx} cy={cy} opacity={p.enemyOpacity} /> : null}
      {p.mark !== undefined ? (
        <g opacity={p.veil ? 0.35 : undefined}>
          <MarkPiece icon={p.mark} cx={cx} cy={cy} color={p.markColor} />
        </g>
      ) : null}
      {/* wardenship: progress toward claim on unowned tiles, stability on owned ones, at the tile's front */}
      {p.warden !== null ? (
        <g>
          <rect x={cx - 9} y={cy + 7} width={18} height={4} fill={COL.sunk} />
          <rect
            className={'warden' + (p.wardenUp ? ' up' : '')}
            x={cx - 8}
            y={cy + 8}
            style={{ width: Math.round((16 * Math.max(0, Math.min(100, p.warden))) / 100) }}
            height={2}
            fill={p.owned ? (p.warden <= 25 ? COL.bad : COL.ink2) : COL.good}
          />
        </g>
      ) : null}
      {/* building level: one square per level the building has, lit up to where it stands, at the left corner */}
      {p.level !== null
        ? Array.from({ length: p.levels }, (_, k) => (
            <rect key={'lv' + k} x={cx - 19 + k * 4} y={cy - 1} width={3} height={3} fill={k < p.level! ? COL.good : COL.sunk} stroke={COL.sunk} strokeWidth={0.75} />
          ))
        : null}
      {/* next surge: a pennant on the back corner, red when it is predicted lost */}
      {p.pennant !== null ? <Pennant cx={cx} cy={cy - SY + 4} color={p.pennant} /> : null}
      {/* 原位留着: its building marches with a squad, the plot kept for it (a dashed footprint) */}
      {p.kept ? <rect className="kept-plot" x={cx - 8} y={cy - 9} width={16} height={9} fill="none" stroke={COL.hazard} strokeWidth={1.5} strokeDasharray="3 2" /> : null}
      {p.garrison ? (
        <g>
          <rect x={cx + 14} y={cy - 11} width={1} height={9} fill={COL.ink} />
          <rect x={cx + 15} y={cy - 11} width={5} height={3} fill={COL.hazard} />
        </g>
      ) : null}
      {p.alert ? (
        <g className="pulse">
          <rect x={cx + 8} y={cy - 26} width={7} height={9} fill={COL.bad} stroke={COL.sunk} strokeWidth={1} />
          <rect x={cx + 11} y={cy - 24} width={1.5} height={4} fill={COL.ink} />
          <rect x={cx + 11} y={cy - 19} width={1.5} height={1.5} fill={COL.ink} />
        </g>
      ) : null}
    </g>
  );
});

function Pennant({ cx, cy, color }: { cx: number; cy: number; color: string }) {
  return (
    <g>
      <rect x={cx - 1} y={cy - 9} width={1} height={9} fill={COL.ink} />
      {[5, 4, 2, 1].map((w, k) => (
        <rect key={k} x={cx} y={cy - 9 + k} width={w} height={1} fill={color} />
      ))}
    </g>
  );
}

/** Where a planned way sets out from: a tile of ours beside its first tile (none when that is ours). */
function planHome(view: View, route: number[]): number | undefined {
  const first = route[0];
  return first === undefined || view.tiles[first]!.owned ? undefined : view.tiles.find((x) => x.owned && adjacent(x.i, first))?.i;
}

/** The plan on the ground: the route the engine filled in (close dots), back to our ground as a
 *  ring when it closes or as sparser dots beside it when it walks back the same way, a stud on
 *  each tile it passes, and the tiles other squads hold darkened with a padlock in their colour.
 *  The numbered stops are lettering over the board (Board's `board-marks`). */
function PlanLayer({ color, view, preview, anchors }: { color: string; view: View; preview: import('./Plan').PlanView | null; anchors: number[] }) {
  const focus = planFocus(preview);
  const route = focus?.route ?? [];
  const locks = planLocks(preview);
  const home = planHome(view, route);
  const way = home !== undefined ? [home, ...route] : route;
  // Each step along the grid (a walk between two tiles not side by side turns a corner).
  const go: [number, number][] = [];
  way.forEach((i, k) => {
    if (!k) go.push(iso(i));
    else go.push(...gridWalk(way[k - 1]!, i).slice(1));
  });
  const back: [number, number][] = focus?.closed && way.length > 1 ? gridWalk(way[way.length - 1]!, way[0]!) : [...go].reverse();
  const stops = new Set(anchors);
  const stopped = focus?.stopped;
  return (
    <g pointerEvents="none" className="plan-layer">
      {[...locks].map(([tile, l]) => {
        const [cx, cy] = iso(tile);
        const lc = SQUAD_HEX[Math.max(0, view.squads.findIndex((s) => s.id === l.squad)) % SQUAD_HEX.length];
        return (
          <g key={'k' + tile}>
            <Diamond cx={cx} cy={cy} cut={{ kind: 'fill' }} color="--map-bg" opacity={0.65} />
            {/* padlock: shackle over a body, in the holding squad's colour */}
            <rect x={cx - 7} y={cy - 9} width={14} height={15} fill={COL.sunk} stroke={lc} strokeWidth={1} />
            <rect x={cx - 3} y={cy - 7} width={6} height={6} fill="none" stroke={lc} strokeWidth={2} />
            <rect x={cx - 5} y={cy - 2} width={10} height={6} fill={lc} />
            <rect x={cx - 1} y={cy} width={2} height={2} fill={COL.sunk} />
          </g>
        );
      })}
      {go.length > 1 ? (
        <>
          <g opacity={focus?.closed ? 1 : 0.7}>
            <Dots pts={back} color={color} gap={focus?.closed ? 5 : 9} dy={focus?.closed ? 0 : 3} />
          </g>
          <Dots pts={go} color={color} />
        </>
      ) : null}
      {/* every tile of the way ringed on the ground in the squad's colour (what stands on it may hide its middle) */}
      {route.map((i) => (
        <Diamond key={'w' + i} cx={iso(i)[0]} cy={iso(i)[1]} cut={{ kind: 'outline', width: stops.has(i) ? 1.5 : 1, dash: stops.has(i) ? undefined : 4 }} color={cssVarName(color)} />
      ))}
      {stopped !== undefined ? <Diamond cx={iso(stopped)[0]} cy={iso(stopped)[1]} cut={{ kind: 'outline', width: 2 }} color="--bad" /> : null}
    </g>
  );
}

/** A tile in the legend: a small diamond on a slab edge, in the board's colours. */
function Swatch({ children }: { children: React.ReactNode }) {
  return (
    <svg width="20" height="16" viewBox="0 0 20 16" shapeRendering="crispEdges" aria-hidden>
      {children}
    </svg>
  );
}
const SW_TOP = 'M10 2L18 6L10 10L2 6Z';
const SW_SIDE = 'M2 6L10 10L18 6V9L10 13L2 9Z';
function SwatchTile({ top, side = 'var(--map-barrier-lo)', children }: { top: string; side?: string; children?: React.ReactNode }) {
  return (
    <Swatch>
      <path d={SW_SIDE} fill={side} />
      <path d={SW_TOP} fill={top} />
      {children}
    </Swatch>
  );
}

function Legend({ game, view, lens }: { game: Game; view: View; lens: boolean }) {
  // Only what this map can show: no surges, garrisons or rifts before their systems open.
  const threat = !!view.threat;
  const rifts = view.tiles.some((x) => x.terrain === 'rift' && (x.revealed || x.owned));
  // Sample colours from the palette: a district of ours (else the first), and for the one across
  // a seam the palette colour two places on.
  const ownDist = view.districts.find((d) => d.owned > 0) ?? view.districts[0];
  const sampleHex = paletteHex(game, ownDist?.color ?? 0);
  const sampleWash = mixHex('--map-ground', sampleHex, lens ? 0.55 : 0.35);
  const sampleEdge = shadeHex(sampleHex, 0.88);
  const altHex = paletteHex(game, (ownDist?.color ?? 0) + 2);
  const altWash = mixHex('--map-ground', altHex, 0.55);
  const foeGround = mixHex('--map-ground', '--rift-dk', 0.55);
  const row = (swatch: React.ReactNode, text: React.ReactNode) => (
    <span>
      {swatch}
      {text}
    </span>
  );
  const sealSample = lens ? artFor('tok-work') : null;
  // Folded by default: the map itself comes first.
  return (
    <details className="legend">
      <summary>{t('board.legend.title')}</summary>
      <div className="board-legend">
        {/* the district lens first while it is on: what it adds to the map */}
        {lens && (
          <>
            {row(
              <Swatch>
                {sealSample ? <image href={sealSample.url} width={20} height={16} /> : null}
              </Swatch>,
              t('lens.legend.seal'),
            )}
            {row(
              <SwatchTile top={sampleWash}>
                <path d="M10 2L18 6L10 10Z" fill={altWash} />
                <path d="M10 2V10" stroke={sampleEdge} strokeWidth="1.5" fill="none" />
              </SwatchTile>,
              t('lens.legend.seam'),
            )}
            {(['pin-plus', 'pin-minus'] as const).map((id) => {
              const a = artFor(id);
              return a ? (
                <span key={id}>
                  <Swatch>
                    <image href={a.url} x={(20 - a.w) / 2} y={(16 - a.h) / 2} width={a.w} height={a.h} />
                  </Swatch>
                  {t(id === 'pin-plus' ? 'lens.legend.plus' : 'lens.legend.minus')}
                </span>
              ) : null;
            })}
            {row(
              <SwatchTile top={sampleWash}>
                <path d={SW_TOP} stroke="var(--seal)" strokeWidth="1.5" strokeDasharray="2 2" fill="none" />
              </SwatchTile>,
              t('lens.legend.holds'),
            )}
            <i className="sep" />
          </>
        )}
        {row(<SwatchTile top="var(--map-fog-2)" side="var(--map-fog)" />, t('terrain.unknown'))}
        {row(<SwatchTile top={COL.ground} />, t('board.legend.neutral_ground'))}
        {row(<SwatchTile top={foeGround} />, t('board.legend.foe_ground'))}
        {row(
          <SwatchTile top={sampleWash}>
            <path d={SW_TOP} stroke={sampleEdge} strokeWidth="1.5" fill="none" />
          </SwatchTile>,
          t('board.legend.owned'),
        )}
        {threat &&
          row(
            <SwatchTile top={sampleWash}>
              <path d="M6 4L12 10M9 3L15 9M4 6L8 10" stroke="var(--rust)" strokeWidth="1.5" />
              <path d={SW_TOP} stroke={sampleEdge} strokeWidth="1.5" fill="none" />
            </SwatchTile>,
            t('board.legend.border'),
          )}
        {row(
          <SwatchTile top="var(--map-barrier)">
            <rect x="7" y="4" width="3" height="2" fill="var(--map-barrier-hi)" />
            <rect x="11" y="6" width="3" height="2" fill="var(--map-barrier-hi)" />
          </SwatchTile>,
          t('terrain.barrier'),
        )}
        {rifts &&
          row(
            <SwatchTile top="var(--map-rift-own)">
              <rect x="9" y="3" width="2" height="4" fill="var(--map-crack)" />
            </SwatchTile>,
            t('terrain.rift'),
          )}
        {row(
          <Swatch>
            <rect x="5" y="11" width="10" height="3" fill={COL.token} />
            <rect x="7" y="2" width="6" height="9" fill={COL.rift} />
            <rect x="8" y="4" width="1" height="2" fill={COL.token} />
            <rect x="11" y="4" width="1" height="2" fill={COL.token} />
          </Swatch>,
          t('board.legend.enemy'),
        )}
        <i className="sep" />
        {row(
          <Swatch>
            <path d={SW_TOP} fill="none" stroke={COL.good} strokeWidth="1.5" strokeDasharray="3 2" />
          </Swatch>,
          t('board.legend.claimable'),
        )}
        {threat &&
          row(
            <Swatch>
              <rect x="6" y="2" width="9" height="12" fill={COL.bad} />
              <rect x="10" y="4" width="2" height="5" fill={COL.ink} />
              <rect x="10" y="10" width="2" height="2" fill={COL.ink} />
            </Swatch>,
            <Term id="word.alert">{t('board.legend.alert')}</Term>,
          )}
        {threat &&
          row(
            <Swatch>
              <rect x="7" y="2" width="1" height="12" fill={COL.ink} />
              {[7, 5, 3, 1].map((w, k) => (
                <rect key={k} x="8" y={2 + k} width={w} height="1" fill={COL.bad} />
              ))}
            </Swatch>,
            t('board.legend.lost'),
          )}
        {shows(view, 'garrison') &&
          row(
            <Swatch>
              <rect x="6" y="2" width="1" height="12" fill={COL.ink} />
              <rect x="7" y="2" width="7" height="5" fill={COL.hazard} />
            </Swatch>,
            t('board.legend.garrison'),
          )}
        {row(
          <Swatch>
            <rect x="2" y="6" width="16" height="4" fill={COL.sunk} />
            <rect x="3" y="7" width="9" height="2" fill={COL.good} />
          </Swatch>,
          <Term id="word.warden">{t('board.legend.warden')}</Term>,
        )}
        {(view.squads.length > 1 || shows(view, 'routes')) &&
          row(
            <Swatch>
              {[2, 8, 14].map((x) => (
                <rect key={x} x={x} y="6" width="4" height="4" fill={SQUAD_HEX[0]} />
              ))}
            </Swatch>,
            view.squads[0] ? <RefChip r={squadRef(view, view.squads[0].id)} /> : t('board.legend.squad_a'),
          )}
        {view.squads.length > 1 &&
          row(
            <Swatch>
              {[2, 8, 14].map((x) => (
                <rect key={x} x={x} y="6" width="4" height="4" fill={SQUAD_HEX[1]} />
              ))}
            </Swatch>,
            view.squads[1] ? <RefChip r={squadRef(view, view.squads[1].id)} /> : t('board.legend.squad_b'),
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

type CoordState =
  | { kind: 'on'; w: number; h: number; px: number; py: number; row: string | null; col: string | null; lx: number; ly: number; rx: number; ry: number }
  | { kind: 'off'; x: number; y: number; angle: number }
  | null;

/** Two overlay states that draw the same (same kind, same fields). */
function sameCoord(a: CoordState, b: CoordState): boolean {
  if (a === b) return true;
  if (!a || !b || a.kind !== b.kind) return false;
  const [p, q] = [a as Record<string, unknown>, b as Record<string, unknown>];
  return Object.keys(p).every((k) => p[k] === q[k]);
}

/** Selected tile's row and column markers on the left and right edges of the visible board with
 *  faint dashed guides to the tile, or an edge arrow pointing towards the tile when panned away
 *  (docs/design-v2-ui.md §十二.2). */
function CoordOverlay({
  frameRef,
  scrollRef,
  svgRef,
  tile,
  watchKey,
  onFly,
}: {
  frameRef: React.RefObject<HTMLDivElement | null>;
  scrollRef: React.RefObject<HTMLDivElement | null>;
  svgRef: React.RefObject<SVGSVGElement | null>;
  tile: TileView | undefined;
  watchKey: string;
  onFly: (tile: number) => void;
}) {
  const [state, setStateRaw] = useState<CoordState>(null);
  // What was measured again draws nothing new: keep the old state, so React skips the render.
  const setState = (next: CoordState) => setStateRaw((prev) => (sameCoord(prev, next) ? prev : next));

  useLayoutEffect(() => {
    const frame = frameRef.current;
    const scroll = scrollRef.current;
    if (!frame || !scroll || !tile) {
      setState(null);
      return;
    }
    const update = () => {
      const svg = svgRef.current;
      const m = svg?.getScreenCTM();
      if (!svg || !m) {
        setState(null);
        return;
      }
      const fr = frame.getBoundingClientRect();
      const c = clearRect(scroll);
      const left = c.left - fr.left;
      const right = c.right - fr.left;
      const top = c.top - fr.top;
      const bottom = c.bottom - fr.top;
      if (bottom - top < 84 || right - left < 96) {
        setState(null);
        return;
      }
      const [cx, cy] = seat(tile);
      const p = new DOMPoint(cx, cy).matrixTransform(m);
      const px = p.x - fr.left;
      const py = p.y - fr.top;

      const leg = frame.querySelector('.legend')?.getBoundingClientRect();
      const zm = frame.querySelector('.map-zoom')?.getBoundingClientRect();
      const dbg = document.querySelector('.debug-toggle')?.getBoundingClientRect();

      const lTop = Math.max(top + 16, leg && leg.width > 0 && leg.left - fr.left < 120 ? leg.bottom - fr.top + 18 : top + 16);
      const lBot = bottom - 16;

      let obsTop = Infinity;
      let obsBot = -Infinity;
      let obsLeft: number | null = null;
      for (const r of [zm, dbg]) {
        if (!r || !r.width || !r.height) continue;
        const rl = r.left - fr.left;
        const rr = r.right - fr.left;
        if (rr > right - 96 && rl < right) {
          obsTop = Math.min(obsTop, r.top - fr.top);
          obsBot = Math.max(obsBot, r.bottom - fr.top);
          obsLeft = obsLeft === null ? rl : Math.min(obsLeft, rl);
        }
      }

      const inside = px >= left + 10 && px <= right - 10 && py >= top + 10 && py <= bottom - 10;
      if (inside) {
        // The row and the column are named only by the engine's label ("E3": the column's letters,
        // then the row's number); a part the label does not give is not shown, never made up here.
        const col = /^[A-Z]+/i.exec(tile.ref.name)?.[0] ?? null;
        const row = /\d+$/.exec(tile.ref.name)?.[0] ?? null;

        const lx = Math.round(left + 6);
        const lxTip = lx + 26;
        const ly = Math.round(Math.max(lTop, Math.min(lBot, py - (px - lxTip) / 2)));

        let rx = Math.round(right - 6);
        let ry = Math.round(Math.max(top + 16, Math.min(bottom - 16, py - (rx - 26 - px) / 2)));
        if (obsLeft !== null && ry >= obsTop - 18 && ry <= obsBot + 18) {
          if (obsLeft - 8 > px + 30) {
            rx = Math.round(obsLeft - 8);
            ry = Math.round(Math.max(top + 16, Math.min(bottom - 16, py - (rx - 26 - px) / 2)));
          } else if (obsBot + 22 <= bottom - 16) {
            ry = Math.round(obsBot + 22);
          } else {
            rx = Math.round(Math.max(left + 64, obsLeft - 8));
          }
        }
        setState({ kind: 'on', w: Math.round(fr.width), h: Math.round(fr.height), px: Math.round(px), py: Math.round(py), row, col, lx, ly, rx, ry });
        return;
      }

      // Off-screen: clamp an edge arrow inside the clear margin box pointing toward (px, py).
      const minX = left + 34;
      const maxX = right - 34;
      const minY = top + 24;
      const maxY = bottom - 24;
      const mx = (minX + maxX) / 2;
      const my = (minY + maxY) / 2;
      const vx = px - mx;
      const vy = py - my;
      const tx = vx > 0 ? (maxX - mx) / vx : vx < 0 ? (minX - mx) / vx : Infinity;
      const ty = vy > 0 ? (maxY - my) / vy : vy < 0 ? (minY - my) / vy : Infinity;
      const k = Math.min(1, tx, ty);
      let ax = Math.round(mx + vx * k);
      let ay = Math.round(my + vy * k);
      if (leg && leg.width > 0 && ax < leg.right - fr.left + 32 && ay < leg.bottom - fr.top + 22) {
        ay = Math.min(maxY, Math.round(leg.bottom - fr.top + 22));
      }
      if (obsLeft !== null && ax > obsLeft - 34 && ay >= obsTop - 22 && ay <= obsBot + 22) {
        if (obsBot + 24 <= maxY) ay = Math.round(obsBot + 24);
        else ax = Math.max(minX, Math.round(obsLeft - 36));
      }
      setState({ kind: 'off', x: ax, y: ay, angle: Math.atan2(py - ay, px - ax) });
    };

    // Scrolling, resizing and the legend folding measure at most once a frame (each measuring
    // reads the layout several times).
    let raf = 0;
    const later = () => {
      if (raf) return;
      raf = requestAnimationFrame(() => {
        raf = 0;
        update();
      });
    };
    update();
    scroll.addEventListener('scroll', later, { passive: true });
    window.addEventListener('resize', later);
    const legEl = frame.querySelector('.legend');
    legEl?.addEventListener('toggle', later);
    const dock = frame.closest('.stage')?.querySelector('.dock');
    const zoomEl = frame.querySelector('.map-zoom');
    const ro = typeof ResizeObserver !== 'undefined' ? new ResizeObserver(later) : null;
    ro?.observe(frame);
    if (dock) ro?.observe(dock);
    if (legEl) ro?.observe(legEl);
    if (zoomEl) ro?.observe(zoomEl);
    return () => {
      cancelAnimationFrame(raf);
      scroll.removeEventListener('scroll', later);
      window.removeEventListener('resize', later);
      legEl?.removeEventListener('toggle', later);
      ro?.disconnect();
    };
  }, [tile?.i, tile?.ref.name, watchKey, frameRef, scrollRef, svgRef]);

  if (!tile || !state) return null;
  if (state.kind === 'off') {
    const label = t('board.coord.fly', { tile: tile.ref.name });
    return (
      <div className="coord-overlay off">
        <button
          type="button"
          className="coord-arrow"
          data-layer="bar"
          data-term={`tile.${tile.i}`}
          data-open="fly"
          style={{ left: state.x, top: state.y }}
          onClick={() => onFly(tile.i)}
          title={label}
          aria-label={label}
        >
          <svg width="12" height="12" viewBox="0 0 12 12" style={{ transform: `rotate(${state.angle}rad)` }} aria-hidden>
            <path d="M2 6h7M6 2l4 4-4 4" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="square" />
          </svg>
          <span className="num">{tile.ref.name}</span>
        </button>
      </div>
    );
  }
  const trim = (x1: number, y1: number) => {
    const [dx, dy] = [state.px - x1, state.py - y1];
    const d = Math.hypot(dx, dy);
    if (d <= 20) return null;
    const f = (d - 16) / d;
    return <line x1={x1} y1={y1} x2={Math.round(x1 + dx * f)} y2={Math.round(y1 + dy * f)} />;
  };
  return (
    <div className="coord-overlay" aria-hidden>
      <svg className="coord-lines" width={state.w} height={state.h} viewBox={`0 0 ${state.w} ${state.h}`}>
        {state.row !== null ? trim(state.lx + 26, state.ly) : null}
        {state.col !== null ? trim(state.rx - 26, state.ry) : null}
      </svg>
      {state.row !== null ? (
        <span className="coord-mark left num" style={{ left: state.lx, top: state.ly }}>
          {state.row}
        </span>
      ) : null}
      {state.col !== null ? (
        <span className="coord-mark right num" style={{ left: state.rx, top: state.ry }}>
          {state.col}
        </span>
      ) : null}
    </div>
  );
}
