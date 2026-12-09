// 小镇的地面和物件画进画布（#589）。整张小镇原来是一张几千个元素的 svg，任何一张图换帧都会让整张重算
// 样式、重画，缩放也要整张重画。现在不动的东西（外圈、地板、毛边、铺面、影子、光、墙、柱、挂件、家具、树）
// 按 1 倍像素画进一张画布，存着反复用：缩放只是 CSS 拉伸（像素图、档位是整数倍，pixelated 不糊）；
// 钟换帧时只重画换了帧的那几块。人、挡在人前面的东西、选中框、路线留在上面的 svg。
//
// 画什么还是 townLayers 的那些 React 元素：这里把元素树摊平成一张图片单子（只认 g 和 image），
// 不另写一套画法。
import { Fragment, isValidElement, useEffect, useMemo, useRef, type ReactNode } from 'react';
import { onTownTick, VOID_STEPS } from './townLayers';

/** 一张图：两帧的东西带 `frames`（按钟换），烟带四帧。`dim` 往底色混的份量（外圈）。 */
type Sprite = { kind: 'img'; frames: string[]; x: number; y: number; w: number; h: number; alpha: number; dim: number; anim?: { word: (k: number) => string; n: number }; clip?: Box };
type Box = [number, number, number, number];
/** 一组半透明或换叠法的（影子 multiply、光 plus-lighter）：整组先画好再一次叠上去，和 svg 的组一样。 */
type Layer = { kind: 'layer'; sprites: Sprite[]; alpha: number; blend: GlobalCompositeOperation; box: Box };
type Cmd = Sprite | Layer;

const BLEND: Record<string, GlobalCompositeOperation> = { multiply: 'multiply', 'plus-lighter': 'lighter', screen: 'screen', normal: 'source-over' };
const VOID_RGB = [0x24, 0x16, 0x1e];
/** 往底色混到这么深就不动了（外圈靠里一两圈照样动）。 */
const STILL_DIM = 0.35;

type Props = { viewBox?: string; className?: string; style?: { filter?: string; mixBlendMode?: string; opacity?: number }; opacity?: number | string; children?: ReactNode; href?: string; x?: number; y?: number; width?: number; height?: number };

