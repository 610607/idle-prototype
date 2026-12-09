// 分层地图（docs/map-layers.md，#534）：地板、格子边上的墙和门、物件、挂件、外圈，按格子从后往前排好。
// 素材在 assets/town（catalog.json 记着尺寸和锚点）；小队站的那间房前边的墙换矮的那张。
import { useEffect, useRef, type ReactNode, type RefObject } from 'react';
import { useFigure } from '../art/figures';
import { recipes } from '../art/data';
import type { SkirmishView } from '../types';
import catalog from '../assets/town/catalog.json';
import { SX, SY } from './iso';

const urls = import.meta.glob('../assets/town/*.png', { eager: true, query: '?url', import: 'default' }) as Record<string, string>;
const duskUrls = import.meta.glob('../assets/town-dusk/*.png', { eager: true, query: '?url', import: 'default' }) as Record<string, string>;
const shadowUrls = import.meta.glob('../assets/town-shadow/*.png', { eager: true, query: '?url', import: 'default' }) as Record<string, string>;
const art = (id: string): string | undefined => urls[`../assets/town/${id}.png`];
/** 傍晚版（美术 #530，同尺寸同锚点）；没有就用白天那张。 */
const artAt = (id: string, dusk?: boolean): string | undefined => (dusk && duskUrls[`../assets/town-dusk/${id}.png`]) || art(id);

/** 怎么画这一遍：傍晚换 town-dusk 的图，光圈里（`lit` 里的格 "x,y"）的东西照旧用白天的。 */
export type Paint = { dusk: boolean; lit: Set<string> };
const DAY: Paint = { dusk: false, lit: new Set() };
const duskAt = (p: Paint, x: number, y: number) => p.dusk && !p.lit.has(`${x},${y}`);

type Spot = { size: number[]; anchor: number[] };
const CELL: Spot = catalog.cell;
const OBJECTS = catalog.objects as unknown as Record<string, { cells: number; faces: Record<string, { img: string } & Spot>; hug: boolean }>;

export const isoXY = (x: number, y: number): [number, number] => [(x - y) * SX, (x + y) * SY];

/** 一张图放在格心 (cx, cy)：按锚点摆。 */
type Anim = { frames: Record<string, string[]>; kind: Record<string, string>; ms: Record<string, number>; smoke?: { frames: string[]; ms: number; at: Record<string, number[]> } & Spot };
const ANIM = (catalog as unknown as { anim?: Anim }).anim;
/** 两帧的东西（美术 #532）：第二帧的图和换帧间隔；没有就是 null。 */
function framesOf(id: string, dusk?: boolean): { f2: string; ms: number } | null {
  const fr = ANIM?.frames[id];
  const ms = ANIM?.ms[ANIM.kind[id] ?? ''];
  const f2 = fr?.[1] && artAt(fr[1], dusk);
  return f2 && ms ? { f2, ms } : null;
}
/**
 * 小镇动效统一走一只钟（#577）：每件东西按相位分进 PHASES 档，钟每 TICK_MS 走一格、看哪些档该换帧
 * （换帧时刻都落在格上，火苗、烟按一格一帧）。画布（townCanvas，#589）按词只重画换了帧的那几块；
 * svg 里剩下的几件（人起伏、入口标记、挡在人前面的东西）按 svg 上 data-a 属性里的词显隐（AnimStyle）。
 */
