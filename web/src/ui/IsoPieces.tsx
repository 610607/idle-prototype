// What stands on an isometric tile (Board.tsx, Fight.tsx): a building, an enemy, a small marker.
// Art from `assets/board/<icon id>.png` at one map pixel per art pixel; an icon without art yet
// stands on a plain block drawn in code (iso.ts `stand`), with its 16px icon on it.
import { memo } from 'react';
import { BoardIcon } from '../icons';
import type { TileView } from '../types';
import { artFor, diamond, opaqueAt, stand, SX, SY } from './iso';
import { enemyBust } from './Portrait';

/** A picture at whole map pixels. */
export const Px = memo(function Px({ url, x, y, w, h, opacity }: { url: string; x: number; y: number; w: number; h: number; opacity?: number }) {
  return <image href={url} x={Math.round(x)} y={Math.round(y)} width={w} height={h} opacity={opacity} preserveAspectRatio="none" />;
});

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

/** What a piece draws, against its tile's centre: pictures at whole map pixels, and icons (an
 *  icon without art yet) as boxes. The board draws a piece from this list and takes a tap on it by
 *  the same list (`pieceHit`): what is drawn is what is hit, nothing more (docs/design-v2-ui.md 第十三节). */
export type Sprite = { url: string; x: number; y: number; w: number; h: number } | { icon: string; x: number; y: number; size: number };

/** Where a piece's foot (the bottom of its plinth) sits below its tile's centre. */
export const PIECE_FOOT = 6;

export type PieceKind = 'building' | 'enemy' | 'mark';

export function pieceSprites(kind: PieceKind, icon: string, bust?: string): Sprite[] {
  const a = kind === 'mark' ? null : artFor(icon);
  if (kind === 'building') {
    // ~75% scale, its foot centred on the tile's diamond, growing upward without spilling sideways;
    // a plain block with its icon while there is no art yet
    if (a) {
      const [w, h] = [Math.round(a.w * 0.75), Math.round(a.h * 0.75)];
      return [{ url: a.url, x: -w / 2, y: 11 - h, w, h }];
    }
    const s = stand('block');
    return [...(s ? [{ url: s.url, x: -s.w / 2, y: 6 - s.h, w: s.w, h: s.h }] : []), { icon, x: 0, y: -15, size: 12 }];
  }
  // an enemy with its runtime piece (art/recipes/board-busts.json): a bust with its plinth drawn
  // in, its foot where the plain plinth's foot is; the same form as a squad's piece (Fight.tsx)
  const native = kind === 'enemy' && bust && artFor(bust);
  if (native) return [{ url: native.url, x: -native.w / 2, y: PIECE_FOOT - native.h, w: native.w, h: native.h }];
  const s = stand('plinth');
  const plinth: Sprite[] = s ? [{ url: s.url, x: -s.w / 2, y: -5, w: s.w, h: s.h }] : [];
  // an enemy without its piece yet: one step smaller than a building on a compact plinth; a marker: its icon
  if (kind === 'enemy') {
    if (a) {
      const [w, h] = [Math.round(a.w * 0.46), Math.round(a.h * 0.46)];
      return [...plinth, { url: a.url, x: -w / 2, y: 2 - h, w, h }];
    }
    return [...plinth, { icon, x: 0, y: -8, size: 14 }];
  }
  return [...plinth, { icon, x: 0, y: -6, size: 12 }];
}

function Sprites({ list, cx, cy, color, accent }: { list: Sprite[]; cx: number; cy: number; color?: string; accent?: string }) {
  return (
    <>
      {list.map((s, k) =>
        'url' in s ? <Px key={k} url={s.url} x={cx + s.x} y={cy + s.y} w={s.w} h={s.h} /> : <BoardIcon key={k} id={s.icon} x={cx + s.x} y={cy + s.y} size={s.size} color={color} accent={accent} />,
      )}
    </>
  );
}

