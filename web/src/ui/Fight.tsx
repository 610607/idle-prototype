// Squads on the map, drawn from the trip the engine has already settled: the walk out, each fight
// played back from its log (enemy health draining, damage numbers, reaction words), the result,
// and the walk home. Everything is a function of the clock, so it costs nothing to skip frames and
// never holds up a command.
import { useEffect, useRef, useState } from 'react';
import type { Game } from '../engine/client';
import { BoardIcon } from '../icons';
import { xy } from '../board';
import { TAGS } from '../types';
import type { BattleReport, LogEntry, Outcome, SquadView, Tag, TripView, View } from '../types';
import { t as tr } from '../i18n';
import { fx, reducedMotion } from './Fx';
import { OUTCOME_NAMES, SQUAD_HEX, TAG_HEX } from './common';

// Same grid as the board (Board.tsx).
const C = 32;

type Pt = [number, number];
function center(i: number): Pt {
  const [x, y] = xy(i);
  return [x * C + C / 2, y * C + C / 2];
}
const lerp = (a: Pt, b: Pt, f: number): Pt => [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f];

/** Fight replays per trip and tile; a trip's fights never change once it has set out. */
const reports = new Map<string, BattleReport | null>();
function fightReport(game: Game, squad: number, trip: TripView, tile: number): BattleReport | null {
  const key = `${squad}:${trip.start}:${tile}`;
  if (!reports.has(key)) {
    if (reports.size > 64) reports.clear();
    let r: BattleReport | null = null;
    try {
      r = game.tripBattle(squad, tile);
    } catch {
      r = null;
    }
    reports.set(key, r);
  }
  return reports.get(key) ?? null;
}

interface Seg {
  t0: number;
  t1: number;
  from: Pt;
  to: Pt;
  /** A fight on this tile (the squad stands in front of it). */
  fight?: { tile: number; outcome: Outcome; report: BattleReport | null };
}

/** The trip as moves and fights in time. The engine counts a trip as the walk there and back plus
 *  the fights (`Pace::trip_secs`); a map without a pace gets a fixed share for its fights. */
function timeline(game: Game, view: View, s: SquadView, trip: TripView): Seg[] {
  const hq = view.tiles.find((t) => t.terrain === 'hq')?.i ?? trip.walked[0] ?? 0;
  const dur = Math.max(1, trip.end - trip.start);
  const fights = trip.results.map((r) => ({ r, report: fightReport(game, s.id, trip, r.tile) }));
  const pace = view.pace;
  let secs = fights.map(({ report }) =>
    pace ? (pace.battle_secs > 0 ? pace.battle_secs : Math.max(1, report?.rounds ?? 1) * pace.battle_round_secs) : Math.max(1, report?.rounds ?? 1),
  );
  const total = secs.reduce((a, b) => a + b, 0);
  // Without a pace, or when the minimum trip length stretches it, fights keep their share.
  const budget = pace ? Math.min(total, dur * 0.8) : Math.min(dur * 0.4, total ? dur * 0.4 : 0);
  if (total > 0) secs = secs.map((x) => (x * budget) / total);
  const fightSum = secs.reduce((a, b) => a + b, 0);
  const path = trip.walked.length ? trip.walked : [];
  const step = path.length ? (dur - fightSum) / 2 / path.length : 0;
  const segs: Seg[] = [];
  let t = trip.start;
  let at = center(hq);
  for (const tile of path) {
    const k = fights.findIndex((f) => f.r.tile === tile);
    const there = center(tile);
    if (k >= 0) {
      // Walk up to the edge of the tile, fight there.
      const front = lerp(at, there, 0.5);
      segs.push({ t0: t, t1: t + step * 0.6, from: at, to: front });
      t += step * 0.6;
      segs.push({ t0: t, t1: t + secs[k]!, from: front, to: front, fight: { tile, outcome: fights[k]!.r.outcome, report: fights[k]!.report } });
      t += secs[k]!;
      if (fights[k]!.r.outcome !== 'victory') {
        at = front;
        break;
      }
      segs.push({ t0: t, t1: t + step * 0.4, from: front, to: there });
      t += step * 0.4;
      at = there;
    } else {
      segs.push({ t0: t, t1: t + step, from: at, to: there });
      t += step;
      at = there;
    }
  }
  segs.push({ t0: t, t1: trip.end, from: at, to: center(hq) });
  return segs;
}