/** 把 townLayers 画出来的元素树摊平成单子（函数组件直接调用：这些组件都不用 hook）。 */
export function flatten(node: ReactNode): Cmd[] {
  const out: Cmd[] = [];
  type At = { ox: number; oy: number; clip?: Box };
  const walk = (n: ReactNode, alpha: number, into: Sprite[] | Cmd[], smoke: boolean, at: At = { ox: 0, oy: 0 }) => {
    if (n == null || typeof n === 'boolean' || typeof n === 'string' || typeof n === 'number') return;
    if (Array.isArray(n)) {
      for (const c of n) walk(c, alpha, into, smoke, at);
      return;
    }
    if (!isValidElement(n)) return;
    const p = n.props as Props;
    if (n.type === Fragment) return walk(p.children, alpha, into, smoke, at);
    if (typeof n.type === 'function') return walk((n.type as (p: unknown) => ReactNode)(p), alpha, into, smoke, at);
    if (n.type === 'svg') {
      // 大件切成的竖条：嵌一层 svg，按它的框剪、按 viewBox 挪（不缩放）
      const [vx, vy] = (p.viewBox ?? '0 0').split(' ').map(Number) as [number, number];
      const [x, y] = [Number(p.x ?? 0) + at.ox, Number(p.y ?? 0) + at.oy];
      const box: Box = [x, y, x + Number(p.width ?? 0), y + Number(p.height ?? 0)];
      const clip: Box = at.clip ? [Math.max(box[0], at.clip[0]), Math.max(box[1], at.clip[1]), Math.min(box[2], at.clip[2]), Math.min(box[3], at.clip[3])] : box;
      return walk(p.children, alpha, into, smoke, { ox: x - vx, oy: y - vy, clip });
    }
    if (n.type === 'g') {
      const a = Number(p.opacity ?? p.style?.opacity ?? 1);
      const blend = p.style?.mixBlendMode;
      const isSmoke = smoke || (p.className ?? '').split(' ').includes('sk-smoke');
      if ((a < 1 || (blend && blend !== 'normal')) && into === out) {
        const sprites: Sprite[] = [];
        walk(p.children, 1, sprites, isSmoke, at);
        if (!sprites.length) return;
        const box: Layer['box'] = [Infinity, Infinity, -Infinity, -Infinity];
        for (const s of sprites) {
          const b = boxOf(s);
          box[0] = Math.min(box[0], b[0]);
          box[1] = Math.min(box[1], b[1]);
          box[2] = Math.max(box[2], b[2]);
          box[3] = Math.max(box[3], b[3]);
        }
        out.push({ kind: 'layer', sprites, alpha: alpha * a, blend: BLEND[blend ?? 'normal'] ?? 'source-over', box });
        return;
      }
      if (isSmoke && !smoke) {
        // 烟：一组几帧叠在同一处，合成一张会换帧的图
        const frames: Sprite[] = [];
        walk(p.children, alpha * a, frames, true, at);
        const f = frames[0];
        if (f) into.push({ ...f, frames: frames.map((s) => s.frames[0]!), anim: { word: (k) => `smoke-${k}`, n: frames.length } } as Sprite);
        return;
      }
      return walk(p.children, alpha * a, into, smoke, at);
    }
    if (n.type === 'image' && p.href) {
      const cls = (p.className ?? '').split(' ');
      const dimM = /sk-void-(\d+)/.exec(p.style?.filter ?? '');
      const s: Sprite = {
        kind: 'img',
        frames: [p.href],
        x: Number(p.x ?? 0) + at.ox,
        y: Number(p.y ?? 0) + at.oy,
        w: Number(p.width ?? 0),
        h: Number(p.height ?? 0),
        alpha: alpha * Number(p.opacity ?? 1),
        dim: dimM ? Number(dimM[1]) / VOID_STEPS : 0,
        ...(at.clip ? { clip: at.clip } : null),
      };
      const q = cls.find((c) => /^q\d+-\d+$/.test(c));
      if (cls.includes('sk-f2') && q) {
        // 两帧的第二帧：并到前面那张第一帧上
        const prev = into[into.length - 1] as Sprite | undefined;
        if (prev && prev.kind === 'img' && prev.x === s.x && prev.y === s.y && prev.frames.length === 1) {
          // 外圈往里混得深的（远处只看不进的树墙）不摇：一摇就要重画一大片叠着的树，看不出来却最费
          if (prev.dim >= STILL_DIM) return;
          prev.frames.push(p.href);
          const word = 'f' + q.slice(1);
          prev.anim = { word: (k) => (k ? word : ''), n: 2 };
        }
        return;
      }
      into.push(s);
    }
  };
  walk(node, 1, out, false);
  return out;
}

// 图：解码一次，全局存着；往底色混的版本按 (图, 份量) 存一张
const bitmaps = new Map<string, HTMLImageElement | null>();
const loading = new Map<string, Promise<void>>();
function load(href: string): Promise<void> {
  let p = loading.get(href);
  if (!p) {
    const im = new Image();
    im.src = href;
    p = im.decode().then(
      () => void bitmaps.set(href, im),
      () => void bitmaps.set(href, null),
    );
    loading.set(href, p);
  }
  return p;
}
const tinted = new Map<string, HTMLCanvasElement>();
function source(href: string, dim: number): CanvasImageSource | null {
  const im = bitmaps.get(href);
  if (!im) return null;
  if (!dim) return im;
  const key = `${dim}|${href}`;
  let c = tinted.get(key);
  if (!c) {
    c = document.createElement('canvas');
    c.width = im.naturalWidth;
    c.height = im.naturalHeight;
    const g = c.getContext('2d')!;
    g.drawImage(im, 0, 0);
    // 和 svg 里的 feColorMatrix 一样：颜色 × (1 − k) + 底色 × k，透明度不变
    g.globalCompositeOperation = 'source-atop';
    g.fillStyle = `rgba(${VOID_RGB.join(',')},${dim})`;
    g.fillRect(0, 0, c.width, c.height);
    tinted.set(key, c);
  }
  return c;
}