const PHASES = 4;
const TICK_MS = 250;
const BOB_MS = 800;
const GATE_MS = 600;
const phaseOf = (phase: number) => Math.min(PHASES - 1, Math.floor(phase * PHASES));
/** 这一刻该亮的词：两帧的第二帧 f<ms>-<档>、起伏 bob-<档>、入口标记 gate、烟第几帧 smoke-<k>。 */
function animWords(t: number): string {
  const out: string[] = [];
  const msSet = new Set(Object.values(ANIM?.ms ?? {}));
  for (const ms of msSet) for (let b = 0; b < PHASES; b++) if (Math.floor((t + (b * 2 * ms) / PHASES) / ms) % 2 === 1) out.push(`f${ms}-${b}`);
  for (let b = 0; b < PHASES; b++) if (Math.floor((t + (b * 2 * BOB_MS) / PHASES) / BOB_MS) % 2 === 1) out.push(`bob-${b}`);
  if (Math.floor(t / GATE_MS) % 2 === 1) out.push('gate');
  const sm = ANIM?.smoke;
  if (sm) out.push(`smoke-${Math.floor(t / sm.ms) % sm.frames.length}`);
  return out.join(' ');
}
/** 钟走的这一格该亮的词（见 animWords）；减少动效时只留烟的第一帧，不再走。 */
const still = () => typeof matchMedia !== 'undefined' && matchMedia('(prefers-reduced-motion: reduce)').matches;
const listeners = new Set<(words: string) => void>();
let clockId = 0;
let clockT0 = 0;
let lastWords = '';
function clockNow(): string {
  return still() ? animWords(0).replace(/\b(f\d+|bob)-\d+\b|\bgate\b/g, '').trim() : animWords(Math.round((performance.now() - clockT0) / TICK_MS) * TICK_MS);
}
/** 订一只全局的钟：先马上给一次现在的词，之后词变了才叫。返回退订。 */
export function onTownTick(cb: (words: string) => void): () => void {
  if (!listeners.size) {
    clockT0 = performance.now();
    lastWords = clockNow();
    if (!still())
      clockId = window.setInterval(() => {
        const w = clockNow();
        if (w === lastWords) return;
        lastWords = w;
        for (const l of listeners) l(w);
      }, TICK_MS);
  }
  listeners.add(cb);
  cb(lastWords);
  return () => {
    listeners.delete(cb);
    if (!listeners.size) window.clearInterval(clockId);
  };
}
/** 钟：把词写到 el 的 data-a 上（svg 里剩下的几件会动的东西按它换）。 */
export function useTownClock(ref: RefObject<Element | null>, on: boolean) {
  useEffect(() => {
    const el = ref.current;
    if (!el || !on) return;
    return onTownTick((w) => el.setAttribute('data-a', w));
  }, [ref, on]);
}
/** 钟的样式表，放在棋盘 svg 里一次。 */
export function AnimStyle() {
  const rules: string[] = ['.sk-f2,.sk-smoke image{opacity:0}'];
  for (const ms of new Set(Object.values(ANIM?.ms ?? {})))
    for (let b = 0; b < PHASES; b++) rules.push(`[data-a~="f${ms}-${b}"] .sk-f1.q${ms}-${b}{opacity:0}`, `[data-a~="f${ms}-${b}"] .sk-f2.q${ms}-${b}{opacity:1}`);
  for (let b = 0; b < PHASES; b++) rules.push(`[data-a~="bob-${b}"] .sk-bob.b${b}{transform:translateY(-1px)}`);
  rules.push('[data-a~="gate"] .sk-gate-bob{transform:translateY(-3px)}');
  (ANIM?.smoke?.frames ?? []).forEach((_, k) => rules.push(`[data-a~="smoke-${k}"] .sk-smoke image:nth-of-type(${k + 1}){opacity:1}`));
  return <style>{rules.join('\n')}</style>;
}
/** 起伏那一层的类名：按人的下标分档。 */
export const bobClass = (k: number) => `sk-bob b${(k * 3) % PHASES}`;

/** 一张图（两帧的东西叠第二帧，按钟来回换，`phase` 错开相位）。 */
function Frames({ id, x, y, w, h, dusk, phase, style }: { id: string; x: number; y: number; w: number; h: number; dusk?: boolean; phase: number; style?: React.CSSProperties }) {
  const url = artAt(id, dusk);
  if (!url) return null;
  const an = framesOf(id, dusk);
  if (!an) return <image href={url} x={x} y={y} width={w} height={h} style={style} />;
  const q = `q${an.ms}-${phaseOf(phase)}`;
  return (
    <>
      <image className={'sk-f1 ' + q} href={url} x={x} y={y} width={w} height={h} style={style} />
      <image className={'sk-f2 ' + q} href={an.f2} x={x} y={y} width={w} height={h} style={style} />
    </>
  );
}

function Img({ id, cx, cy, spot = CELL, dim, dusk }: { id: string; cx: number; cy: number; spot?: Spot; dim?: number; dusk?: boolean }) {
  return (
    <Frames
      id={id}
      x={Math.round(cx - spot.anchor[0]!)}
      y={Math.round(cy - spot.anchor[1]!)}
      w={spot.size[0]!}
      h={spot.size[1]!}
      dusk={dusk}
      phase={hash01(Math.round(cx), Math.round(cy))}
      style={dim ? { filter: `url(#${voidId(dim)})` } : undefined}
    />
  );
}

/** 炉子、壁炉冒的烟：贴在物件锚点加偏移处，四帧循环。 */
function Smoke({ id, cx, cy }: { id: string; cx: number; cy: number }) {
  const sm = ANIM?.smoke;
  const at = sm?.at[id];
  if (!sm || !at) return null;
  const [x, y] = [Math.round(cx + at[0]! - sm.anchor[0]!), Math.round(cy + at[1]! - sm.anchor[1]!)];
  return (
    <g className="sk-smoke" pointerEvents="none">
      {sm.frames.map((f) => {
        const url = art(f);
        return url ? (
          <image key={f} href={url} x={x} y={y} width={sm.size[0]} height={sm.size[1]} />
        ) : null;
      })}
    </g>
  );
}

/** 地板换着用三款（美术 #533：floor-x、-2、-3），按 (x, y) 挑；没有那款就用原图。 */
export function floorId(id: string, x: number, y: number): string {
  const v = Math.floor(hash01(x * 5 + 3, y * 9 + 1) * 3);
  const alt = v ? `${id}-${v + 1}` : id;
  return art(alt) ? alt : id;
}