/** Game time with a fraction, for smooth motion between the one-second ticks. */
function clock(game: Game): number {
  return Date.now() / 1000 + game.offset;
}

const POP_SECS = 0.9;
const WORD_SECS = 1.3;
const BREAK_SECS = 0.7;
// A tag reaction on the map: the two tags run into each other, the tile flashes and holds still,
// then the name bursts out.
const RX_CLASH = 0.2;
const RX_SECS = 1.7;
const DROP_SECS = 0.25;

/** A log entry that is a tag reaction going off (`source` is the reaction, `tags` the pair). */
function isRx(e: LogEntry): boolean {
  return e.kind === 'tag' && !!e.source && (e.tags?.length ?? 0) >= 2;
}

/** Reactions already announced across the screen, so each is announced once. */
const announced = new Set<string>();

/** The most stacks of each tag anyone on a side carries (the shield has its own bar). */
function tagsOf(snap: LogEntry['snap'], side: 'ally' | 'enemy'): [Tag, number][] {
  const out: [Tag, number][] = [];
  if (!snap) return out;
  TAGS.forEach((tag, k) => {
    if (tag === 'shield') return;
    let n = 0;
    for (const u of snap) if (u.side === side && u.alive && !u.fixture) n = Math.max(n, u.tags[k] ?? 0);
    if (n > 0) out.push([tag, n]);
  });
  return out;
}

/** Tag pips over a token: the icon in the tag's colour, one tick under it per stack. */
function Pips({ tags, x, y, drop }: { tags: [Tag, number][]; x: number; y: number; drop: (tag: Tag) => number }) {
  const W = 9;
  const x0 = x - (tags.length * W) / 2 + W / 2;
  return (
    <g pointerEvents="none">
      {tags.map(([tag, n], k) => {
        const px = x0 + k * W;
        const py = y - drop(tag);
        const ticks = Math.min(n, 4);
        return (
          <g key={tag}>
            <rect x={px - 4.5} y={py - 4.5} width={9} height={9} fill="var(--map-bg)" opacity={0.85} />
            <BoardIcon id={`tag-${tag}`} x={px} y={py} size={8} color={TAG_HEX[tag]} />
            {Array.from({ length: ticks }, (_, i) => (
              <rect key={i} x={px - ticks + i * 2} y={py + 5} width={1.5} height={1.5} fill={TAG_HEX[tag]} />
            ))}
          </g>
        );
      })}
    </g>
  );
}

/** Unit side by name in the snapshot nearest this entry. */
function sideOf(snap: LogEntry['snap'], name: string | undefined): 'ally' | 'enemy' | null {
  if (!snap || !name) return null;
  return snap.find((u) => u.name === name)?.side ?? null;
}

function hpOf(snap: LogEntry['snap'], side: 'ally' | 'enemy'): number {
  if (!snap) return 1;
  const us = snap.filter((u) => u.side === side && !u.fixture);
  const max = us.reduce((a, u) => a + u.max_hp, 0);
  return max ? us.reduce((a, u) => a + Math.max(0, u.hp), 0) / max : 1;
}

/** The tiles whose enemy token this layer draws (the board leaves them out). */
export function fightTiles(view: View): Set<number> {
  const s = new Set<number>();
  for (const q of view.squads) for (const r of q.running?.results ?? []) s.add(r.tile);
  return s;
}