function boxOf(c: Cmd): Box {
  if (c.kind === 'layer') return c.box;
  const b: Box = [c.x, c.y, c.x + c.w, c.y + c.h];
  return c.clip ? [Math.max(b[0], c.clip[0]), Math.max(b[1], c.clip[1]), Math.min(b[2], c.clip[2]), Math.min(b[3], c.clip[3])] : b;
}
const hits = (a: number[], b: number[]) => a[0]! < b[2]! && a[2]! > b[0]! && a[1]! < b[3]! && a[3]! > b[1]!;
const GRID = 128;

/** 一张画布的画法：单子、按 128 像素一格的索引、各组先画好的图、每张会动的图现在是第几帧。 */
class Painter {
  cmds: Cmd[] = [];
  grid = new Map<string, number[]>();
  layers = new Map<Layer, HTMLCanvasElement>();
  frame = new Map<Sprite, number>();
  words = new Set<string>();
  constructor(
    readonly canvas: HTMLCanvasElement,
    readonly vb: { x: number; y: number; w: number; h: number },
  ) {}
  set(cmds: Cmd[]) {
    this.cmds = cmds;
    this.grid.clear();
    this.layers.clear();
    this.frame.clear();
    cmds.forEach((c, i) => {
      const b = boxOf(c);
      for (let gy = Math.floor(b[1] / GRID); gy <= Math.floor((b[3] - 1) / GRID); gy++)
        for (let gx = Math.floor(b[0] / GRID); gx <= Math.floor((b[2] - 1) / GRID); gx++) {
          const k = `${gx},${gy}`;
          const l = this.grid.get(k);
          if (l) l.push(i);
          else this.grid.set(k, [i]);
        }
    });
    this.full();
  }
  frameOf(s: Sprite): number {
    if (!s.anim) return 0;
    for (let k = s.anim.n - 1; k > 0; k--) if (this.words.has(s.anim.word(k))) return k;
    return 0;
  }
  layer(l: Layer): HTMLCanvasElement {
    let c = this.layers.get(l);
    if (!c) {
      c = document.createElement('canvas');
      c.width = Math.max(1, l.box[2] - l.box[0]);
      c.height = Math.max(1, l.box[3] - l.box[1]);
      const g = c.getContext('2d')!;
      g.imageSmoothingEnabled = false;
      g.translate(-l.box[0], -l.box[1]);
      for (const s of l.sprites) this.sprite(g, s);
      this.layers.set(l, c);
    }
    return c;
  }
  sprite(g: CanvasRenderingContext2D, s: Sprite) {
    const k = this.frameOf(s);
    this.frame.set(s, k);
    const src = source(s.frames[k] ?? s.frames[0]!, s.dim);
    if (!src) return;
    g.globalAlpha = s.alpha;
    if (s.clip) {
      g.save();
      g.beginPath();
      g.rect(s.clip[0], s.clip[1], s.clip[2] - s.clip[0], s.clip[3] - s.clip[1]);
      g.clip();
      g.drawImage(src, s.x, s.y, s.w, s.h);
      g.restore();
    } else g.drawImage(src, s.x, s.y, s.w, s.h);
    g.globalAlpha = 1;
  }
  draw(g: CanvasRenderingContext2D, c: Cmd) {
    if (c.kind === 'img') return this.sprite(g, c);
    g.globalAlpha = c.alpha;
    g.globalCompositeOperation = c.blend;
    g.drawImage(this.layer(c), c.box[0], c.box[1]);
    g.globalAlpha = 1;
    g.globalCompositeOperation = 'source-over';
  }
  ctx(): CanvasRenderingContext2D {
    const g = this.canvas.getContext('2d')!;
    g.imageSmoothingEnabled = false;
    g.setTransform(1, 0, 0, 1, -this.vb.x, -this.vb.y);
    return g;
  }
  full() {
    const g = this.ctx();
    g.clearRect(this.vb.x, this.vb.y, this.vb.w, this.vb.h);
    for (const c of this.cmds) this.draw(g, c);
  }
  /** 钟走了一格：换了帧的图那几块重画（剪到那块，里面所有东西按原来的先后再画一遍）。 */
  tick(words: string) {
    this.words = new Set(words.split(' ').filter(Boolean));
    const dirty: Box[] = [];
    for (const c of this.cmds) if (c.kind === 'img' && c.anim && this.frame.get(c) !== this.frameOf(c)) dirty.push(boxOf(c));
    if (!dirty.length) return;
    const g = this.ctx();
    for (const r of dirty) {
      const idx = new Set<number>();
      for (let gy = Math.floor(r[1] / GRID); gy <= Math.floor((r[3] - 1) / GRID); gy++)
        for (let gx = Math.floor(r[0] / GRID); gx <= Math.floor((r[2] - 1) / GRID); gx++) for (const i of this.grid.get(`${gx},${gy}`) ?? []) idx.add(i);
      g.save();
      g.beginPath();
      g.rect(r[0], r[1], r[2] - r[0], r[3] - r[1]);
      g.clip();
      g.clearRect(r[0], r[1], r[2] - r[0], r[3] - r[1]);
      for (const i of [...idx].sort((a, b) => a - b)) {
        const c = this.cmds[i]!;
        if (hits(boxOf(c), r)) this.draw(g, c);
      }
      g.restore();
    }
  }
}