type Fringe = { from: string[]; sides: Record<string, string[]>; corners: Record<string, string[]>; inner?: Record<string, string[]> };
const FRINGES = (catalog as unknown as { fringes?: Record<string, Fringe> }).fringes ?? {};
const AO = (catalog as unknown as { ao?: { alpha: number; n?: { img: string } & Spot; w?: { img: string } & Spot } }).ao;
const RANK = catalog.ground as unknown as Record<string, { rank?: number }>;
/** 按 (x, y) 散列挑一款（`salt` 让同一格的几条边各挑各的）；不用 (x*7+y*13)%n，两款时沿边会规则交替。 */
const pick = (ids: string[], x: number, y: number, salt = 0) => ids[Math.floor(hash01(x * 31 + salt * 7, y * 17 - salt * 13) * ids.length)]!;
const SIDE_SALT: Record<string, number> = { n: 1, s: 2, w: 3, e: 4 };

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
    // 水那格只叠水岸，别的格不叠水岸
    return Object.keys(FRINGES).find((k) => (r === 0) === (k === 'bank') && FRINGES[k]!.from.includes(g));
  };
  const out: string[] = [];
  const sides: Record<string, string | undefined> = { n: kindOf(x, y - 1), s: kindOf(x, y + 1), w: kindOf(x - 1, y), e: kindOf(x + 1, y) };
  for (const [side, k] of Object.entries(sides)) if (k) out.push(pick(FRINGES[k]!.sides[side] ?? [], x, y, SIDE_SALT[side]));
  const corners: [string, number, number, string, string][] = [
    ['nw', -1, -1, 'n', 'w'],
    ['ne', 1, -1, 'n', 'e'],
    ['sw', -1, 1, 's', 'w'],
    ['se', 1, 1, 's', 'e'],
  ];
  for (const [c, dx, dy, a, b] of corners) {
    const k = kindOf(x + dx, y + dy);
    if (k && sides[a] !== k && sides[b] !== k) out.push(pick(FRINGES[k]!.corners[c] ?? [], x, y));
    // 两条相邻边叠了同一种毛边：再叠内角，把相接的尖角填圆
    const ka = sides[a];
    if (ka && ka === sides[b]) out.push(pick(FRINGES[ka]!.inner?.[c] ?? [], x, y));
  }
  return out.filter(Boolean);
}

/** 地板图（铺在石板上）。外圈 `dim` 越往外越暗。 */
export function Floor({ id, x, y, dim, fringe, paint = DAY }: { id: string; x: number; y: number; dim?: number; fringe?: string[]; paint?: Paint }) {
  const [cx, cy] = isoXY(x, y);
  const dusk = duskAt(paint, x, y);
  return (
    <>
      <Img id={floorId(id, x, y)} cx={cx} cy={cy} dim={dim} dusk={dusk} />
      {fringe?.map((f) => <Img key={f} id={f} cx={cx} cy={cy} dim={dim} dusk={dusk} />)}
    </>
  );
}

/** 一件要排先后的东西：`d` = x + y（越大越靠前），同一格里按 `layer` 先后（边 0、挂件 1、物件 2）。 */
export type Item = { key: string; d: number; x: number; layer: number; col: number; node: ReactNode; box: Box; z?: number; zx?: number };
/** 画面上占的长方形 [左, 上, 右, 下]（像素）。 */
export type Box = [number, number, number, number];
/** 人那一层在格里的先后：在这格的边、柱子、挂件、物件之后。 */
const PERSON_LAYER = 3;
/**
 * 渲染顺序（#576）：墙、家具、人都按 (x + y, x, 层) 从后往前排，一套规则。人为了走动时滑过去画在单独一层，
 * 所以每个人身上再叠一遍“排在他后面、又和他的画面相交”的东西：效果等同于把人插进同一张排好的单子里。
 */
export function frontOf(items: Item[], x: number, y: number, box: Box): Item[] {
  const d = x + y;
  return items.filter((it) => {
    if (!(it.box[0] < box[2] && it.box[2] > box[0] && it.box[1] < box[3] && it.box[3] > box[1])) return false;
    // 墙和柱子按它们真正所在的线、点比（格子北边的中点、西北角），不按所在格的格心
    const [z, zx] = [it.z ?? it.d, it.zx ?? it.x];
    return z > d || (z === d && (zx > x || (zx === x && it.layer > PERSON_LAYER)));
  });
}

