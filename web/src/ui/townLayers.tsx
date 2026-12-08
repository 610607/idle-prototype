// 分层地图（docs/map-layers.md，#534）：地板、格子边上的墙和门、物件、挂件、外圈，按格子从后往前排好。
// 素材在 assets/town（catalog.json 记着尺寸和锚点）；小队站的那间房前边的墙换矮的那张。
import type { ReactNode } from 'react';
import type { SkirmishView } from '../types';
import catalog from '../assets/town/catalog.json';
import { SX, SY } from './iso';

const urls = import.meta.glob('../assets/town/*.png', { eager: true, query: '?url', import: 'default' }) as Record<string, string>;
const art = (id: string): string | undefined => urls[`../assets/town/${id}.png`];

type Spot = { size: number[]; anchor: number[] };
const CELL: Spot = catalog.cell;
const OBJECTS = catalog.objects as unknown as Record<string, { cells: number; faces: Record<string, { img: string } & Spot>; hug: boolean }>;

export const isoXY = (x: number, y: number): [number, number] => [(x - y) * SX, (x + y) * SY];

/** 一张图放在格心 (cx, cy)：按锚点摆。 */
function Img({ id, cx, cy, spot = CELL, dim }: { id: string; cx: number; cy: number; spot?: Spot; dim?: number }) {
  const url = art(id);
  if (!url) return null;
  return (
    <image
      href={url}
      x={Math.round(cx - spot.anchor[0]!)}
      y={Math.round(cy - spot.anchor[1]!)}
      width={spot.size[0]}
      height={spot.size[1]}
      style={dim ? { filter: `brightness(${1 - dim})` } : undefined}
    />
  );
}

/** 地板换着用三款（美术 #533：floor-x、-2、-3），按 (x, y) 挑；没有那款就用原图。 */
export function floorId(id: string, x: number, y: number): string {
  const v = (((x * 7 + y * 13 + x * y) % 3) + 3) % 3;
  const alt = v ? `${id}-${v + 1}` : id;
  return art(alt) ? alt : id;
}

type Fringe = { from: string[]; sides: Record<string, string[]>; corners: Record<string, string[]> };
const FRINGES = (catalog as unknown as { fringes?: Record<string, Fringe> }).fringes ?? {};
const RANK = catalog.ground as unknown as Record<string, { rank?: number }>;
const pick = (ids: string[], x: number, y: number) => ids[(((x * 7 + y * 13) % ids.length) + ids.length) % ids.length]!;

/**
 * 毛边（美术 #528）：屋外地面之间，邻格（东南西北）比这格高、又会长毛边，就在这格叠那条边的毛边；
 * 斜对角高、挨着它的两条边都没叠同一种时叠外角。`ground(x, y)` 给地面 id，屋里或出界给 undefined。
 */
export function fringesAt(ground: (x: number, y: number) => string | undefined, x: number, y: number): string[] {
  const me = ground(x, y);
  const r = me ? RANK[me]?.rank : undefined;
  if (r === undefined) return [];
  const kindOf = (gx: number, gy: number) => {
    const g = ground(gx, gy);
    const gr = g ? RANK[g]?.rank : undefined;
    if (!g || gr === undefined || gr <= r) return undefined;
    return Object.keys(FRINGES).find((k) => FRINGES[k]!.from.includes(g));
  };
  const out: string[] = [];
  const sides: Record<string, string | undefined> = { n: kindOf(x, y - 1), s: kindOf(x, y + 1), w: kindOf(x - 1, y), e: kindOf(x + 1, y) };
  for (const [side, k] of Object.entries(sides)) if (k) out.push(pick(FRINGES[k]!.sides[side] ?? [], x, y));
  const corners: [string, number, number, string, string][] = [
    ['nw', -1, -1, 'n', 'w'],
    ['ne', 1, -1, 'n', 'e'],
    ['sw', -1, 1, 's', 'w'],
    ['se', 1, 1, 's', 'e'],
  ];
  for (const [c, dx, dy, a, b] of corners) {
    const k = kindOf(x + dx, y + dy);
    if (k && sides[a] !== k && sides[b] !== k) out.push(pick(FRINGES[k]!.corners[c] ?? [], x, y));
  }
  return out.filter(Boolean);
}

