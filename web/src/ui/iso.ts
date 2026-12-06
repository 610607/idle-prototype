// The board's isometric geometry and its pixel sprites (docs/design-v2-ui.md §七).
//
// A tile is a 2:1 diamond, 64 map pixels wide and 32 high, on a stone slab with sides (the art
// branch's `art/out/terrain` slabs). Map pixels are the board's unit: the SVG's viewBox counts
// them, and the zoom is a whole number of device pixels per map pixel, so every sprite lands on
// the device grid. Sprites are PNGs in `assets/board/`, named by the icon id the content gives
// (a facility's `icon`, an enemy's `icon`); squad and enemy pieces are rendered from their recipes
// (`art/recipes/board-busts.json`, web/src/art/) and join the same table; variants (a district's paint, an old plot's footprint,
// the overlays) are cut from them once on a canvas and kept as data URLs.
import { useEffect, useState } from 'react';
import { xy } from '../board';
import { figure } from '../art/figures';
import { bustIds } from '../art/data';

/** Half a tile: x and y steps between neighbours. */
export const SX = 32;
export const SY = 16;
/** Where a slab image sits against its tile's centre (its top diamond is 64×32 from (5,15)). */
const SLAB_DX = 37;
const SLAB_DY = 31;
/** How far the unknown sinks under the known ground, so what is known reads as an island. */
export const FOG_SINK = 4;

/** The centre of a tile's top face, in map pixels. */
export function iso(i: number): [number, number] {
  const [x, y] = xy(i);
  return [(x - y) * SX, (x + y) * SY];
}

/** Whether map point (mx, my) is on the diamond centred at (cx, cy). */
export function onDiamond(mx: number, my: number, cx: number, cy: number): boolean {
  return Math.abs(mx - cx) + 2 * Math.abs(my - cy) <= SX;
}

// ---------------------------------------------------------------- art

const urls = import.meta.glob('../assets/board/*.png', { eager: true, query: '?url', import: 'default' }) as Record<string, string>;
const seals = import.meta.glob('../../../art/out/terrain/tok-*.png', { eager: true, query: '?url', import: 'default' }) as Record<string, string>;
const art = new Map<string, string>();
for (const [path, url] of Object.entries({ ...urls, ...seals })) art.set(path.split('/').pop()!.replace(/\.png$/, ''), url);

const images = new Map<string, HTMLImageElement>();
let loaded = false;
const waiting = new Set<() => void>();
function loadAll() {
  if (typeof Image === 'undefined' || images.size) return;
  // 小队和敌人的棋子图按配方现算（web/src/art/），算好的地址和贴图一样放进来；算完、载完才算“图齐了”。
  let left = art.size + bustIds.length;
  const done = () => {
    left--;
    if (left === 0) {
      loaded = true;
      for (const f of waiting) f();
      waiting.clear();
    }
  };
  const load = (id: string, url: string) => {
    const img = new Image();
    img.onload = img.onerror = done;
    img.src = url;
    images.set(id, img);
  };
  for (const [id, url] of art) load(id, url);
  for (const id of bustIds) {
    Promise.resolve(figure(id))
      .then((url) => {
        if (!url) return done();
        art.set(id, url);
        load(id, url);
      })
      .catch((e) => {
        console.error(`figure ${id} failed:`, e);
        done();
      });
  }
}
loadAll();

/** Re-renders once the board's art has loaded (the variants need the pixels). */
export function useArt(): boolean {
  const [, bump] = useState(0);
  useEffect(() => {
    if (loaded) return;
    const f = () => bump((n) => n + 1);
    waiting.add(f);
    return () => {
      waiting.delete(f);
    };
  }, []);
  return loaded;
}

/** The art for an icon id (a building, an enemy), if there is any yet. */
export function artFor(id: string): { url: string; w: number; h: number } | null {
  const url = art.get(id);
  const img = images.get(id);
  if (!url || !img || !img.naturalWidth) return null;
  return { url, w: img.naturalWidth, h: img.naturalHeight };
}

// ---------------------------------------------------------------- colours