/** 外圈的景：只看不进的树墙（固定的，不随机）。按格挑哪种树。 */
const SCENERY: [number, string][] = [
  [0.32, 'prop-pine'],
  [0.52, 'prop-pine-2'],
  [0.66, 'prop-tree'],
  [0.76, 'prop-tree-2'],
  [0.84, 'prop-tree-3'],
  [0.95, 'prop-bush'],
  [1, 'prop-rocks'],
];
function hash01(x: number, y: number): number {
  let h = (x * 374761393 + y * 668265263) | 0;
  h = Math.imul(h ^ (h >>> 13), 1274126177);
  return ((h ^ (h >>> 16)) >>> 0) / 4294967296;
}
/** 低频噪声（每 `s` 格一个点，中间平滑插值）：树墙按它成丛。 */
function noise(x: number, y: number, s = 3): number {
  const [gx, gy] = [Math.floor(x / s), Math.floor(y / s)];
  const [fx, fy] = [x / s - gx, y / s - gy];
  const [u, v] = [fx * fx * (3 - 2 * fx), fy * fy * (3 - 2 * fy)];
  const h = (i: number, j: number) => hash01(gx + i + 977, gy + j - 541);
  return (h(0, 0) * (1 - u) + h(1, 0) * u) * (1 - v) + (h(0, 1) * (1 - u) + h(1, 1) * u) * v;
}

/** 这一格的外圈有多深（地图里是 0）。 */
export const ringOf = (sk: SkirmishView, x: number, y: number) => Math.max(0, -x, x - sk.w + 1, -y, y - sk.h + 1);
/** 外圈往底色混多少（0–0.9）：按到地图边的距离，每格散列抖一点，不按整圈一刀切。 */
export const ringDim = (r: number, x: number, y: number, B = 4) => (r ? Math.max(0.08, Math.min(0.9, 0.85 * (r / Math.max(1, B)) + (hash01(x * 3 + 11, y * 5 - 7) - 0.5) * 0.2)) : 0);
/** 最外一圈的地面成片地缺一些，边是毛的，不是一条直线。 */
export const ringGone = (r: number, x: number, y: number, B: number) => r >= B && noise(x + 50, y + 50, 2) < 0.5;
/** 混色分档（滤镜 id）：10 档够看不出台阶。 */
export const VOID_STEPS = 10;
const voidId = (k: number) => `sk-void-${Math.max(1, Math.min(VOID_STEPS - 1, Math.round(k * VOID_STEPS)))}`;
/** 外圈往底色 #24161e（--town-void）混的滤镜；放在棋盘 svg 里一次。 */
export function VoidDefs() {
  const [r, g, b] = [0x24 / 255, 0x16 / 255, 0x1e / 255];
  return (
    <defs>
      {Array.from({ length: VOID_STEPS - 1 }, (_, i) => {
        const k = (i + 1) / VOID_STEPS;
        const m = 1 - k;
        return (
          <filter key={i} id={voidId(k)} colorInterpolationFilters="sRGB" x="0" y="0" width="1" height="1">
            <feColorMatrix type="matrix" values={`${m} 0 0 0 ${k * r} 0 ${m} 0 0 ${k * g} 0 0 ${m} 0 ${k * b} 0 0 0 1 0`} />
          </filter>
        );
      })}
    </defs>
  );
}

/**
 * 外圈里的路：每个入口往地图外一直铺到边（路面同入口那格，草地入口铺土路），路边立一块路牌。
 * `road` 的键是 "x,y"。
 */
export function ringRoads(sk: SkirmishView): { road: Map<string, string>; signs: [number, number][] } {
  const road = new Map<string, string>();
  const signs: [number, number][] = [];
  const B = sk.border ?? 0;
  if (!B || !sk.floor) return { road, signs };
  for (const e of sk.entrances) {
    const [x, y] = [e.cell % sk.w, Math.floor(e.cell / sk.w)];
    const [dx, dy] = x === 0 ? [-1, 0] : x === sk.w - 1 ? [1, 0] : y === 0 ? [0, -1] : y === sk.h - 1 ? [0, 1] : [0, 0];
    if (!dx && !dy) continue;
    const fl = sk.floor[e.cell];
    const id = !fl || fl === 'floor-grass' ? 'floor-path' : fl;
    for (let k = 1; k <= B; k++) road.set(`${x + dx * k},${y + dy * k}`, id);
    // 路牌立在路的后侧（不挡入口那格）
    const [px, py] = dx ? [0, -1] : [-1, 0];
    signs.push([x + dx + px, y + dy + py]);
  }
  return { road, signs };
}

/**
 * 边、柱子、挂件、物件、外圈的景，按 (x + y, x, 层) 排好。`low` 是要画矮墙的那间房（0 = 没有）。
 */