/** 地板图（铺在石板上）。外圈 `dim` 越往外越暗。 */
export function Floor({ id, x, y, dim, fringe }: { id: string; x: number; y: number; dim?: number; fringe?: string[] }) {
  const [cx, cy] = isoXY(x, y);
  return (
    <>
      <Img id={floorId(id, x, y)} cx={cx} cy={cy} dim={dim} />
      {fringe?.map((f) => <Img key={f} id={f} cx={cx} cy={cy} dim={dim} />)}
    </>
  );
}

/** 一件要排先后的东西：`d` = x + y（越大越靠前），同一格里按 `layer` 先后（边 0、挂件 1、物件 2）。 */
export type Item = { key: string; d: number; x: number; layer: number; col: number; node: ReactNode };

/** 外圈的景：只看不进，按格子散一些树丛石头（固定的，不随机）。 */
const SCENERY: [number, string][] = [
  [0.3, 'prop-pine'],
  [0.45, 'prop-tree'],
  [0.58, 'prop-bush'],
  [0.63, 'prop-rocks'],
];
function hash01(x: number, y: number): number {
  let h = (x * 374761393 + y * 668265263) | 0;
  h = Math.imul(h ^ (h >>> 13), 1274126177);
  return ((h ^ (h >>> 16)) >>> 0) / 4294967296;
}

/** 这一格的外圈有多深（地图里是 0）。 */
export const ringOf = (sk: SkirmishView, x: number, y: number) => Math.max(0, -x, x - sk.w + 1, -y, y - sk.h + 1);
export const ringDim = (r: number) => Math.min(0.8, r * 0.18);

/**
 * 边、柱子、挂件、物件、外圈的景，按 (x + y, x, 层) 排好。`low` 是要画矮墙的那间房（0 = 没有）。
 */
