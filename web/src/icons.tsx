// Pixel icons from /icons/pixel/<id>.txt: 16 rows × 16 chars (icons/README.md).
// Colour icons use the characters of /icons/palette.txt, one colour each; '.' is transparent.
// Monochrome glyphs (controls that follow the text colour) use the older three characters:
//   #  ink   (currentColor)
//   +  shade (currentColor at 45%)
//   *  accent (hazard yellow, --px-accent)
// Each grid becomes one SVG path per character, built from horizontal runs, drawn with crispEdges.
// Content stores icon ids only, so swapping the art never touches the engine.
import { memo } from 'react';
import paletteTxt from '../../icons/palette.txt?raw';

const raw = import.meta.glob('../../icons/pixel/*.txt', { query: '?raw', import: 'default', eager: true }) as Record<string, string>;
// 按界城立体像素翻新过的图标（docs/art-style.md 第八节）：同名的 PNG 在 assets/icons/ 里就用它，
// 没有的仍画 icons/pixel/ 的旧图。剪影（`solid`）只能用旧图的像素格。
const art3d = import.meta.glob('./assets/icons/*.png', { query: '?url', import: 'default', eager: true }) as Record<string, string>;
const pngs: Record<string, string> = {};
for (const [path, url] of Object.entries(art3d)) pngs[path.split('/').pop()!.replace(/\.png$/, '')] = url;

const palette: Record<string, string> = {};
for (const line of paletteTxt.split('\n')) {
  const s = line.trim();
  if (!s || s.startsWith('#') || s.startsWith('@')) continue;
  const [ch, hex] = s.split(/\s+/);
  if (ch && hex) palette[ch] = hex;
}

/** Path data per character. */
type Px = Record<string, string>;

function parse(txt: string): Px {
  const rows = txt.replace(/\r/g, '').split('\n').slice(0, 16);
  const d: Px = {};
  rows.forEach((row, y) => {
    let x = 0;
    while (x < 16) {
      const c = row[x] ?? '.';
      let w = 1;
      while (x + w < 16 && (row[x + w] ?? '.') === c) w++;
      if (c !== '.') d[c] = (d[c] ?? '') + `M${x} ${y}h${w}v1h-${w}z`;
      x += w;
    }
  });
  return d;
}

const icons: Record<string, Px> = {};
for (const [path, txt] of Object.entries(raw)) {
  const id = path.split('/').pop()!.replace(/\.txt$/, '');
  icons[id] = parse(txt);
}

export function hasIcon(id: string): boolean {
  return id in icons || id in pngs;
}

/** 翻新过的图标：一张 16×16 的 PNG，在 16×16 的坐标里铺满。 */
const Png = memo(function Png({ url }: { url: string }) {
  return <image href={url} x={0} y={0} width={16} height={16} preserveAspectRatio="none" style={{ imageRendering: 'pixelated' }} />;
});

function get(id: string): Px | undefined {
  return icons[id] ?? icons['unknown'];
}

/** Pixel art only looks right at whole multiples of 16. */
function snap(size: number): number {
  return Math.max(16, Math.round(size / 16) * 16);
}

/** The paths of one icon. `ink`/`accent` colour monochrome glyphs; `solid` paints every pixel one
 *  colour (a silhouette). */
function paths(p: Px, ink: string, accent: string, solid?: string) {
  // 同一张图、同样的颜色画出来的路径每次一样：做一次留着用（React 元素不可变，可以重复交出去）。
  const key = `${ink}|${accent}|${solid ?? ''}`;
  let byColour = drawn.get(p);
  if (!byColour) drawn.set(p, (byColour = new Map()));
  let els = byColour.get(key);
  if (!els) byColour.set(key, (els = drawPaths(p, ink, accent, solid)));
  return els;
}
const drawn = new WeakMap<Px, Map<string, ReturnType<typeof drawPaths>>>();

function drawPaths(p: Px, ink: string, accent: string, solid?: string) {
  return Object.entries(p).map(([ch, d]) => {
    if (solid) return <path key={ch} d={d} fill={solid} opacity={ch === '+' ? 0.45 : undefined} />;
    if (ch === '#') return <path key={ch} d={d} fill={ink} />;
    if (ch === '+') return <path key={ch} d={d} fill={ink} opacity={0.45} />;
    if (ch === '*') return <path key={ch} d={d} fill={accent} />;
    return <path key={ch} d={d} fill={palette[ch] ?? ink} />;
  });
}

// 图标和棋盘上的像素图只看自己的几个参数：参数没变就不重画（整页重画时省下大半元素）。
export const Icon = memo(function Icon({ id, size = 16, title, className }: { id: string; size?: number; title?: string; className?: string }) {
  const p = get(id);
  const s = snap(size);
  return (
    <svg
      className={'icon px ' + (className ?? '')}
      data-icon={id}
      width={s}
      height={s}
      viewBox="0 0 16 16"
      shapeRendering="crispEdges"
      aria-hidden={title ? undefined : true}
      role={title ? 'img' : undefined}
    >
      {title ? <title>{title}</title> : null}
      {pngs[id] ? <Png url={pngs[id]} /> : p ? paths(p, 'currentColor', 'var(--px-accent, #e0b43c)') : null}
    </svg>
  );
});

/** Same icon as an SVG group, for drawing inside the board's own <svg>. `color`/`accent` apply to
 *  monochrome glyphs; `solid` draws a one-colour silhouette. */
export const BoardIcon = memo(function BoardIcon({ id, x, y, size, color, accent, solid }: { id: string; x: number; y: number; size: number; color?: string; accent?: string; solid?: string }) {
  const p = get(id);
  const url = solid ? undefined : pngs[id];
  if (!p && !url) return null;
  const s = size / 16;
  // 立体图标直接按棋盘坐标放，不套缩放：巡检按 image 自己的 x/y/宽高量棋子占地
  if (url)
    return <image href={url} x={x - size / 2} y={y - size / 2} width={size} height={size} preserveAspectRatio="none" pointerEvents="none" style={{ imageRendering: 'pixelated' }} />;
  return (
    <g transform={`translate(${x - size / 2} ${y - size / 2}) scale(${s})`} shapeRendering="crispEdges" pointerEvents="none">
      {p ? paths(p, color ?? 'currentColor', accent ?? '#e0b43c', solid) : null}
    </g>
  );
});