export function townItems(sk: SkirmishView, low: number, paint: Paint = DAY): Item[] {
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
  const push = (x: number, y: number, layer: number, key: string, node: ReactNode, box?: Box, z?: [number, number]) => {
    const [cx, cy] = isoXY(x, y);
    out.push({ key, d: x + y, x, layer, col: x - y, node, box: box ?? [cx - 37, cy - 81, cx + 37, cy + 29], z: z?.[0], zx: z?.[1] });
  };
  const spotBox = (cx: number, cy: number, f: Spot): Box => [cx - f.anchor[0]!, cy - f.anchor[1]!, cx - f.anchor[0]! + f.size[0]!, cy - f.anchor[1]! + f.size[1]!];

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
      // 北边的中点在 (x, y - ½)，西边的在 (x - ½, y)
      const box: Box = side === 'n' ? [cx - 4, cy - 44, cx + 36, cy + 4] : [cx - 36, cy - 44, cx + 4, cy + 4];
      push(x, y, 0, `e${k}${side}`, <Img id={id} cx={cx} cy={cy} dusk={duskAt(paint, x, y)} />, box, side === 'n' ? [x + y - 0.5, x] : [x + y - 0.5, x - 0.5]);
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
      // 柱子在西北角 (x - ½, y - ½)
      push(x, y, 0.5, `e${k}p`, <Img id={`wall-${any.style}-post${lo ? '-low' : ''}`} cx={cx} cy={cy} dusk={duskAt(paint, x, y)} />, [cx - 6, cy - 46, cx + 6, cy - 12], [x + y - 1, x - 0.5]);
    }
  }
  for (const m of sk.mounts ?? []) {
    const [x, y] = m.at;
    if (front(x, y, m.side)) continue; // 墙矮了，挂在上面的不画
    const [cx, cy] = isoXY(x, y);
    const box: Box = m.side === 'n' ? [cx - 4, cy - 50, cx + 36, cy + 4] : [cx - 36, cy - 50, cx + 4, cy + 4];
    push(x, y, 1, `m${x},${y},${m.side}`, <Img id={`mount-${m.id}-${m.side}`} cx={cx} cy={cy} dusk={duskAt(paint, x, y)} />, box, m.side === 'n' ? [x + y - 0.5, x] : [x + y - 0.5, x - 0.5]);
  }
  // 物件：at 是占的格里 x、y 最小那格；大件按 slices 切成竖条，每条跟着自己那格排（docs/map-layers.md）
  for (const p of placed(sk)) {
    if (p.top) continue; // 跨街彩旗：等人画完整层画（townTop）
    const dusk = duskAt(paint, p.x, p.y);
    if (!p.slices) {
      push(
        p.x,
        p.y,
        2,
        `o${p.at[0]},${p.at[1]}`,
        <>
          <Img id={p.img} cx={p.cx} cy={p.cy} spot={p.spot} dusk={dusk} />
          <Smoke id={p.img} cx={p.cx} cy={p.cy} />
        </>,
        spotBox(p.cx, p.cy, p.spot),
      );
      continue;
    }
    const url = artAt(p.img, dusk);
    if (!url) continue;
    const [left, top] = [Math.round(p.cx - p.spot.anchor[0]!), Math.round(p.cy - p.spot.anchor[1]!)];
    const [w, h] = [p.spot.size[0]!, p.spot.size[1]!];
    for (const [x0, x1, [dx, dy]] of p.slices) {
      const [sx, sy] = [p.at[0] + dx, p.at[1] + dy];
      push(
        sx,
        sy,
        2,
        `o${p.at[0]},${p.at[1]}:${x0}`,
        <svg x={left + x0} y={top} width={x1 - x0} height={h} viewBox={`${x0} 0 ${x1 - x0} ${h}`} overflow="hidden">
          <Frames id={p.img} x={0} y={0} w={w} h={h} dusk={dusk} phase={hash01(p.at[0], p.at[1])} />
        </svg>,
        [left + x0, top, left + x1, top + h],
      );
    }
  }
  // 外圈的树墙：最外两圈密（九成），往里稀到三成，按低频噪声成丛；路和路牌那格空着
  const B = sk.border ?? 0;
  const { road, signs } = ringRoads(sk);
  const sign = new Set(signs.map(([x, y]) => `${x},${y}`));
  for (let y = -B; y < h + B; y++)
    for (let x = -B; x < w + B; x++) {
      const r = ringOf(sk, x, y);
      if (!r || road.has(`${x},${y}`)) continue;
      const [cx, cy] = isoXY(x, y);
      if (sign.has(`${x},${y}`)) {
        const def = OBJECTS['signpost'];
        push(x, y, 2, `s${x},${y}`, <Img id="prop-signpost" cx={cx} cy={cy} spot={def ? Object.values(def.faces)[0]! : CELL} dusk={paint.dusk} />);
        continue;
      }
      const base = r >= B - 1 ? 0.9 : 0.3 + (0.6 * (r - 1)) / Math.max(1, B - 2);
      if (hash01(x, y) >= base + (noise(x, y) - 0.5) * 0.7) continue;
      const id = SCENERY.find(([cut]) => hash01(x * 7 - 3, y * 11 + 5) < cut)?.[1];
      if (!id) continue;
      const def = OBJECTS[id.slice('prop-'.length)];
      const f = def ? Object.values(def.faces)[0]! : CELL;
      push(x, y, 2, `s${x},${y}`, <Img id={id} cx={cx} cy={cy} spot={f} dim={ringDim(r, x, y, B)} dusk={paint.dusk} />);
    }
  return out.sort((a, b) => a.d - b.d || a.x - b.x || a.layer - b.layer);
}

