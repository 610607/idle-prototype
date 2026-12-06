// 任务小地图的斜视角棋盘（#288；设计者 12-06：小地图和大地图一样画成斜视角）。和大地图同一套
// 2:1 菱形、石板贴图和棋子（iso.ts、IsoPieces.tsx）：地面是城里的石板，墙是垒高的碎石块，入口描边，
// 敌人警戒范围淡黄，可走去的格子描边；全队画成领头的人一枚棋子，敌人一组一枚，旁边写组号。
// 点哪一格：按格子顶面的菱形算（墙不收点击）。从后往前画，前面的墙压住后面的棋子。
import { useRef } from 'react';
import type { SkirmishView } from '../types';
import { classBust, enemyBust } from './Portrait';
import { onDiamond, slab, SX, SY, useArt } from './iso';
import { Diamond, EnemyPiece, Px } from './IsoPieces';

/** 墙比地面高多少（地图像素）。 */
const WALL_RISE = 12;

export function SkirmishBoard({ sk, onCell, watched, target, canTap }: { sk: SkirmishView; onCell: (c: number) => void; watched: (c: number) => boolean; target: Set<number>; canTap: (c: number) => boolean }) {
  useArt();
  const svg = useRef<SVGSVGElement>(null);
  const at = (c: number): [number, number] => {
    const [x, y] = [c % sk.w, Math.floor(c / sk.w)];
    return [(x - y) * SX, (x + y) * SY];
  };
  // 画布：最左是左下角那一格，最右是右上角那一格；上面给墙和棋子留高
  const left = -(sk.h - 1) * SX - SX - 6;
  const right = (sk.w - 1) * SX + SX + 6;
  const top = -SY - WALL_RISE - 40;
  const bottom = (sk.w + sk.h - 2) * SY + SY + 18;
  const order = sk.ground.map((_, c) => c).sort((a, b) => a % sk.w + Math.floor(a / sk.w) - (b % sk.w + Math.floor(b / sk.w)) || a - b);
  const leader = sk.party.find((p) => !p.down) ?? sk.party[0];
  const tap = (e: React.MouseEvent<SVGSVGElement>) => {
    const m = svg.current?.getScreenCTM();
    if (!m) return;
    const p = new DOMPoint(e.clientX, e.clientY).matrixTransform(m.inverse());
    // 前面的格子先认（和画的先后反过来）
    for (const c of [...order].reverse()) {
      if (sk.ground[c] === 'wall') continue;
      const [cx, cy] = at(c);
      if (onDiamond(p.x, p.y, cx, cy) && canTap(c)) return onCell(c);
    }
  };
  return (
    <svg
      ref={svg}
      className="skirmish-board"
      viewBox={`${left} ${top} ${right - left} ${bottom - top}`}
      style={{ aspectRatio: `${right - left} / ${bottom - top}` }}
      onClick={tap}
      data-layer="board"
      role="img"
    >
      {order.map((c) => {
        const g = sk.ground[c];
        const [cx, cy] = at(c);
        const wall = g === 'wall';
        const s = slab(wall ? { base: 'slab-fog', dim: 0.8 } : { base: 'slab-wild', paint: watched(c) ? '--hazard' : undefined, strength: 0.3 });
        const grp = sk.groups.findIndex((x) => x.alive && x.cell === c);
        const foe = grp >= 0 ? sk.groups[grp]!.foes[0] : undefined;
        return (
          <g key={c}>
            {s ? (
              wall ? (
                <>
                  <Px url={s.url} x={cx + s.dx} y={cy + s.dy} w={s.w} h={s.h} />
                  <Px url={s.url} x={cx + s.dx} y={cy + s.dy - WALL_RISE} w={s.w} h={s.h} />
                </>
              ) : (
                <Px url={s.url} x={cx + s.dx} y={cy + s.dy} w={s.w} h={s.h} />
              )
            ) : null}
            {g === 'entrance' ? <Diamond cx={cx} cy={cy} cut={{ kind: 'outline', width: 1.5, dash: 4 }} color="--hazard" /> : null}
            {target.has(c) ? <Diamond cx={cx} cy={cy} cut={{ kind: 'outline', width: 2 }} color="--hazard-lit" /> : null}
            {sk.at === c && leader ? <EnemyPiece icon="squad" bust={classBust(leader.class, true)} cx={cx} cy={cy} /> : null}
            {foe ? (
              <>
                <EnemyPiece icon={foe.icon ?? ''} bust={enemyBust(foe.id)} cx={cx} cy={cy} />
              </>
            ) : null}
          </g>
        );
      })}
      {/* 组号最后画，不被前面的墙挡住 */}
      {sk.groups.map((x, k) => {
        if (!x.alive) return null;
        const [cx, cy] = at(x.cell);
        return (
          <text key={'n' + k} className="sk-badge" x={cx + 9} y={cy - 30}>
            {k + 1}
          </text>
        );
      })}
    </svg>
  );
}