/** 同一张单子就不重画：比每张图的位置、帧和叠法。 */
function same(a: Cmd[], b: Cmd[]): boolean {
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) {
    const [x, y] = [a[i]!, b[i]!];
    if (x.kind !== y.kind) return false;
    if (x.kind === 'layer' && y.kind === 'layer') {
      if (x.alpha !== y.alpha || x.blend !== y.blend || !same(x.sprites, y.sprites)) return false;
    } else if (x.kind === 'img' && y.kind === 'img') {
      if (String(x.clip) !== String(y.clip) || x.x !== y.x || x.y !== y.y || x.w !== y.w || x.h !== y.h || x.alpha !== y.alpha || x.dim !== y.dim || x.frames.join() !== y.frames.join()) return false;
    }
  }
  return true;
}

/**
 * 一张画布，按 1 倍像素画 `node`（townLayers 的元素），铺满父元素（CSS 拉伸）。图都解码好以后再画一遍。
 */
export function TownCanvas({ node, vb, className }: { node: ReactNode; vb: { x: number; y: number; w: number; h: number }; className?: string }) {
  const ref = useRef<HTMLCanvasElement>(null);
  const painter = useRef<Painter | null>(null);
  const cmds = useMemo(() => flatten(node), [node]);
  const vbKey = `${vb.x},${vb.y},${vb.w},${vb.h}`;
  useEffect(() => {
    const c = ref.current;
    if (!c) return;
    painter.current = new Painter(c, vb);
    return onTownTick((w) => painter.current?.tick(w));
  }, [vbKey]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => {
    const p = painter.current;
    if (!p || p.cmds === cmds || (p.cmds.length && same(p.cmds, cmds))) return;
    const hrefs = new Set<string>();
    const add = (s: Sprite) => s.frames.forEach((f) => hrefs.add(f));
    for (const c of cmds) (c.kind === 'img' ? add(c) : c.sprites.forEach(add));
    const missing = [...hrefs].filter((h) => !bitmaps.has(h));
    p.set(cmds);
    if (!missing.length) return;
    // 图解码好了再整张画一遍（这期间又换了单子也一样：画的是那时的单子）
    void Promise.all(missing.map(load)).then(() => {
      if (painter.current !== p) return;
      p.layers.clear();
      p.full();
    });
  }, [cmds, vbKey]);
  return <canvas ref={ref} className={'sk-canvas' + (className ? ' ' + className : '')} width={vb.w} height={vb.h} aria-hidden />;
}