export function townItems(sk: SkirmishView, low: number): Item[] {
  const { w, h } = sk;
  const room = (x: number, y: number) => (x >= 0 && y >= 0 && x < w && y < h ? (sk.room?.[y * w + x] ?? 0) : 0);
  const edges = new Map<string, NonNullable<SkirmishView['edges']>[number]>();
  for (const e of sk.edges ?? []) edges.set(`${e.at[0]},${e.at[1]},${e.side}`, e);
  // 这条边是不是那间房的前墙（房间在它的 -y / -x 那边，这一格不在房里）
  const front = (x: number, y: number, side: 'n' | 'w') => {
    if (!low) return false;
    const inner = side === 'n' ? room(x, y - 1) : room(x - 1, y);
    return inner === low && room(x, y) !== low;
  };
  const out: Item[] = [];
  const push = (x: number, y: number, layer: number, key: string, node: ReactNode) => out.push({ key, d: x + y, x, layer, col: x - y, node });

  const cells = new Set<string>();
  for (const e of sk.edges ?? []) {
    const [x, y] = e.at;
    cells.add(`${x},${y}`);
    cells.add(`${x + 1},${y}`);
    cells.add(`${x},${y + 1}`);
  }
  for (const k of cells) {
    const [x, y] = k.split(',').map(Number) as [number, number];
    const [cx, cy] = isoXY(x, y);
    const parts: ReactNode[] = [];
    for (const side of ['n', 'w'] as const) {
      const e = edges.get(`${x},${y},${side}`);
      if (!e) continue;
      const lo = front(x, y, side);
      const st = e.style;
      let id =
        e.kind === 'door' ? `door-${st}-${side}` : e.kind === 'jail' ? `jaildoor-${side}` : e.kind === 'wall' ? `wall-${st}-${side}` : `wall-${st}-${side}-${e.kind}`;
      if (lo) id = (e.kind === 'win' || e.kind === 'flower' ? `wall-${st}-${side}` : id) + '-low';
      // 看得见的那面在屋里（这一格是室内）：有 inside 图就用（美术 #533）
      else if ((e.kind === 'wall' || e.kind === 'win') && room(x, y) > 0 && art(id + '-in')) id += '-in';
      if (!art(id) && e.kind === 'flower') id = `wall-${st}-${side}-win`;
      parts.push(<Img key={side} id={id} cx={cx} cy={cy} />);
    }
    // 柱子画在这一格西北角那一点：碰到它的四条边（本格 n、w，西邻 n，北邻 w）里有门、牢门就画；
    // 否则有边、又不是一条直墙从中间穿过（拐角、T 字、尽头）才画（docs/map-layers.md）
    const touch = [edges.get(`${x},${y},n`), edges.get(`${x},${y},w`), edges.get(`${x - 1},${y},n`), edges.get(`${x},${y - 1},w`)];
    const any = touch.find(Boolean);
    const has = touch.map(Boolean);
    const straight = (has[0] && has[2] && !has[1] && !has[3]) || (has[1] && has[3] && !has[0] && !has[2]);
    const doorish = touch.some((e) => e && (e.kind === 'door' || e.kind === 'jail'));
    if (any && (doorish || !straight)) {
      const lo = front(x, y, 'n') || front(x, y, 'w') || front(x - 1, y, 'n') || front(x, y - 1, 'w');
      parts.push(<Img key="post" id={`wall-${any.style}-post${lo ? '-low' : ''}`} cx={cx} cy={cy} />);
    }
    if (parts.length) push(x, y, 0, 'e' + k, <g>{parts}</g>);
  }
  for (const m of sk.mounts ?? []) {
    const [x, y] = m.at;
    if (front(x, y, m.side)) continue; // 墙矮了，挂在上面的不画
    const [cx, cy] = isoXY(x, y);
    push(x, y, 1, `m${x},${y},${m.side}`, <Img id={`mount-${m.id}-${m.side}`} cx={cx} cy={cy} />);
  }
  // 物件：两格的（床、摊位）两格各记一条，合成一张，按靠前那格排
  const at = new Map<string, string>();
  for (const o of sk.objects ?? []) at.set(`${o.at[0]},${o.at[1]}`, o.id);
  const done = new Set<string>();
  for (const o of sk.objects ?? []) {
    const [x, y] = o.at;
    const def = OBJECTS[o.id];
    if (!def || done.has(`${x},${y}`)) continue;
    let [fx, fy] = [x, y];
    let face = o.face ?? (def.hug ? 'n' : 'x');
    if (def.cells === 2) {
      if (at.get(`${x + 1},${y}`) === o.id) {
        [fx, face] = [x + 1, 'x'];
        done.add(`${x + 1},${y}`);
      } else if (at.get(`${x},${y + 1}`) === o.id) {
        [fy, face] = [y + 1, 'y'];
        done.add(`${x},${y + 1}`);
      }
    }
    const f = def.faces[face] ?? Object.values(def.faces)[0]!;
    const [ax, ay] = isoXY(x, y);
    const [bx, by] = isoXY(fx, fy);
    const off = o.off ?? [0, 0];
    const cx = (ax + bx) / 2 + ((off[0] - off[1]) * SX) / 8;
    const cy = (ay + by) / 2 + ((off[0] + off[1]) * SY) / 8;
    push(fx, fy, 2, `o${x},${y}`, <Img id={f.img} cx={cx} cy={cy} spot={f} />);
  }
  // 外圈的景
  const B = sk.border ?? 0;
  for (let y = -B; y < h + B; y++)
    for (let x = -B; x < w + B; x++) {
      const r = ringOf(sk, x, y);
      if (!r) continue;
      const p = hash01(x, y);
      const id = SCENERY.find(([cut]) => p < cut)?.[1];
      if (!id) continue;
      const def = OBJECTS[id.slice('prop-'.length)];
      const f = def ? Object.values(def.faces)[0]! : CELL;
      const [cx, cy] = isoXY(x, y);
      push(x, y, 2, `s${x},${y}`, <Img id={id} cx={cx} cy={cy} spot={f} dim={ringDim(r)} />);
    }
  return out.sort((a, b) => a.d - b.d || a.x - b.x || a.layer - b.layer);
}

/**
 * 人前面那些要再画一遍的东西：人站在它身后（同一列附近、靠后几排），而它前面没有人。
 * 人那一层画在所有墙和家具之后（滑动不断），这样身后的墙和家具压回人身上。
 */
export function occluders(items: Item[], pieces: [number, number][]): Item[] {
  if (!pieces.length) return [];
  return items.filter((it) => {
    if (it.key.startsWith('s')) return false;
    const near = pieces.filter(([px, py]) => Math.abs(px - py - it.col) <= 1);
    return near.some(([px, py]) => px + py < it.d && px + py >= it.d - 3) && !near.some(([px, py]) => px + py >= it.d && px + py <= it.d + 2);
  });
}