/** 地形里有小镇图的（路灯）：在分层地图上当物件画（`prop-<地形 id>`）。 */
export const terrainProp = (id: string | undefined) => !!id && !!OBJECTS[id];
/** 物件清单加上当物件画的地形。 */
function objectsOf(sk: SkirmishView): NonNullable<SkirmishView['objects']> {
  const extra = (sk.terrain ?? []).flatMap((id, c) => (terrainProp(id) ? [{ id, name: '', at: [c % sk.w, Math.floor(c / sk.w)] as [number, number], size: [1, 1] as [number, number] }] : []));
  return [...(sk.objects ?? []), ...extra];
}

type Face = { img: string; size_cells?: number[]; origin?: number[]; slices?: [number, number, [number, number]][] } & Spot;
type Placed = { img: string; cx: number; cy: number; spot: Spot; at: [number, number]; x: number; y: number; light?: string; slices?: Face['slices']; top?: boolean };
/** 镇上摆的物件按画面摆好：按占几格挑摆法，图的锚点对着 at + origin（单位格），按靠前那格排。 */
function placed(sk: SkirmishView): Placed[] {
  const out: Placed[] = [];
  for (const o of objectsOf(sk)) {
    const def = OBJECTS[o.id] as unknown as { hug: boolean; light?: string; layer?: string; faces: Record<string, Face> } | undefined;
    if (!def) continue;
    const size = o.size ?? [1, 1];
    const faces = Object.entries(def.faces);
    const fit = faces.find(([, f]) => f.size_cells?.[0] === size[0] && f.size_cells?.[1] === size[1]);
    const face = (o.face && def.faces[o.face]) || (fit && size.join() !== '1,1' ? fit[1] : undefined) || def.faces[def.hug ? 'n' : 'x'] || faces[0]![1];
    const [ox, oy] = face.origin ?? [0, 0];
    const off = o.off ?? [0, 0];
    const [bx, by] = isoXY(o.at[0] + ox!, o.at[1] + oy!);
    out.push({
      img: face.img,
      cx: bx + ((off[0] - off[1]) * SX) / 8,
      cy: by + ((off[0] + off[1]) * SY) / 8,
      spot: face,
      at: o.at,
      x: o.at[0] + size[0] - 1,
      y: o.at[1] + size[1] - 1,
      light: def.light,
      slices: face.slices,
      top: def.layer === 'top',
    });
  }
  return out;
}

const SHADOW = (catalog as unknown as { shadows?: { alpha: number; blend?: string } }).shadows;
/** 地上的影子（美术 #530）：物件同锚点、半透明，贴在地面之后、边和物件之前。 */
export function TownShadows({ sk }: { sk: SkirmishView }) {
  return (
    <g opacity={SHADOW?.alpha ?? 0.35} style={SHADOW?.blend ? { mixBlendMode: SHADOW.blend as React.CSSProperties['mixBlendMode'] } : undefined}>
      {placed(sk).map((p) => {
        const url = shadowUrls[`../assets/town-shadow/${p.img}.png`];
        return url ? <image key={`${p.x},${p.y}`} href={url} x={Math.round(p.cx - p.spot.anchor[0]!)} y={Math.round(p.cy - p.spot.anchor[1]!)} width={p.spot.size[0]} height={p.spot.size[1]} /> : null;
      })}
    </g>
  );
}

type LightDefs = { pool: Record<string, { img: string } & Spot>; window: Record<string, { img: string } & Spot>; door: Record<string, { img: string } & Spot> };
const LIGHTS = (catalog as unknown as { lights?: LightDefs }).lights;
const MOUNT_LIGHT = catalog.mounts as unknown as Record<string, { light?: string }>;
/** 光圈照到几格（曼哈顿）：小的只照自己那格。 */
const REACH: Record<string, number> = { s: 0, m: 1, l: 2 };