const cssCache = new Map<string, [number, number, number]>();
/** A colour from style.css (`--hazard`, `--map-ground`) or a `#rrggbb` hex string as RGB. */
export function cssRgb(name: string): [number, number, number] {
  const hit = cssCache.get(name);
  if (hit) return hit;
  const raw = /^#[0-9a-f]{6}$/i.test(name)
    ? name
    : typeof document !== 'undefined'
      ? getComputedStyle(document.documentElement).getPropertyValue(name).trim()
      : '';
  const m = /^#([0-9a-f]{6})$/i.exec(raw);
  const rgb: [number, number, number] = m ? [parseInt(m[1]!.slice(0, 2), 16), parseInt(m[1]!.slice(2, 4), 16), parseInt(m[1]!.slice(4, 6), 16)] : [128, 128, 128];
  if (raw) cssCache.set(name, rgb);
  return rgb;
}

const toHex = (r: number, g: number, b: number) =>
  '#' + [r, g, b].map((v) => Math.max(0, Math.min(255, Math.round(v))).toString(16).padStart(2, '0')).join('');

/** Scale a colour's brightness (`factor < 1` darker, `> 1` brighter) as `#rrggbb`. */
export function shadeHex(color: string, factor: number): string {
  const [r, g, b] = cssRgb(color);
  return toHex(r * factor, g * factor, b * factor);
}

/** Blend colour `a` toward `b` by `t` (`0..1`) as `#rrggbb`. */
export function mixHex(a: string, b: string, t: number): string {
  const [ar, ag, ab] = cssRgb(a);
  const [br, bg, bb] = cssRgb(b);
  return toHex(ar + (br - ar) * t, ag + (bg - ag) * t, ab + (bb - ab) * t);
}

// ---------------------------------------------------------------- variants

const variants = new Map<string, string>();
function canvas(w: number, h: number): [HTMLCanvasElement, CanvasRenderingContext2D] | null {
  if (typeof document === 'undefined') return null;
  const c = document.createElement('canvas');
  c.width = w;
  c.height = h;
  const g = c.getContext('2d');
  if (!g) return null;
  g.imageSmoothingEnabled = false;
  return [c, g];
}

export interface SlabLook {
  /** Base art: `slab-wild` (city ground), `slab-rift`, `slab-fog` (rubble). */
  base: string;
  /** Paint on the top face (a style.css colour or `#rrggbb`), and how strongly it shows (0–1). */
  paint?: string;
  strength?: number;
  /** Everything darkened to this share of its light (the unknown). */
  dim?: number;
  /** Ours: a brass rim along the back edges. */
  rim?: boolean;
  /** An old plot's footprint traced on the ground; `lit` when the building on it matches. */
  former?: boolean;
  lit?: boolean;
}

