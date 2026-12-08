import { useEffect, useState } from 'react';
import type { Game } from '../engine/client';
import type { View } from '../types';
import { SQUAD_HEX } from './common';
import { artFor, iso } from './iso';
import { PIECE_FOOT, Px } from './IsoPieces';
import { squadBust } from './Portrait';

type Pt = [number, number];

/** 小队在世界地图上的落点（#447）：走在两格之间时按 `next` 和每格秒数插值。 */
function seatOf(s: View['squads'][number], t: number): Pt {
  const w = s.walk;
  if (!w || w.path.length < 2) return iso(s.at);
  const f = Math.max(0, Math.min(1, 1 - (w.next - t) / w.step_secs));
  const [ax, ay] = iso(w.path[0]!);
  const [bx, by] = iso(w.path[1]!);
  return [ax + (bx - ax) * f, ay + (by - ay) * f];
}

/** Game time with a fraction, for smooth motion between the one-second ticks. */
function clock(game: Game): number {
  return Date.now() / 1000 + game.offset;
}

/** 不在总部、或正在走的小队，画成和出击时一样的棋子（半身像连底座，脚下一圈小队的颜色）。 */
export function WalkLayer({ game, view }: { game: Game; view: View }) {
  const hq = view.tiles.find((x) => x.terrain === 'hq')?.i;
  const shown = view.squads.filter((s) => s.members.length && (s.walk || s.at !== hq));
  const moving = shown.some((s) => s.walk);
  const [, tick] = useState(0);
  useEffect(() => {
    if (!moving) return;
    let id = 0;
    const frame = () => {
      tick((x) => x + 1);
      id = requestAnimationFrame(frame);
    };
    id = requestAnimationFrame(frame);
    return () => cancelAnimationFrame(id);
  }, [moving]);
  if (!shown.length) return null;
  const t = clock(game);
  return (
    <g className="walk-layer" pointerEvents="none">
      {shown.map((s) => {
        const si = view.squads.indexOf(s);
        const color = SQUAD_HEX[si % SQUAD_HEX.length]!;
        // 站在一个地点上（那一格有自己的棋子）：往旁边让一点，两个都看得见。
        const onPlace = !s.walk && view.missions?.sweeps?.some((x) => x.tile === s.at);
        const [sx, sy] = seatOf(s, t);
        const [x, y] = onPlace ? [sx + 12, sy + 5] : [sx, sy];
        const bust = squadBust(view.operatives.find((o) => o.id === s.members[0]));
        const marker = bust && artFor(bust);
        const left = s.walk?.path.slice(1) ?? [];
        return (
          <g key={s.id} data-piece-seat={`${x},${y}`} data-piece-label={s.ref.name}>
            {left.map((i) => {
              const [px, py] = iso(i);
              return <circle key={i} cx={px} cy={py} r={1.5} fill={color} opacity={0.8} />;
            })}
            <ellipse cx={x} cy={y + PIECE_FOOT - 2} rx={12} ry={5} fill="none" stroke={color} strokeWidth={2} />
            {marker ? <Px url={marker.url} x={x - marker.w / 2} y={y + PIECE_FOOT - marker.h} w={marker.w} h={marker.h} /> : <rect x={x - 6} y={y - 12} width={12} height={12} fill={color} />}
          </g>
        );
      })}
    </g>
  );
}