/** 傍晚和夜里的光：发光的物件、挂件贴光圈，亮窗贴窗光；`lit` 是光圈照到的格（这些格的东西照旧用白天的图）。 */
export function townLights(sk: SkirmishView, home?: Set<number>): { node: ReactNode; lit: Set<string> } {
  const lit = new Set<string>();
  const pools: { x: number; y: number; size: string; cx: number; cy: number }[] = [];
  for (const p of placed(sk)) if (p.light) pools.push({ x: p.x, y: p.y, size: p.light, cx: p.cx, cy: p.cy });
  for (const m of sk.mounts ?? []) {
    const size = MOUNT_LIGHT[m.id]?.light;
    if (!size) continue;
    const [x, y] = m.side === 'n' ? [m.at[0], m.at[1]] : [m.at[0], m.at[1]];
    const [cx, cy] = isoXY(x, y);
    pools.push({ x, y, size, cx, cy });
  }
  for (const l of sk.lights ?? []) {
    const [cx, cy] = isoXY(l.at[0], l.at[1]);
    pools.push({ x: l.at[0], y: l.at[1], size: l.size, cx, cy });
  }
  for (const p of pools) {
    const r = REACH[p.size] ?? 0;
    for (let dy = -r; dy <= r; dy++) for (let dx = -r; dx <= r; dx++) if (Math.abs(dx) + Math.abs(dy) <= r) lit.add(`${p.x + dx},${p.y + dy}`);
  }
  if (!LIGHTS) return { node: null, lit };
  const imgs: ReactNode[] = [];
  const put = (key: string, d: ({ img: string } & Spot) | undefined, cx: number, cy: number) => {
    const url = d && art(d.img);
    if (url) imgs.push(<image key={key} href={url} x={Math.round(cx - d.anchor[0]!)} y={Math.round(cy - d.anchor[1]!)} width={d.size[0]} height={d.size[1]} />);
  };
  pools.forEach((p, i) => put('p' + i, LIGHTS.pool[p.size], p.cx, p.cy));
  for (const e of sk.edges ?? []) {
    if (e.kind !== 'win' && e.kind !== 'flower') continue;
    // 窗只在屋里有人时亮：这条边两边哪格是屋里就看哪间
    if (home) {
      const [x, y] = e.at;
      const [ix, iy] = e.side === 'n' ? [x, y - 1] : [x - 1, y];
      const r = (cx: number, cy: number) => (cx >= 0 && cy >= 0 && cx < sk.w && cy < sk.h ? (sk.room?.[cy * sk.w + cx] ?? 0) : 0);
      const room = r(x, y) || r(ix, iy);
      if (!room || !home.has(room)) continue;
    }
    const [cx, cy] = isoXY(e.at[0], e.at[1]);
    put(`w${e.at[0]},${e.at[1]},${e.side}`, LIGHTS.window[e.side], cx, cy);
  }
  return {
    node: (
      <g className="sk-light" opacity={0.4} style={{ mixBlendMode: 'plus-lighter' }} pointerEvents="none">
        {imgs}
      </g>
    ),
    lit,
  };
}

/** 物件那一趟之后整层画的（跨街彩旗，素材目录 `layer: top`）。 */
export function TownTop({ sk, paint = DAY }: { sk: SkirmishView; paint?: Paint }) {
  return (
    <g pointerEvents="none">
      {placed(sk)
        .filter((p) => p.top)
        .map((p) => (
          <Img key={`${p.at[0]},${p.at[1]}`} id={p.img} cx={p.cx} cy={p.cy} spot={p.spot} dusk={duskAt(paint, p.x, p.y)} />
        ))}
    </g>
  );
}

type Overlay = { nine?: Record<string, string>; one?: string };
const OVERLAYS = (catalog as unknown as { overlays?: Record<string, Overlay> }).overlays ?? {};
const SCATTER = (catalog as unknown as { scatter?: Record<string, { per_cell: number; pick: string[] }> }).scatter ?? {};
/** 草地散布的密度上限（评审 #554：草地太花，降到半格一件）。 */
const SCATTER_GRASS = 0.5;
const DECO = (catalog as unknown as { deco?: Record<string, { variants: string[] }> }).deco ?? {};

/**
 * 铺面和散布小物（美术 #531）：地毯按九宫格拼、门垫单张；屋外地面按 (seed, x, y) 散列撒小物
 * （有物件、clear 里的格不撒），加手摆的。画在地面和毛边之后、影子和光之前。
 */
