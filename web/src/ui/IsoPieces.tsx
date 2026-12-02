// What stands on an isometric tile (Board.tsx, Fight.tsx): a building, an enemy, a small marker.
// Art from `assets/board/<icon id>.png` at one map pixel per art pixel; an icon without art yet
// stands on a plain block drawn in code (iso.ts `stand`), with its 16px icon on it.
import { BoardIcon } from '../icons';
import { artFor, diamond, stand, SX, SY } from './iso';

/** A picture at whole map pixels. */
export function Px({ url, x, y, w, h, opacity }: { url: string; x: number; y: number; w: number; h: number; opacity?: number }) {
  return <image href={url} x={Math.round(x)} y={Math.round(y)} width={w} height={h} opacity={opacity} preserveAspectRatio="none" />;
}

/** A 64×32 overlay on the top face of the tile centred at (cx, cy) (iso.ts `diamond`). */
export function Diamond({ cx, cy, cut, color, opacity, className }: { cx: number; cy: number; cut: Parameters<typeof diamond>[0]; color: string; opacity?: number; className?: string }) {
  const url = diamond(cut, color);
  if (!url) return null;
  return (
    <g className={className} opacity={opacity}>
      <Px url={url} x={cx - SX} y={cy - SY} w={SX * 2} h={SY * 2} />
    </g>
  );
}

/** A building standing on its tile: its foot on the tile's centre. */
export function BuildingPiece({ icon, cx, cy, opacity }: { icon: string; cx: number; cy: number; opacity?: number }) {
  const a = artFor(icon);
  if (a) return <Px url={a.url} x={cx - a.w / 2} y={cy + 16 - a.h} w={a.w} h={a.h} opacity={opacity} />;
  const s = stand('block');
  return (
    <g opacity={opacity}>
      {s ? <Px url={s.url} x={cx - s.w / 2} y={cy + 9 - s.h} w={s.w} h={s.h} /> : null}
      <BoardIcon id={icon} x={cx} y={cy - 22} size={16} />
    </g>
  );
}

/** An enemy: a bust on a dark plinth (a 32px icon on it while there is no bust for it). */
export function EnemyPiece({ icon, cx, cy, opacity }: { icon: string; cx: number; cy: number; opacity?: number }) {
  const a = artFor(icon);
  const s = stand('plinth');
  return (
    <g opacity={opacity}>
      {s ? <Px url={s.url} x={cx - s.w / 2} y={cy - 4} w={s.w} h={s.h} /> : null}
      {a ? <Px url={a.url} x={cx - a.w / 2} y={cy + 4 - a.h} w={a.w} h={a.h} /> : <BoardIcon id={icon} x={cx} y={cy - 12} size={32} color="var(--rift-lt)" />}
    </g>
  );
}

/** Half widths of a flat 2:1 disc, row by row from the top (a 28×14 ellipse on whole pixels). */
const DISC = [6, 10, 12, 13, 14, 14, 14, 14, 14, 14, 13, 12, 10, 6];

/** 街区镜头: a building sunk into a flat seal on its tile (docs/design-v2-ui.md §七 5) — a brass
 *  disc lying on the ground with a dark face, the building's icon on it, a dark rim under it for
 *  its thickness. It stands for the building until the seal art exists. */
export function SealPiece({ icon, cx, cy, opacity }: { icon: string; cx: number; cy: number; opacity?: number }) {
  const top = cy - DISC.length / 2;
  return (
    <g opacity={opacity} shapeRendering="crispEdges">
      {DISC.map((w, k) => (
        <rect key={'s' + k} x={cx - w} y={top + k + 2} width={w * 2} height={1} fill="var(--map-bg)" />
      ))}
      {DISC.map((w, k) => (
        <rect key={'r' + k} x={cx - w} y={top + k} width={w * 2} height={1} fill="var(--hazard)" />
      ))}
      {DISC.map((w, k) => (k === 0 || k === DISC.length - 1 ? null : <rect key={'f' + k} x={cx - w + 2} y={top + k} width={w * 2 - 4} height={1} fill="var(--map-token)" />))}
      <BoardIcon id={icon} x={cx} y={cy} size={12} color="var(--ink)" />
    </g>
  );
}

/** A small marker (a rift, a special place): its icon over a plinth. */
export function MarkPiece({ icon, cx, cy, color, accent }: { icon: string; cx: number; cy: number; color?: string; accent?: string }) {
  const s = stand('plinth');
  return (
    <g>
      {s ? <Px url={s.url} x={cx - s.w / 2} y={cy - 4} w={s.w} h={s.h} /> : null}
      <BoardIcon id={icon} x={cx} y={cy - 8} size={16} color={color} accent={accent} />
    </g>
  );
}