/** A slab image with its paint, as a URL, and where it sits against its tile's centre. */
export function slab(look: SlabLook): { url: string; dx: number; dy: number; w: number; h: number } | null {
  const img = images.get(look.base);
  if (!img || !img.naturalWidth) return null;
  const [w, h] = [img.naturalWidth, img.naturalHeight];
  const placement = { dx: -SLAB_DX, dy: -SLAB_DY, w, h };
  if (!look.paint && !look.rim && !look.former && look.dim === undefined) return { url: img.src, ...placement };
  const key = JSON.stringify(look);
  let url = variants.get(key);
  if (!url) {
    const cv = canvas(w, h);
    if (!cv) return null;
    const [c, g] = cv;
    g.drawImage(img, 0, 0);
    const d = g.getImageData(0, 0, w, h);
    const px = d.data;
    const paint = look.paint ? cssRgb(look.paint) : null;
    const s = look.strength ?? 1;
    const rim = cssRgb(look.lit ? '--hazard-lit' : '--hazard');
    const ghost = cssRgb(look.lit ? '--hazard' : '--ink-3');
    for (let y = 0; y < h; y++)
      for (let x = 0; x < w; x++) {
        const k = (y * w + x) * 4;
        if (!px[k + 3]) continue;
        let [r, gg, b] = [px[k]!, px[k + 1]!, px[k + 2]!];
        const lum = (r * 0.3 + gg * 0.59 + b * 0.11) / 255;
        // Inside the top diamond (in steps of the 2:1 grid), and how far from its edge.
        const [dx, dy] = [x + 0.5 - SLAB_DX, y + 0.5 - SLAB_DY];
        const edge = SX - (Math.abs(dx) + 2 * Math.abs(dy));
        const top = edge > 2.5 && lum > 0.25;
        if (top && paint) {
          // The paint takes the ground's light and shade (seams stay seams).
          const f = 0.35 + lum * 0.9;
          r = r + (paint[0] * f - r) * s;
          gg = gg + (paint[1] * f - gg) * s;
          b = b + (paint[2] * f - b) * s;
        }
        if (top && look.rim && dy < 0 && edge < 5) [r, gg, b] = rim;
        if (top && look.former) {
          // A footprint a little wider than a building, dashed, so it peeks out around one.
          const e2 = 22 - (Math.abs(dx) + 2 * Math.abs(dy));
          if (e2 >= 0 && e2 < 2 && ((x >> 1) + (y >> 1)) % 3 !== 0) [r, gg, b] = ghost;
        }
        if (look.dim !== undefined) [r, gg, b] = [r * look.dim, gg * look.dim, b * look.dim];
        px[k] = r;
        px[k + 1] = gg;
        px[k + 2] = b;
      }
    g.putImageData(d, 0, 0);
    url = c.toDataURL();
    variants.set(key, url);
  }
  return { url, ...placement };
}

export function slabHit(base: string, cx: number, cy: number, mx: number, my: number): boolean {
  const s = slab({ base });
  if (!s) return false;
  const x = mx - Math.round(cx + s.dx);
  const y = my - Math.round(cy + s.dy);
  return x >= 0 && x < s.w && y >= 0 && y < s.h && opaqueAt(s.url, x, y, s.w, s.h);
}

/** Which part of a diamond an overlay paints. */
export type DiamondCut =
  | { kind: 'fill' }
  | { kind: 'outline'; width: number; dash?: number }
  | { kind: 'hatch' }
  | { kind: 'stripe' }
  /** One edge (towards x+1 'se', y+1 'sw', x-1 'nw', y-1 'ne'), inside the tile. */
  | { kind: 'edge'; side: 'se' | 'sw' | 'nw' | 'ne' };

/** A 64×32 overlay in one colour on a tile's top face, drawn at (cx − 32, cy − 16). */
export function diamond(cut: DiamondCut, color: string): string | null {
  const key = JSON.stringify([cut, color]);
  const hit = variants.get(key);
  if (hit) return hit;
  const [w, h] = [SX * 2, SY * 2];
  const cv = canvas(w, h);
  if (!cv) return null;
  const [c, g] = cv;
  const [r, gg, b] = cssRgb(color);
  const d = g.createImageData(w, h);
  for (let y = 0; y < h; y++)
    for (let x = 0; x < w; x++) {
      const [dx, dy] = [x + 0.5 - SX, y + 0.5 - SY];
      const edge = SX - (Math.abs(dx) + 2 * Math.abs(dy));
      if (edge < 0) continue;
      let on = false;
      if (cut.kind === 'fill') on = true;
      else if (cut.kind === 'outline') on = edge < cut.width * 2 && (!cut.dash || Math.floor((x + (dy < 0 ? 0 : 3)) / cut.dash) % 2 === 0);
      else if (cut.kind === 'hatch') on = (x + 2 * y) % 8 < 3;
      else if (cut.kind === 'stripe') on = (x + 2 * y) % 8 < 2;
      else {
        const side = (dy < 0 ? 'n' : 's') + (dx < 0 ? 'w' : 'e');
        on = side === cut.side && edge >= 1 && edge < 5;
      }
      if (!on) continue;
      const k = (y * w + x) * 4;
      d.data[k] = r;
      d.data[k + 1] = gg;
      d.data[k + 2] = b;
      d.data[k + 3] = 255;
    }
  g.putImageData(d, 0, 0);
  const url = c.toDataURL();
  variants.set(key, url);
  return url;
}