/** Whether map point (mx, my) lands on a pixel the piece standing at (cx, cy) really paints. */
export function pieceHit(list: Sprite[], cx: number, cy: number, mx: number, my: number): boolean {
  for (const s of list) {
    if ('url' in s) {
      const [x0, y0] = [Math.round(cx + s.x), Math.round(cy + s.y)];
      if (mx < x0 || my < y0 || mx >= x0 + s.w || my >= y0 + s.h) continue;
      if (opaqueAt(s.url, mx - x0, my - y0, s.w, s.h)) return true;
    } else if (Math.abs(mx - cx - s.x) <= s.size / 2 && Math.abs(my - cy - s.y) <= s.size / 2) return true;
  }
  return false;
}

/** A building standing on its tile: its foot on the tile's centre. */
export function BuildingPiece({ icon, cx, cy, opacity }: { icon: string; cx: number; cy: number; opacity?: number }) {
  return (
    <g opacity={opacity}>
      <Sprites list={pieceSprites('building', icon)} cx={cx} cy={cy} />
    </g>
  );
}

/** An enemy: a bust on a dark plinth (an icon on it while there is no bust for it). */
export function EnemyPiece({ icon, cx, cy, opacity, bust }: { icon: string; cx: number; cy: number; opacity?: number; bust?: string }) {
  return (
    <g opacity={opacity}>
      <Sprites list={pieceSprites('enemy', icon, bust)} cx={cx} cy={cy} color="var(--rift-lt)" />
    </g>
  );
}

/** A small marker (a rift, a special place): its icon over a plinth. */
export function MarkPiece({ icon, cx, cy, color, accent }: { icon: string; cx: number; cy: number; color?: string; accent?: string }) {
  return (
    <g>
      <Sprites list={pieceSprites('mark', icon)} cx={cx} cy={cy} color={color} accent={accent} />
    </g>
  );
}

/** A tile not yet seen (a barrier shows anyway). */
export const hiddenTile = (x: TileView) => !x.revealed && x.terrain !== 'barrier';

/** What stands on a tile, by what the tile is. */
export type Piece = { kind: 'building' | 'enemy' | 'mark'; icon: string; bust?: string } | null;
export function tilePiece(x: TileView): Piece {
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

/** The pieces standing in front of a figure whose foot is at (x, y) and that would cover part of it
 *  (a squad walking the board is drawn over the board, Fight.tsx): their sprites, to mask it with. */
export function frontSprites(tiles: TileView[], center: (i: number) => [number, number], x: number, y: number, skip: Set<number>): { cx: number; cy: number; list: Sprite[] }[] {
  const out: { cx: number; cy: number; list: Sprite[] }[] = [];
  for (const t of tiles) {
    if (skip.has(t.i)) continue;
    const [cx, cy] = center(t.i);
    if (cy <= y || cy - y > 2 * SY + 8 || Math.abs(cx - x) >= SX) continue;
    const p = tilePiece(t);
    if (!p || p.kind === 'mark') continue;
    out.push({ cx, cy, list: pieceSprites(p.kind, p.icon, p.bust) });
  }
  return out;
}

/** A piece's sprites painted solid black, for a mask (what is drawn black there is cut away). */
export function MaskSprites({ list, cx, cy }: { list: Sprite[]; cx: number; cy: number }) {
  return (
    <g filter="url(#piece-black)">
      <Sprites list={list} cx={cx} cy={cy} color="#000" accent="#000" />
    </g>
  );
}

/** The filter MaskSprites uses: keeps the alpha, colour to black. Put once in the board's svg. */
export function MaskDefs() {
  return (
    <defs>
      <filter id="piece-black" x="0" y="0" width="1" height="1" colorInterpolationFilters="sRGB">
        <feColorMatrix type="matrix" values="0 0 0 0 0  0 0 0 0 0  0 0 0 0 0  0 0 0 1 0" />
      </filter>
    </defs>
  );
}