export function TownGround({ sk, paint = DAY }: { sk: SkirmishView; paint?: Paint }) {
  const out: ReactNode[] = [];
  for (const o of sk.overlays ?? []) {
    const def = OVERLAYS[o.id];
    if (!def) continue;
    if (o.at && def.one) {
      const [cx, cy] = isoXY(o.at[0], o.at[1]);
      out.push(<Img key={`m${o.at}`} id={def.one} cx={cx} cy={cy} dusk={duskAt(paint, o.at[0], o.at[1])} />);
    }
    if (o.rect && def.nine) {
      const [x0, y0, w, h] = o.rect;
      for (let y = y0; y < y0 + h; y++)
        for (let x = x0; x < x0 + w; x++) {
          const v = y === y0 ? 'n' : y === y0 + h - 1 ? 's' : '';
          const u = x === x0 ? 'w' : x === x0 + w - 1 ? 'e' : '';
          const piece = def.nine[v + u] ?? def.nine[v] ?? def.nine[u] ?? def.nine.c;
          const [cx, cy] = isoXY(x, y);
          if (piece) out.push(<Img key={`r${x},${y}`} id={piece} cx={cx} cy={cy} dusk={duskAt(paint, x, y)} />);
        }
    }
  }
  // 墙根暗影（美术 #552）：每条墙、门、窗边半透明贴一层，在铺面之后、散布小物之前
  if (AO) {
    for (const e of sk.edges ?? []) {
      const a = AO[e.side];
      if (!a) continue;
      const [cx, cy] = isoXY(e.at[0], e.at[1]);
      const url = art(a.img);
      if (url)
        out.push(
          <image key={`ao${e.at}${e.side}`} href={url} x={Math.round(cx - a.anchor[0]!)} y={Math.round(cy - a.anchor[1]!)} width={a.size[0]} height={a.size[1]} opacity={AO.alpha} />,
        );
    }
  }
  const sc = sk.scatter;
  if (sc) {
    const taken = new Set(placed(sk).flatMap((p) => [`${p.at[0]},${p.at[1]}`, `${p.x},${p.y}`]));
    for (const c of sc.clear ?? []) taken.add(`${c[0]},${c[1]}`);
    for (const e of sk.entrances) taken.add(`${e.cell % sk.w},${Math.floor(e.cell / sk.w)}`);
    const put = (key: string, id: string, x: number, y: number, off: number[]) => {
      const [cx, cy] = isoXY(x, y);
      out.push(<Img key={key} id={id} cx={cx + ((off[0]! - off[1]!) * SX) / 8} cy={cy + ((off[0]! + off[1]!) * SY) / 8} dusk={duskAt(paint, x, y)} />);
    };
    // 按片撒（#554）：低频噪声定哪里成片、哪里空着；草地整体稀一些；相邻两格（左、上）不撒同一种
    const kinds = new Map<string, string>();
    if (sc.auto)
      for (let y = 0; y < sk.h; y++)
        for (let x = 0; x < sk.w; x++) {
          const c = y * sk.w + x;
          if (sk.room?.[c] || taken.has(`${x},${y}`)) continue;
          const fl = sk.floor?.[c] ?? '';
          const def = SCATTER[fl];
          if (!def) continue;
          const patch = Math.max(0, Math.min(1, (noise(x + sc.seed, y - sc.seed, 4) - 0.3) / 0.4));
          const per = Math.min(def.per_cell, fl === 'floor-grass' ? SCATTER_GRASS : 1) * patch * 1.6;
          if (hash01(x * 31 + sc.seed, y * 17 - sc.seed) >= per) continue;
          const n = hash01(x + sc.seed * 3, y * 7) < 0.3 ? 2 : 1;
          const near = new Set([kinds.get(`${x - 1},${y}`), kinds.get(`${x},${y - 1}`)]);
          for (let k = 0; k < n; k++) {
            const h = (i: number) => hash01(x * 13 + k * 101 + i * 7 + sc.seed, y * 29 + i);
            const at = Math.floor(h(1) * def.pick.length);
            let kind = def.pick[at]!;
            for (let j = 1; j < def.pick.length && near.has(kind); j++) kind = def.pick[(at + j) % def.pick.length]!;
            if (near.has(kind)) continue;
            if (!k) kinds.set(`${x},${y}`, kind);
            near.add(kind);
            const vs = DECO[kind]?.variants ?? [];
            const id = vs[Math.floor(h(2) * vs.length)];
            if (id) put(`d${x},${y},${k}`, id, x, y, [Math.round(h(3) * 6 - 3), Math.round(h(4) * 6 - 3)]);
          }
        }
    for (const it of sc.items ?? []) put(`i${it.at}`, it.id, it.at[0], it.at[1], it.off ?? [0, 0]);
  }
  return <g pointerEvents="none">{out}</g>;
}

/** 镇民小人（`fig-town-*`，30×40，脚踩格心）的配方 id；没有这张配方就是 undefined。 */
export const townFigure = (who?: string) => {
  const id = who && `fig-town-${who.replaceAll('_', '-')}`;
  return id && recipes[id] ? id : undefined;
};
/** 镇民的四个朝向（美术 #499）：脸朝 +y、+x、-y、-x 时配方的 yaw。 */
const FACING_YAW: Record<Facing, number> = { '+y': 22, '+x': -22, '-y': 202, '-x': 158 };
export type Facing = '+y' | '+x' | '-y' | '-x';
/** 从一格走到另一格，脸朝哪边（横竖走得多的那一边）。 */
export function facingOf(dx: number, dy: number): Facing | undefined {
  if (!dx && !dy) return undefined;
  return Math.abs(dx) >= Math.abs(dy) ? (dx > 0 ? '+x' : '-x') : dy > 0 ? '+y' : '-y';
}
/** 镇民小人：脚下一块影子，人站在格心，脸朝 `facing`（默认 +y，配方本身的朝向）。算好之前先画 `fallback`；
 *  换朝向时那张还没算好就先留着上一张。 */
export function TownFigure({ id, fallback, facing = '+y' }: { id: string; fallback: ReactNode; facing?: Facing }) {
  const want = useFigure(facing === '+y' ? id : `${id}#${FACING_YAW[facing]}`);
  const last = useRef<string | undefined>(undefined);
  if (want) last.current = want;
  const url = want ?? last.current;
  if (!url) return <>{fallback}</>;
  return (
    <>
      <ellipse className="sk-foot" cx={0} cy={1} rx={8} ry={3.5} />
      <image href={url} x={-15} y={-37} width={30} height={40} />
    </>
  );
}