/** A plain stone block for a building without art yet: lit top, two shaded sides, ink outline. */
export function stand(kind: 'block' | 'plinth'): { url: string; w: number; h: number } | null {
  const key = 'stand:' + kind;
  const [w, h] = kind === 'block' ? [22, 20] : [18, 12];
  let url = variants.get(key);
  if (!url) {
    const cv = canvas(w, h);
    if (!cv) return null;
    const [c, g] = cv;
    const [hw, hh] = kind === 'block' ? [10, 5] : [8, 4];
    const body = kind === 'block' ? 8 : 2;
    const top = kind === 'block' ? cssRgb('--steel-lt') : cssRgb('--map-token');
    const left = kind === 'block' ? cssRgb('--steel') : cssRgb('--rift-dk');
    const right = cssRgb('--map-barrier-lo');
    const ink = cssRgb('--hazard-ink');
    const d = g.createImageData(w, h);
    const put = (x: number, y: number, col: [number, number, number]) => {
      if (x < 0 || y < 0 || x >= w || y >= h) return;
      const k = (y * w + x) * 4;
      [d.data[k], d.data[k + 1], d.data[k + 2], d.data[k + 3]] = [...col, 255];
    };
    const cx = w / 2;
    for (let y = 0; y < h; y++)
      for (let x = 0; x < w; x++) {
        const dx = x + 0.5 - cx;
        // The top diamond at row hh+1, the body hanging under its two lower edges.
        const dyTop = y + 0.5 - (hh + 1);
        const eTop = hw - (Math.abs(dx) + 2 * Math.abs(dyTop));
        if (eTop >= 0) {
          put(x, y, eTop < 1.5 ? ink : top);
          continue;
        }
        // Under the lower edges of the top, down to the body's depth.
        const yEdge = hh + 1 + (hw - Math.abs(dx)) / 2;
        if (Math.abs(dx) <= hw && y + 0.5 > yEdge && y + 0.5 <= yEdge + body) {
          const outline = Math.abs(dx) > hw - 1.5 || y + 0.5 > yEdge + body - 1.5 || Math.abs(dx) < 0.6;
          put(x, y, outline ? ink : dx < 0 ? left : right);
        }
      }
    g.putImageData(d, 0, 0);
    url = c.toDataURL();
    variants.set(key, url);
  }
  return { url, w, h };
}

// ---------------------------------------------------------------- hit masks

/** How opaque a pixel has to be to take a tap (out of 255): the faint fringe of a sprite does not. */
const HIT_ALPHA = 40;
const masks = new Map<string, Uint8Array>();
const maskImages = new Map<string, HTMLImageElement>();
/** Whether the picture at `url` (drawn `w`×`h`) paints pixel (x, y). Until its pixels are known
 *  (still loading) nothing counts: the tap goes to the ground behind. */
export function opaqueAt(url: string, x: number, y: number, w: number, h: number): boolean {
  let m = masks.get(url);
  if (!m) {
    let img = maskImages.get(url);
    if (!img) {
      img = [...images.values()].find((i) => i.src === url || i.getAttribute('src') === url) ?? new Image();
      if (!img.src) img.src = url;
      maskImages.set(url, img);
    }
    if (!img.complete || !img.naturalWidth) return false;
    const cv = canvas(img.naturalWidth, img.naturalHeight);
    if (!cv) return false;
    const [, g] = cv;
    g.drawImage(img, 0, 0);
    const d = g.getImageData(0, 0, img.naturalWidth, img.naturalHeight).data;
    m = new Uint8Array(img.naturalWidth * img.naturalHeight);
    for (let k = 0; k < m.length; k++) m[k] = d[k * 4 + 3]! > HIT_ALPHA ? 1 : 0;
    masks.set(url, m);
    maskImages.set(url, img);
  }
  const img = maskImages.get(url)!;
  const [iw, ih] = [img.naturalWidth, img.naturalHeight];
  const px = Math.floor((x * iw) / w);
  const py = Math.floor((y * ih) / h);
  if (px < 0 || py < 0 || px >= iw || py >= ih) return false;
  return m[py * iw + px] === 1;
}