export function FightLayer({ game, view }: { game: Game; view: View }) {
  const running = view.squads.some((s) => s.running);
  const [t, setT] = useState(() => clock(game));
  const raf = useRef(0);
  useEffect(() => {
    if (!running) return;
    let last = 0;
    const loop = (ms: number) => {
      // About thirty frames a second is plenty for pixel art.
      if (ms - last > 32) {
        last = ms;
        setT(clock(game));
      }
      raf.current = requestAnimationFrame(loop);
    };
    raf.current = requestAnimationFrame(loop);
    return () => cancelAnimationFrame(raf.current);
  }, [running, game]);

  const calm = reducedMotion();
  const rxName = (id: string | undefined) => view.research?.codex.find((c) => c.id === id)?.name;
  // Reactions that went off this frame; announced across the screen after the render.
  const fresh: { key: string; name: string; a: Tag; b: Tag; chain: number }[] = [];
  useEffect(() => {
    for (const r of fresh) {
      if (announced.has(r.key)) continue;
      if (announced.size > 256) announced.clear();
      announced.add(r.key);
      fx.emit({ kind: 'reaction', name: r.name, a: r.a, b: r.b, chain: r.chain });
    }
  });
  const out: React.ReactNode[] = [];
  const tokens = new Map<number, React.ReactNode>();
  const pops: React.ReactNode[] = [];

  view.squads.forEach((s, si) => {
    const trip = s.running;
    if (!trip) return;
    const color = SQUAD_HEX[si % SQUAD_HEX.length]!;
    const segs = timeline(game, view, s, trip);
    // Enemy tokens of this trip's fights: whole until beaten, then broken, then gone.
    for (const g of segs) {
      if (!g.fight) continue;
      const { tile, outcome, report } = g.fight;
      const [cx, cy] = center(tile);
      const icon = view.tiles[tile]?.enemies[0]?.[0]?.icon;
      if (!icon) continue;
      const won = outcome === 'victory';
      if (won && t >= g.t1) {
        const p = (t - g.t1) / BREAK_SECS;
        if (p < 1 && !calm) tokens.set(tile, <Shards key={'b' + tile} x={cx} y={cy - 3} p={p} />);
        else if (!tokens.has(tile)) tokens.set(tile, null);
        continue;
      }
      // A hit lights the token for a moment.
      let hit = 0;
      // A reaction going off on it: held still and white through the clash, then knocked about.
      let rxAge = -1;
      if (report && report.log.length && t >= g.t0 && t < g.t1) {
        const L = report.log.length;
        const pos = ((t - g.t0) / (g.t1 - g.t0)) * L - 0.5;
        const j = Math.max(0, Math.min(L - 1, Math.floor(pos)));
        const e = report.log[j]!;
        if (e.amount > 0 && sideOf(e.snap, e.target) === 'enemy') hit = Math.max(0, 1 - (pos - j) * 2);
        for (let k = j; k >= 0; k--) {
          const age = t - (g.t0 + ((k + 0.5) / L) * (g.t1 - g.t0));
          if (age > RX_CLASH + 0.35) break;
          if (age >= 0 && isRx(report.log[k]!) && rxName(report.log[k]!.source)) {
            rxAge = age;
            break;
          }
        }
      }
      const held = rxAge >= 0 && rxAge < RX_CLASH;
      const jolt = rxAge >= RX_CLASH && !calm ? Math.round(Math.sin(t * 90) * 2.5 * (1 - (rxAge - RX_CLASH) / 0.35)) : 0;
      tokens.set(
        tile,
        <g key={'tok' + tile} transform={jolt ? `translate(${jolt} 0)` : undefined}>
          <g className={t >= g.t0 && t < g.t1 && !calm && !held ? 'fx-token fighting' : 'fx-token'}>
            <rect x={cx - 9.5} y={cy - 12.5} width={19} height={19} fill="var(--map-token)" stroke="var(--rift-dk)" strokeWidth={1} />
            <BoardIcon id={icon} x={cx} y={cy - 3} size={16} color="var(--rift-lt)" />
            {hit > 0 && !calm ? <rect x={cx - 9.5} y={cy - 12.5} width={19} height={19} fill="var(--ink)" opacity={0.6 * hit} /> : null}
            {held ? <rect x={cx - 9.5} y={cy - 12.5} width={19} height={19} fill="var(--ink)" opacity={0.85} /> : null}
          </g>
        </g>,
      );
    }

    if (t >= trip.end) return;
    const g = segs.find((x) => t >= x.t0 && t < x.t1) ?? segs[segs.length - 1]!;
    const f = g.t1 > g.t0 ? Math.max(0, Math.min(1, (t - g.t0) / (g.t1 - g.t0))) : 1;
    let [x, y] = lerp(g.from, g.to, f);
    let allyHp: number | null = null;
    let allyTags: [Tag, number][] = [];
    let allyDrop: (tag: Tag) => number = () => 0;
    let shake = false;
    if (g.fight) {
      const { tile, outcome, report } = g.fight;
      const [cx, cy] = center(tile);
      const L = report?.log.length ?? 0;
      const span = g.t1 - g.t0;
      const timeOf = (j: number) => g.t0 + ((j + 0.5) / Math.max(1, L)) * span;
      const cur = L ? Math.min(L - 1, Math.floor(f * L)) : -1;
      const snap = cur >= 0 ? report!.log.slice(0, cur + 1).reverse().find((e) => e.snap)?.snap : undefined;
      const enemyHp = report ? hpOf(snap, 'enemy') : 1 - f;
      allyHp = report ? hpOf(snap, 'ally') : null;
      // A tag that has just landed drops into place.
      const dropFor = (side: 'ally' | 'enemy') => (tag: Tag) => {
        if (calm || !report) return 0;
        for (let j = cur; j >= 0; j--) {
          const age = t - timeOf(j);
          if (age > DROP_SECS) break;
          const e = report.log[j]!;
          if (age >= 0 && e.tags?.includes(tag) && !isRx(e) && sideOf(e.snap, e.target) === side) return (1 - age / DROP_SECS) * 7;
        }
        return 0;
      };
      allyTags = tagsOf(snap, 'ally');
      allyDrop = dropFor('ally');
      const enemyTags = tagsOf(snap, 'enemy');
      // Lunge toward the enemy on our own hits.
      if (!calm && report && cur >= 0) {
        const e = report.log[cur]!;
        if (e.kind === 'action' && sideOf(e.snap, e.actor) === 'ally') {
          const q = (t - timeOf(cur)) / 0.18;
          if (q >= 0 && q < 1) {
            const d = Math.sin(q * Math.PI) * 5;
            const dx = cx - g.from[0];
            const dy = cy - g.from[1];
            const len = Math.hypot(dx, dy) || 1;
            x += (dx / len) * d;
            y += (dy / len) * d;
          }
        }
      }
      shake = outcome !== 'victory' && f > 0.65;
      // The tile under fire, and its enemies' health across its foot.
      const [tx, ty] = [cx - C / 2, cy - C / 2];
      out.push(
        <g key={'hp' + s.id} pointerEvents="none">
          <rect className="fx-clash" x={tx + 0.5} y={ty + 0.5} width={C - 2} height={C - 2} fill="none" stroke="var(--bad)" strokeWidth={2} />
          <rect x={tx + 2} y={ty + C - 8} width={C - 5} height={6} fill="var(--map-bg)" stroke="var(--rift-dk)" strokeWidth={1} />
          <rect x={tx + 3} y={ty + C - 7} width={Math.max(0, (C - 7) * enemyHp)} height={4} fill={enemyHp < 0.3 ? 'var(--bad)' : 'var(--rift-lt)'} />
          {enemyTags.length ? <Pips tags={enemyTags} x={cx} y={ty - 5} drop={dropFor('enemy')} /> : null}
        </g>,
      );
      // Damage numbers and words for the entries already played.
      if (report) {
        let chain = 0;
        for (let j = 0; j <= cur; j++) {
          const e = report.log[j]!;
          const age = t - timeOf(j);
          const rx = isRx(e) ? rxName(e.source) : undefined;
          if (rx) chain += 1;
          if (rx && age >= 0 && age <= RX_SECS) {
            const [a, b] = [e.tags![0]!, e.tags![1]!];
            if (age < 0.6) fresh.push({ key: `${s.id}:${trip.start}:${tile}:${e.id}`, name: rx, a, b, chain });
            if (age < RX_CLASH && !calm) {
              // The two tags close in on each other; everything else holds.
              const q = age / RX_CLASH;
              const d = 16 * (1 - q * q);
              pops.push(
                <g key={`rc${s.id}:${e.id}`}>
                  <BoardIcon id={`tag-${a}`} x={cx - d - 3} y={cy - 3} size={12} color={TAG_HEX[a]} />
                  <BoardIcon id={`tag-${b}`} x={cx + d + 3} y={cy - 3} size={12} color={TAG_HEX[b]} />
                </g>,
              );
            } else {
              const q = calm ? 1 : Math.min(1, (age - RX_CLASH) / 0.5);
              const fadeRx = Math.max(0, Math.min(1, (RX_SECS - age) / 0.4));
              const grow = calm ? 1 : 1 + Math.max(0, 1 - (age - RX_CLASH) / 0.14) * 0.8;
              pops.push(
                <g key={`rb${s.id}:${e.id}`} opacity={fadeRx}>
                  {q < 1 ? (
                    <>
                      <rect x={cx - 10 - q * 20} y={cy - 13 - q * 20} width={20 + q * 40} height={20 + q * 40} fill="none" stroke={TAG_HEX[a]} strokeWidth={3 * (1 - q)} />
                      <rect x={cx - 10 - q * 12} y={cy - 13 - q * 12} width={20 + q * 24} height={20 + q * 24} fill="none" stroke={TAG_HEX[b]} strokeWidth={3 * (1 - q)} />
                    </>
                  ) : null}
                  <g transform={`translate(${cx} ${cy - 24}) scale(${grow})`}>
                    <text className="fx-word rx" x={0} y={0} textAnchor="middle" fill={TAG_HEX[b]}>
                      {rx}
                    </text>
                  </g>
                  {chain > 1 ? (
                    <text className="fx-word rx-chain" x={cx} y={cy - 38} textAnchor="middle">
                      {tr('fx.chain', { n: chain })}
                    </text>
                  ) : null}
                  {e.amount > 0 ? (
                    <text className="fx-dmg rx" x={cx} y={cy + 2 - (calm ? 0 : Math.min(1, (age - RX_CLASH) / POP_SECS) * 10)} textAnchor="middle" fill={TAG_HEX[a]}>
                      {e.amount}
                    </text>
                  ) : null}
                </g>,
              );
            }
          }
          if (age < 0 || age > WORD_SECS) continue;
          const jit = ((e.id * 37) % 11) - 5;
          const side = sideOf(e.snap, e.target);
          const rise = calm ? 0 : Math.min(1, age / POP_SECS) * 12;
          const fade = Math.max(0, 1 - age / (e.kind === 'reaction' ? WORD_SECS : POP_SECS));
          if (e.kind === 'reaction') {
            const name = game.content.skills.find((k) => k.id === e.source)?.name;
            if (name)
              pops.push(
                <text key={`w${s.id}:${e.id}`} className="fx-word react" x={cx} y={cy - 22 - rise} textAnchor="middle" opacity={fade}>
                  {name}
                </text>,
              );
          }
          if (e.amount > 0 && age <= POP_SECS && ['action', 'dot', 'extra', 'reaction', 'facility'].includes(e.kind)) {
            const onEnemy = side === 'enemy';
            const [px, py] = onEnemy ? [cx + jit, cy - 6] : [x - jit, y - 10];
            pops.push(
              <text key={`d${s.id}:${e.id}`} className={'fx-dmg ' + (onEnemy ? 'enemy' : 'ally')} x={px} y={py - rise} textAnchor="middle" opacity={fade}>
                {onEnemy ? e.amount : -e.amount}
              </text>,
            );
          }
          // A tag put on someone: its name in its colour, small.
          if (e.kind === 'action' && e.tags?.length && age <= POP_SECS) {
            const tag = e.tags[0]!;
            const name = game.content.tags.find((d) => d.id === tag)?.name ?? tag;
            const onEnemy = side === 'enemy';
            pops.push(
              <text key={`t${s.id}:${e.id}`} className="fx-word tag" x={(onEnemy ? cx : x) + 12} y={(onEnemy ? cy : y) + 6 - rise} fill={TAG_HEX[tag]} opacity={fade}>
                {name}
              </text>,
            );
          }
        }
      }
    }
    // The result, once, just after the fight.
    for (const h of segs) {
      if (!h.fight || t < h.t1 || t > h.t1 + WORD_SECS) continue;
      const [cx, cy] = center(h.fight.tile);
      const age = t - h.t1;
      const won = h.fight.outcome === 'victory';
      if (!won && age < 0.5) shake = true;
      pops.push(
        <text
          key={'o' + s.id + h.fight.tile}
          className={'fx-word outcome ' + (won ? 'win' : 'lose')}
          x={cx}
          y={cy - 20 - (calm ? 0 : Math.min(1, age / 0.35) * 8)}
          textAnchor="middle"
          opacity={Math.min(1, (WORD_SECS - age) / 0.4)}
        >
          {OUTCOME_NAMES[h.fight.outcome]}
        </text>,
      );
      // What went off in this fight, under the result.
      const went = (h.fight.report?.reactions ?? []).map(([id, n]) => [rxName(id), n] as const).filter(([name]) => name);
      if (went.length)
        pops.push(
          <text key={'or' + s.id + h.fight.tile} className="fx-word rx-sum" x={cx} y={cy - 9} textAnchor="middle" opacity={Math.min(1, (WORD_SECS - age) / 0.4)}>
            {went.map(([name, n]) => tr('fx.rx_count', { name: name!, n })).join(' ')}
          </text>,
        );
    }
    if (shake && !calm) x += Math.sin(t * 70) * 2.5;
    x = Math.round(x);
    y = Math.round(y);
    out.push(
      <g key={'m' + s.id} pointerEvents="none" className="fx-marker">
        <rect x={x - 11} y={y - 11} width={22} height={22} fill="var(--map-token)" stroke={color} strokeWidth={3} />
        <BoardIcon id="squad" x={x} y={y} size={16} />
        {allyHp !== null ? (
          <>
            <rect x={x - 10} y={y + 12} width={20} height={4} fill="var(--sunk)" />
            <rect x={x - 9} y={y + 13} width={Math.max(0, 18 * allyHp)} height={2} fill={allyHp < 0.3 ? 'var(--bad)' : 'var(--good)'} />
          </>
        ) : null}
        {allyTags.length ? <Pips tags={allyTags} x={x} y={y - 17} drop={allyDrop} /> : null}
      </g>,
    );
  });

  return (
    <g className="fight-layer" pointerEvents="none">
      {[...tokens.values()]}
      {out}
      {pops}
    </g>
  );
}

/** A beaten enemy token flying apart in four pieces. */
function Shards({ x, y, p }: { x: number; y: number; p: number }) {
  const d = p * 12;
  const o = 1 - p;
  const pieces: [number, number][] = [
    [-1, -1],
    [1, -1],
    [-1, 1],
    [1, 1],
  ];
  return (
    <g opacity={o}>
      {pieces.map(([sx, sy], k) => (
        <rect key={k} x={x + sx * (4 + d) - 4} y={y + sy * (4 + d) - 4} width={8} height={8} fill={k % 2 ? 'var(--rift-lt)' : 'var(--map-token)'} stroke="var(--rift-dk)" strokeWidth={1} />
      ))}
      <rect x={x - 12 - d} y={y - 1} width={24 + d * 2} height={2} fill="var(--hazard)" opacity={o} />
    </g>
  );
}
