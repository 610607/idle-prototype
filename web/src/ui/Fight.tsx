// Squads on the map, drawn from the trip the engine has already settled: the walk out, each fight
// played back from its log (enemy health draining, damage numbers, reaction words), the result,
// and the walk home. Everything is a function of the clock, so it costs nothing to skip frames and
// never holds up a command.
import { useEffect, useRef, useState } from 'react';
import type { Game } from '../engine/client';
import { BoardIcon } from '../icons';
import type { BattleReport, LogEntry, Outcome, SquadView, Tag, TripView, View } from '../types';
import { t as tr } from '../i18n';
import { BEAT_MS, fx, reducedMotion, streaks } from './Fx';
import { resIcon, resKeys } from '../resources';
import { OUTCOME_NAMES, SQUAD_HEX, TAG_HEX } from './common';
import { reactionRows } from './Floats';
import { heldTags, noteSeen, revealed, useGlossary } from './Term';
import { artFor, iso } from './iso';
import { Diamond, EnemyPiece, frontSprites, MaskSprites, PIECE_FOOT, Px } from './IsoPieces';
import { enemyBust, squadBust } from './Portrait';

// The board's isometric grid (iso.ts): a point is a tile's centre on its top face.
type Pt = [number, number];
const center = (i: number): Pt => iso(i);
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
  fight?: { tile: number; outcome: Outcome; report: BattleReport | null; play?: Play };
}

/** When each log entry of a fight plays: its slot starts at `start`, it lands at `at`; a reaction
 *  shows for `life` seconds (until the next one goes off, at most `RX_SECS`). */
interface Play {
  start: number[];
  at: number[];
  len: number[];
  life: number[];
}

/** The play time a fight wants: every reaction its own beat, the rest of the log squeezed up.
 *  Zero for a fight without reactions (it keeps the time the engine gives it). */
function wantSecs(report: BattleReport | null, shown: (e: LogEntry) => boolean): number {
  if (!report) return 0;
  const R = report.log.filter(shown).length;
  return R ? R * RX_GAP + (report.log.length - R) * ENTRY_MIN : 0;
}

/** Spread a fight's log over its play window. Without reactions every entry gets the same slot;
 *  with them a reaction gets `RX_GAP` (more when there is room, proportionally less when the
 *  window is short) and goes off a little into its slot, the other entries share what is left. */
function schedule(report: BattleReport, shown: (e: LogEntry) => boolean, t0: number, t1: number): Play {
  const log = report.log;
  const L = log.length;
  const span = Math.max(0, t1 - t0);
  const rx = log.map(shown);
  const R = rx.filter(Boolean).length;
  const N = L - R;
  let r = 0;
  let n = span / Math.max(1, L);
  if (R > 0) {
    const need = R * RX_GAP + N * ENTRY_MIN;
    if (span <= need) {
      const f = span / need;
      r = RX_GAP * f;
      n = ENTRY_MIN * f;
    } else if (N === 0) {
      r = span / R;
    } else {
      r = Math.max(RX_GAP, (2 * span) / L);
      n = (span - R * r) / N;
      if (n < ENTRY_MIN) {
        n = ENTRY_MIN;
        r = (span - N * n) / R;
      }
    }
  }
  const play: Play = { start: [], at: [], len: [], life: [] };
  let c = t0;
  for (let j = 0; j < L; j++) {
    const len = rx[j] ? r : n;
    play.start.push(c);
    play.len.push(len);
    play.at.push(c + (rx[j] ? len * RX_LEAD : len / 2));
    c += len;
  }
  let next = Infinity;
  for (let j = L - 1; j >= 0; j--) {
    play.life[j] = rx[j] ? Math.min(RX_SECS, next - play.at[j]!) : 0;
    if (rx[j]) next = play.at[j]!;
  }
  return play;
}

/** The last entry that has landed by `t` (-1 before the first). */
function landed(play: Play, t: number): number {
  let lo = 0;
  let hi = play.at.length;
  while (lo < hi) {
    const m = (lo + hi) >> 1;
    if (play.at[m]! <= t) lo = m + 1;
    else hi = m;
  }
  return lo - 1;
}

/** Fights with reactions borrow play time from the walking around them: first from the walk before
 *  (the squad hurries there and starts sooner, so the fight is still over when the engine files
 *  its reactions in the codex), then from the walk after (it closes later and the squad hurries on
 *  to where it really is). A walk keeps at least `WALK_KEEP` of its time, so a fight that cannot
 *  get all it wants plays squeezed. Fights never move into each other and the trip ends when the
 *  engine says. */
function stretch(segs: Seg[], end: number, shown: (e: LogEntry) => boolean): void {
  const d = segs.map((g) => g.t1 - g.t0);
  const keep = d.map((x, i) => (segs[i]!.fight ? x : x * WALK_KEEP));
  let moved = false;
  segs.forEach((g, k) => {
    if (!g.fight) return;
    let extra = wantSecs(g.fight.report, shown) - d[k]!;
    for (const dir of [-1, 1]) {
      if (extra <= 0) break;
      const run: number[] = [];
      for (let i = k + dir; i >= 0 && i < segs.length && !segs[i]!.fight; i += dir) run.push(i);
      const spare = run.reduce((a, i) => a + Math.max(0, d[i]! - keep[i]!), 0);
      const take = Math.min(extra, spare);
      if (take <= 0) continue;
      for (const i of run) d[i]! -= (take * Math.max(0, d[i]! - keep[i]!)) / spare;
      d[k]! += take;
      extra -= take;
      moved = true;
    }
  });
  if (moved) {
    let t = segs[0]?.t0 ?? 0;
    segs.forEach((g, i) => {
      g.t0 = t;
      t += d[i]!;
      g.t1 = t;
    });
    segs[segs.length - 1]!.t1 = end;
  }
  for (const g of segs) if (g.fight?.report?.log.length) g.fight.play = schedule(g.fight.report, shown, g.t0, g.t1);
}

/** The trip as moves and fights in time: the engine lays it out (`routes::segments`, the same
 *  timeline the codex files reactions by); here it gets its points on the board, and fights with
 *  reactions get longer to play (`stretch`). */
function timeline(game: Game, view: View, s: SquadView, trip: TripView, shown: (e: LogEntry) => boolean): Seg[] {
  const hq = view.tiles.find((t) => t.terrain === 'hq')?.i ?? trip.walked[0] ?? 0;
  const segs: Seg[] = [];
  let at = center(hq);
  for (const g of trip.segments) {
    if (g.to === undefined) {
      segs.push({ t0: g.t0, t1: g.t1, from: at, to: center(hq) });
      at = center(hq);
      continue;
    }
    const there = center(g.to);
    if (g.fight) {
      const r = trip.results.find((x) => x.tile === g.to);
      segs.push({ t0: g.t0, t1: g.t1, from: at, to: at, fight: r ? { tile: g.to, outcome: r.outcome, report: fightReport(game, s.id, trip, g.to) } : undefined });
      continue;
    }
    const to = g.half ? lerp(at, there, 0.5) : there;
    segs.push({ t0: g.t0, t1: g.t1, from: at, to });
    at = to;
  }
  if (!segs.length) segs.push({ t0: trip.start, t1: trip.end, from: at, to: at });
  stretch(segs, trip.end, shown);
  return segs;
}

/** Game time with a fraction, for smooth motion between the one-second ticks. */
export function clock(game: Game): number {
  return Date.now() / 1000 + game.offset;
}

const POP_SECS = 0.9;
const WORD_SECS = 1.3;
const BREAK_SECS = 0.7;
// A tag reaction on the map: the two tags run into each other, the tile flashes and holds still,
// then the name bursts out.
const RX_CLASH = 0.2;
const RX_SECS = 1.7;
// 出击节奏（按 `BEAT_MS` 的拍）：出发时小队标记弹出来；赢了一站，那一站盖个章，战利品跳到小队身上。
const POP_OUT = (BEAT_MS * 3) / 1000;
// 战斗分档（#176）：一下打掉目标最大血量的这么多（比例）起，伤害数字换中号、大号。只管画多大，不是数值。
const DMG_MID = 0.15;
const DMG_BIG = 0.3;
const STAMP_SECS = (BEAT_MS * 2) / 1000;
const HOP_SECS = (BEAT_MS * 3) / 1000;
const DROP_SECS = 0.25;
// A fight with reactions plays slower than the engine counts it, so each one reads on its own: a
// reaction gets this long before the next entry (the clash and the name, held long enough to read),
// going off this share into it (the moment before it holds still); the other entries make do with
// as little as `ENTRY_MIN` each. The extra time comes out of the walking, which keeps at least
// `WALK_KEEP` of its own (the squad hurries, it does not jump).
const RX_GAP = 1.4;
const RX_LEAD = 0.12;
const ENTRY_MIN = 0.08;
const WALK_KEEP = 0.3;

/** A log entry that is a tag reaction going off (`source` is the reaction, `tags` the pair). */
function isRx(e: LogEntry): boolean {
  return e.kind === 'tag' && !!e.source && (e.tags?.length ?? 0) >= 2;
}

/** Reactions already sent up beside their tile, so each goes up once. */
const announced = new Set<string>();

/** A tag held in a fight: its stacks, and whether it is a reaction card (反应牌). */
type Held = [Tag, number, boolean];

/** The most stacks of each tag anyone on a side carries (the shield has its own bar), then the
 *  reaction cards on anyone of that side. */
function tagsOf(game: Game, snap: LogEntry['snap'], side: 'ally' | 'enemy'): Held[] {
  const out: Held[] = [];
  if (!snap) return out;
  // A fighter's stacks are numbered by the state tags, then the reaction cards, in tag order.
  heldTags(game).forEach((d, k) => {
    const tag = d.id;
    if (d.backed_by) return;
    let n = 0;
    for (const u of snap) if (u.side === side && u.alive && !u.fixture) n = Math.max(n, u.tags[k] ?? 0);
    if (n > 0) out.push([tag, n, d.family === 'reaction']);
  });
  return out;
}

/** How a tag reads on the map: its own icon in its colour; a reaction card is the gold ✦ (which
 *  card it is shows on the report and the cards, not here, so an unfound one gives nothing away). */
function pipLook(game: Game, tag: Tag): [string, string] {
  return game.content.tags.find((d) => d.id === tag)?.family === 'reaction' ? ['star', 'var(--gold)'] : [`tag-${tag}`, TAG_HEX[tag]];
}

/** Tag pips over a token: the icon in the tag's colour, one tick under it per stack; a reaction
 *  card on a dark plate. */
function Pips({ tags, x, y, drop }: { tags: Held[]; x: number; y: number; drop: (tag: Tag) => number }) {
  const W = 8;
  const x0 = x - (tags.length * W) / 2 + W / 2;
  return (
    <g pointerEvents="none" className="fx-pips">
      {tags.map(([tag, n, card], k) => {
        const px = x0 + k * W;
        const py = y - drop(tag);
        const ticks = Math.min(n, 4);
        if (card)
          return (
            <g key={tag}>
              <rect x={px - 3.5} y={py - 3.5} width={7} height={7} fill="#1b1712" stroke="var(--gold)" strokeWidth={0.75} />
              <BoardIcon id="star" x={px} y={py} size={6} color="var(--gold)" />
            </g>
          );
        return (
          <g key={tag}>
            <rect x={px - 3.5} y={py - 3.5} width={7} height={7} fill="var(--map-bg)" opacity={0.85} />
            <BoardIcon id={`tag-${tag}`} x={px} y={py} size={7} color={TAG_HEX[tag]} />
            {Array.from({ length: ticks }, (_, i) => (
              <rect key={i} x={px - ticks + i * 2} y={py + 4} width={1.5} height={1.5} fill={TAG_HEX[tag]} />
            ))}
          </g>
        );
      })}
    </g>
  );
}

/** 伤害数字的号（战斗分档）：按这一下占目标最大血量的比例，小号不加类名。 */
function dmgSize(e: LogEntry): string {
  const u = e.snap?.find((x) => x.name === e.target);
  if (!u || u.max_hp <= 0) return '';
  const r = e.amount / u.max_hp;
  return r >= DMG_BIG ? ' big' : r >= DMG_MID ? ' mid' : '';
}

/** Unit side by name in the snapshot nearest this entry. */
function sideOf(snap: LogEntry['snap'], name: string | undefined): 'ally' | 'enemy' | null {
  if (!snap || !name) return null;
  return snap.find((u) => u.name === name)?.side ?? null;
}

/** A side's health and shield as parts of one bar: past the top the whole bar is health plus
 *  shield, so both squeeze to fit. */
function hpOf(snap: LogEntry['snap'], side: 'ally' | 'enemy'): { hp: number; shield: number } {
  if (!snap) return { hp: 1, shield: 0 };
  const us = snap.filter((u) => u.side === side && !u.fixture);
  const max = us.reduce((a, u) => a + u.max_hp, 0);
  const hp = us.reduce((a, u) => a + Math.max(0, u.hp), 0);
  const shield = us.reduce((a, u) => a + (u.alive ? Math.max(0, u.shield) : 0), 0);
  const whole = Math.max(max, hp + shield);
  return whole ? { hp: hp / whole, shield: shield / whole } : { hp: 1, shield: 0 };
}

/** Health share of a side (shield left out): what its colour goes by. */
function share(snap: LogEntry['snap'], side: 'ally' | 'enemy'): number {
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

/** A trip's timeline per reaction table (`timeline` reads which entries are reactions): it never
 *  changes once the trip has set out, so it is laid out once, not every frame. */
const timelines = new WeakMap<Map<string, unknown>, Map<string, Seg[]>>();
function cachedTimeline(game: Game, view: View, s: SquadView, trip: TripView, rows: Map<string, unknown>, shown: (e: LogEntry) => boolean): Seg[] {
  let m = timelines.get(rows);
  if (!m) timelines.set(rows, (m = new Map()));
  const key = `${s.id}:${trip.start}:${trip.end}`;
  let segs = m.get(key);
  if (!segs) {
    if (m.size > 64) m.clear();
    segs = timeline(game, view, s, trip, shown);
    m.set(key, segs);
  }
  return segs;
}

/** 战况条（底栏）看的：这个小队此刻在打的那一仗，打到了哪一条（第一条还没落地时是 -1）；
 *  `wake` 是战况条下次要变的游戏时间（下一条落地、这一仗打完，或下一仗开打）。和地图回放
 *  用同一张时间表，所以两边对得上。 */
export interface LiveFight {
  tile: number;
  report: BattleReport;
  entry: number;
}
export function liveFight(game: Game, view: View, s: SquadView, rows: Map<string, unknown>): { live: LiveFight | null; wake: number } {
  const trip = s.running;
  const t = clock(game);
  if (!trip || t >= trip.end) return { live: null, wake: Infinity };
  const shown = (e: LogEntry) => e.kind === 'tag' && !!e.source && rows.has(e.source);
  const segs = cachedTimeline(game, view, s, trip, rows, shown);
  let wake = Infinity;
  for (const g of segs) {
    const f = g.fight;
    if (!f?.report || !f.play || !f.report.log.length || t >= g.t1) continue;
    if (t < g.t0) {
      wake = Math.min(wake, g.t0);
      continue;
    }
    const entry = landed(f.play, t);
    const next = entry + 1 < f.play.at.length ? f.play.at[entry + 1]! : g.t1;
    return { live: { tile: f.tile, report: f.report, entry }, wake: Math.min(next, g.t1) };
  }
  return { live: null, wake };
}

/** How long anything an entry puts on the map stays moving: its words, a reaction's clash and name. */
const ENTRY_LIVE = Math.max(WORD_SECS, RX_SECS);

/** The next game time at which this trip's picture can look different from now (`t` itself: it is
 *  moving, draw the next frame). While a squad only walks, its marker moves a whole unit at a time
 *  (positions are rounded), so it is enough to look again when it has gone one unit or reached the
 *  end of the walk. A fight, a beaten token breaking and the result word move every frame while
 *  something of theirs is alive, and wait for the next entry otherwise. */
function nextChange(segs: Seg[], t: number, start: number, end: number): number {
  // Just out of the door: the marker pops up (出击节奏).
  if (t >= start && t < start + POP_OUT) return t;
  let next = end > t ? end : Infinity;
  if (t < start) next = Math.min(next, start);
  for (const g of segs) {
    if (g.fight) {
      const tail = g.t1 + Math.max(WORD_SECS, BREAK_SECS);
      if (t >= tail) continue;
      if (t < g.t0) {
        next = Math.min(next, g.t0);
        continue;
      }
      if (t >= g.t1) return t;
      const { report, play, outcome } = g.fight;
      // Without its log the enemy's health drains with the clock; a lost fight shakes at its end.
      if (!report || !play) return t;
      if (outcome !== 'victory' && (t - g.t0) / Math.max(1e-6, g.t1 - g.t0) > 0.6) return t;
      const j = landed(play, t);
      if (j >= 0 && t < play.at[j]! + ENTRY_LIVE) return t;
      next = Math.min(next, j + 1 < play.at.length ? play.at[j + 1]! : g.t1, g.t1);
      continue;
    }
    if (t >= g.t1 || t < g.t0) {
      if (t < g.t0) next = Math.min(next, g.t0);
      continue;
    }
    const d = Math.max(Math.abs(g.to[0] - g.from[0]), Math.abs(g.to[1] - g.from[1]));
    const span = g.t1 - g.t0;
    next = Math.min(next, g.t1, d > 0 && span > 0 ? t + span / d : g.t1);
  }
  return next;
}

/** About thirty frames a second is plenty for pixel art. */
const FRAME_MS = 32;

export function FightLayer({ game, view }: { game: Game; view: View }) {
  const running = view.squads.some((s) => s.running);
  // Redrawn when something on it can have changed (`nextChange`), not every frame: a squad on a
  // long walk moves a unit every few seconds, and a frame loop costs even when nothing is drawn.
  const [, tick] = useState(0);
  const t = clock(game);
  const wake = useRef(Infinity);

  const calm = reducedMotion();
  // The reactions this layer shows (rows of the reaction table), which also set a fight's pace.
  const rows = reactionRows(useGlossary());
  // A second-stage row (研究加的) reads one card, so its entry carries that card alone.
  const shown = (e: LogEntry) => e.kind === 'tag' && !!e.source && rows.has(e.source);
  wake.current = Infinity;
  useEffect(() => {
    if (!running || wake.current === Infinity) return;
    const ms = (wake.current - clock(game)) * 1000;
    // Moving now: the next frame, at most thirty a second.
    if (ms < FRAME_MS) {
      let first = 0;
      let id = 0;
      const frame = (now: number) => {
        if (!first) first = now;
        if (now - first < FRAME_MS - 2) id = requestAnimationFrame(frame);
        else tick((x) => x + 1);
      };
      id = requestAnimationFrame(frame);
      return () => cancelAnimationFrame(id);
    }
    const id = window.setTimeout(() => tick((x) => x + 1), Math.min(ms, 60_000));
    return () => window.clearTimeout(id);
  });
  // Reactions that went off this frame; sent up beside their tile after the render.
  // A reaction going off here for the first time is named on the spot, and known everywhere from
  // then on (`noteSeen`); the engine files it in the codex when that fight is over on the trip's
  // timeline (`routes::segments`), which the replay plays it before.
  const fresh: { key: string; id: string; tile: number; name: string; effect?: string; amount?: number; tag: Tag; tags: Tag[]; second: boolean }[] = [];
  // 击倒敌人的那一下（战斗分档）：那一格炸一圈，同样每条只演一次。
  const downs: { key: string; tile: number }[] = [];
  useEffect(() => {
    for (const r of fresh) {
      if (announced.has(r.key)) continue;
      if (announced.size > 256) announced.clear();
      announced.add(r.key);
      noteSeen(game, r.id);
      fx.emit({ kind: 'reaction', tile: r.tile, name: r.name, effect: r.effect, amount: r.amount, tag: r.tag, tags: r.tags, second: r.second });
      // 反应按爽点档演出：普通反应一档（炸一圈），二段反应二档（再迸火星、棋盘一震）。只演屏幕里的仗。
      if (fx.onScreen(r.tile)) fx.emit({ kind: 'moment', tier: r.second ? 2 : 1, tile: r.tile });
    }
    for (const d of downs) {
      if (announced.has(d.key)) continue;
      announced.add(d.key);
      if (fx.onScreen(d.tile)) fx.emit({ kind: 'moment', tier: 1, tile: d.tile });
    }
  });
  const out: React.ReactNode[] = [];
  const tokens = new Map<number, React.ReactNode>();
  const figures: [number, React.ReactNode][] = [];
  const masks: React.ReactNode[] = [];
  const fighting = fightTiles(view);
  const pops: React.ReactNode[] = [];

  view.squads.forEach((s, si) => {
    const trip = s.running;
    if (!trip) return;
    const color = SQUAD_HEX[si % SQUAD_HEX.length]!;
    const segs = cachedTimeline(game, view, s, trip, rows, shown);
    wake.current = Math.min(wake.current, nextChange(segs, t, trip.start, trip.end));
    // Enemy tokens of this trip's fights: whole until beaten, then broken, then gone.
    for (const g of segs) {
      if (!g.fight) continue;
      const { tile, outcome, report, play } = g.fight;
      const [cx, cy] = center(tile);
      const enemy = view.tiles[tile]?.enemies[0]?.[0];
      if (!enemy?.ref.icon) continue;
      const { icon } = enemy.ref;
      const bust = enemyBust(enemy.ref.id);
      const won = outcome === 'victory';
      if (won && t >= g.t1) {
        const p = (t - g.t1) / BREAK_SECS;
        if (p < 1 && !calm) tokens.set(tile, <Shards key={'b' + tile} x={cx} y={cy - 11} p={p} />);
        else if (!tokens.has(tile)) tokens.set(tile, null);
        continue;
      }
      // A hit lights the token for a moment.
      let hit = 0;
      // A reaction going off on it: held still and white through the clash, then knocked about.
      let rxAge = -1;
      if (report && play && t >= g.t0 && t < g.t1) {
        const j = Math.max(0, landed(play, t));
        const e = report.log[j]!;
        if (e.amount > 0 && sideOf(e.snap, e.target) === 'enemy') hit = Math.max(0, 1 - (t - play.at[j]!) / Math.max(0.1, play.len[j]! / 2));
        for (let k = j; k >= 0; k--) {
          const age = t - play.at[k]!;
          if (age > RX_CLASH + 0.35) break;
          if (age >= 0 && shown(report.log[k]!)) {
            rxAge = age;
            break;
          }
        }
      }
      const held = rxAge >= 0 && rxAge < RX_CLASH;
      const jolt = rxAge >= RX_CLASH && !calm ? Math.round(Math.sin(t * 90) * 2.5 * (1 - (rxAge - RX_CLASH) / 0.35)) : 0;
      tokens.set(
        tile,
        <g key={'tok' + tile} data-piece-seat={`${cx},${cy}`} data-piece-label={view.tiles[tile]?.ref.name ?? String(tile)} transform={jolt ? `translate(${jolt} 0)` : undefined}>
          <g className={t >= g.t0 && t < g.t1 && !calm && !held ? 'fx-token fighting' : 'fx-token'}>
            <EnemyPiece icon={icon} bust={bust} cx={cx} cy={cy} />
            {/* a hit, and a reaction holding still, light the enemy up */}
            {hit > 0 && !calm ? <g className="fx-lit" opacity={0.6 * hit}><EnemyPiece icon={icon} bust={bust} cx={cx} cy={cy} /></g> : null}
            {held ? <g className="fx-lit" opacity={0.85}><EnemyPiece icon={icon} bust={bust} cx={cx} cy={cy} /></g> : null}
          </g>
        </g>,
      );
    }

    if (t >= trip.end) return;
    const g = segs.find((x) => t >= x.t0 && t < x.t1) ?? segs[segs.length - 1]!;
    const f = g.t1 > g.t0 ? Math.max(0, Math.min(1, (t - g.t0) / (g.t1 - g.t0))) : 1;
    let [x, y] = lerp(g.from, g.to, f);
    let allyHp: { hp: number; shield: number } | null = null;
    let allyLow = false;
    let allyTags: Held[] = [];
    let allyDrop: (tag: Tag) => number = () => 0;
    let shake = false;
    if (g.fight) {
      const { tile, outcome, report, play } = g.fight;
      const [cx, cy] = center(tile);
      const timeOf = (j: number) => play!.at[j]!;
      // The last entry that has landed: the state on the map is the state after it.
      const cur = report && play ? landed(play, t) : -1;
      const snap = cur >= 0 ? report!.log.slice(0, cur + 1).reverse().find((e) => e.snap)?.snap : undefined;
      const enemyHp = report ? hpOf(snap, 'enemy') : { hp: 1 - f, shield: 0 };
      const enemyLow = (report ? share(snap, 'enemy') : 1 - f) < 0.3;
      allyHp = report ? hpOf(snap, 'ally') : null;
      allyLow = share(snap, 'ally') < 0.3;
      // A tag that has just landed drops into place.
      const dropFor = (side: 'ally' | 'enemy') => (tag: Tag) => {
        if (calm || !report) return 0;
        for (let j = cur; j >= 0; j--) {
          const age = t - timeOf(j);
          if (age > DROP_SECS) break;
          const e = report.log[j]!;
          if (age >= 0 && e.tags?.includes(tag) && !isRx(e) && sideOf(e.snap, e.target) === side) return (1 - age / DROP_SECS) * 6;
        }
        return 0;
      };
      allyTags = tagsOf(game, snap, 'ally');
      allyDrop = dropFor('ally');
      const enemyTags = tagsOf(game, snap, 'enemy');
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
      // Under the enemy's feet: its health across the tile's front; its tags over its head.
      const [hx, hy, hw] = [cx - 10, cy + 7, 20];
      out.push(
        <g key={'hp' + s.id} pointerEvents="none">
          <Diamond cx={cx} cy={cy} cut={{ kind: 'outline', width: 1.5 }} color="--bad" className="fx-clash" />
          <rect x={hx} y={hy} width={hw} height={4} fill="var(--map-bg)" stroke="var(--rift-dk)" strokeWidth={1} />
          <rect x={hx + 1} y={hy + 1} width={Math.max(0, (hw - 2) * enemyHp.hp)} height={2} fill={enemyLow ? 'var(--bad)' : 'var(--rift-lt)'} />
          {enemyHp.shield > 0 ? <rect x={hx + 1 + (hw - 2) * enemyHp.hp} y={hy + 1} width={(hw - 2) * enemyHp.shield} height={2} fill="var(--tag-shield)" /> : null}
          {enemyTags.length ? <Pips tags={enemyTags} x={cx} y={cy - 28} drop={dropFor('enemy')} /> : null}
        </g>,
      );
      // Damage numbers and words for the entries already played.
      if (report) {
        for (let j = 0; j <= cur; j++) {
          const e = report.log[j]!;
          const age = t - timeOf(j);
          // A reaction on screen is named, found or not (see `noteSeen`).
          const found = shown(e) ? rows.get(e.source!) : undefined;
          const row = found && revealed(found);
          // Shown until the next reaction goes off, so two never sit on top of each other.
          const life = play!.life[j]!;
          if (row && age >= 0 && age <= life) {
            // Two tags meeting; a second-stage reaction is a card meeting another (two ✦).
            const [a, b] = [e.tags![0]!, e.tags![1] ?? e.tags![0]!];
            const [ia, ca] = pipLook(game, a);
            const [ib, cb] = pipLook(game, b);
            const fight = `${s.id}:${trip.start}:${tile}`;
            // Its name and what it did go up beside the tile (`Floats.tsx`): the damage it dealt,
            // else its effect as the card words it.
            const effect = e.amount > 0 ? tr('fx.float.dmg', { n: e.amount }) : (row.by ? row.effects[0] : row.effects[1] ?? row.effects[0]);
            if (age < Math.min(0.6, life)) fresh.push({ key: `${fight}:${e.id}`, id: row.id, tile, name: row.name, effect, amount: e.amount > 0 ? e.amount : undefined, tag: b, tags: [a, b], second: !!row.by });
            if (age < RX_CLASH && !calm) {
              // The two tags close in on each other; everything else holds.
              const q = age / RX_CLASH;
              const d = 12 * (1 - q * q);
              pops.push(
                <g key={`rc${s.id}:${e.id}`}>
                  <BoardIcon id={ia} x={cx - d - 2} y={cy - 12} size={10} color={ca} />
                  <BoardIcon id={ib} x={cx + d + 2} y={cy - 12} size={10} color={cb} />
                </g>,
              );
            } else if (!calm && age < RX_CLASH + 0.5) {
              // Then two rings burst out from the tile.
              const q = (age - RX_CLASH) / 0.5;
              pops.push(
                <g key={`rb${s.id}:${e.id}`}>
                  <rect x={cx - 8 - q * 16} y={cy - 18 - q * 16} width={16 + q * 32} height={16 + q * 32} fill="none" stroke={ca} strokeWidth={2.5 * (1 - q)} />
                  <rect x={cx - 8 - q * 10} y={cy - 18 - q * 10} width={16 + q * 20} height={16 + q * 20} fill="none" stroke={cb} strokeWidth={2.5 * (1 - q)} />
                </g>,
              );
            }
          }
          if (age < 0 || age > WORD_SECS) continue;
          const jit = ((e.id * 37) % 11) - 5;
          const side = sideOf(e.snap, e.target);
          if (e.kind === 'death' && side === 'enemy' && age < 0.6) downs.push({ key: `${s.id}:${trip.start}:${tile}:d${e.id}` , tile });
          const rise = calm ? 0 : Math.min(1, age / POP_SECS) * 12;
          const fade = Math.max(0, 1 - age / (e.kind === 'reaction' ? WORD_SECS : POP_SECS));
          if (e.kind === 'reaction') {
            const name = game.content.skills.find((k) => k.id === e.source)?.ref.name;
            if (name)
              pops.push(
                <text key={`w${s.id}:${e.id}`} className="fx-word react" x={cx} y={cy - 28 - rise} textAnchor="middle" opacity={fade}>
                  {name}
                </text>,
              );
          }
          if (e.amount > 0 && age <= POP_SECS && ['action', 'dot', 'extra', 'reaction', 'facility'].includes(e.kind)) {
            const onEnemy = side === 'enemy';
            const [px, py] = onEnemy ? [cx + jit, cy - 16] : [x - jit, y - 8];
            pops.push(
              <text key={`d${s.id}:${e.id}`} className={'fx-dmg ' + (onEnemy ? 'enemy' : 'ally') + dmgSize(e)} x={px} y={py - rise} textAnchor="middle" opacity={fade}>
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
              <text key={`t${s.id}:${e.id}`} className="fx-word tag" x={(onEnemy ? cx : x) + 10} y={(onEnemy ? cy - 12 : y) + 5 - rise} fill={TAG_HEX[tag]} opacity={fade}>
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
          y={cy - 28 - (calm ? 0 : Math.min(1, age / 0.35) * 8)}
          textAnchor="middle"
          opacity={Math.min(1, (WORD_SECS - age) / 0.4)}
        >
          {OUTCOME_NAMES[h.fight.outcome]}
        </text>,
      );
    }
    if (shake && !calm) x += Math.sin(t * 70) * 2.5;
    x = Math.round(x);
    y = Math.round(y);
    // 每一站打完盖一个章（赢打勾、输打叉），留到这一趟回家；刚盖下时大一号。赢了的那一站，战利品
    // 从敌人头上跳到小队身上，之后小队背着它走（回到家再飞进资源牌，App.tsx）。
    const best = resKeys().reduce<string | null>((a, k) => ((trip.loot[k] ?? 0) > (a ? (trip.loot[a] ?? 0) : 0) ? k : a), null);
    let carried = false;
    for (const h of segs) {
      if (!h.fight || t < h.t1) continue;
      const [cx, cy] = center(h.fight.tile);
      const won = h.fight.outcome === 'victory';
      const age = t - h.t1;
      const big = !calm && age < STAMP_SECS ? 2 - Math.floor((age / STAMP_SECS) * 2) / 2 : 1;
      const [sx, sy] = [cx + 11, cy - 20];
      out.push(
        <g key={`st${s.id}:${h.fight.tile}`} className="fx-stamp" transform={big !== 1 ? `translate(${sx} ${sy}) scale(${big}) translate(${-sx} ${-sy})` : undefined}>
          <rect x={sx - 5} y={sy - 5} width={10} height={10} fill="var(--map-token)" stroke={won ? 'var(--gold)' : 'var(--bad)'} strokeWidth={1.5} />
          <BoardIcon id={won ? 'check' : 'close'} x={sx} y={sy} size={8} color={won ? 'var(--good)' : 'var(--bad)'} />
        </g>,
      );
      if (!won || !best) continue;
      if (calm || age >= HOP_SECS) {
        carried = true;
        continue;
      }
      const q = Math.ceil((age / HOP_SECS) * 4) / 4;
      const [hx, hy] = lerp([cx, cy - 16], [x + 8, y - 10], q);
      pops.push(<BoardIcon key={`hop${s.id}:${h.fight.tile}`} id={resIcon(best)} x={Math.round(hx)} y={Math.round(hy - Math.sin(q * Math.PI) * 12)} size={10} />);
    }
    const popAge = t - trip.start;
    const pop = !calm && popAge >= 0 && popAge < POP_OUT ? 1 + 0.5 * (1 - Math.floor((popAge / POP_OUT) * 3) / 3) : 1;
    const bust = squadBust(view.operatives.find((o) => o.id === s.members[0]));
    const marker = bust && artFor(bust);
    // 小队画在棋盘上面：站在它前面几格的建筑、敌人挡住它的那部分要挖掉，前后才对
    const front = frontSprites(view.tiles, center, x, y, fighting);
    const mask = front.length ? `sqmask-${s.id}` : undefined;
    if (mask)
      masks.push(
        <mask key={mask} id={mask} maskUnits="userSpaceOnUse" x={x - 40} y={y - 70} width={80} height={100}>
          <rect x={x - 40} y={y - 70} width={80} height={100} fill="#fff" />
          {front.map((f, k) => (
            <MaskSprites key={k} list={f.list} cx={f.cx} cy={f.cy} />
          ))}
        </mask>,
      );
    figures.push([
      y,
      <g key={'m' + s.id} pointerEvents="none" className="fx-marker" data-piece-seat={`${x},${y}`} data-piece-label={s.ref.name} mask={mask && `url(#${mask})`}>
        {/* 刚出发时弹出来：缩放套在里面一层，外层只留棋子的落点（巡检按它量底座） */}
        <g transform={pop !== 1 ? `translate(${x} ${y}) scale(${pop}) translate(${-x} ${-y})` : undefined}>
        {marker ? (
          <>
            {/* 和敌人棋子同一个样子（半身像连底座），小队的颜色画成脚下一圈 */}
            <ellipse cx={x} cy={y + PIECE_FOOT - 2} rx={12} ry={5} fill="none" stroke={color} strokeWidth={2} />
            <Px url={marker.url} x={x - marker.w / 2} y={y + PIECE_FOOT - marker.h} w={marker.w} h={marker.h} />
          </>
        ) : (
          <>
            <rect x={x - 8} y={y - 8} width={16} height={16} fill="var(--map-token)" stroke={color} strokeWidth={2} />
            <BoardIcon id="squad" x={x} y={y} size={12} />
          </>
        )}
        {allyHp !== null ? (
          <>
            <rect x={x - 7} y={y + 8} width={14} height={4} fill="var(--sunk)" />
            <rect x={x - 6} y={y + 9} width={Math.max(0, 12 * allyHp.hp)} height={2} fill={allyLow ? 'var(--bad)' : 'var(--good)'} />
            {allyHp.shield > 0 ? <rect x={x - 6 + 12 * allyHp.hp} y={y + 9} width={12 * allyHp.shield} height={2} fill="var(--tag-shield)" /> : null}
          </>
        ) : null}
        {allyTags.length ? <Pips tags={allyTags} x={x} y={y - 13} drop={allyDrop} /> : null}
        {(streaks.get(s.id) ?? 0) >= 2 ? (
          <text className="fx-streak" x={x - 9} y={y - 9} textAnchor="end">
            {tr('fx.streak_badge', { n: streaks.get(s.id)! })}
          </text>
        ) : null}
        {carried && best ? (
          <g className="fx-carry">
            <rect x={x + 4} y={y - 14} width={10} height={10} fill="var(--map-token)" stroke="var(--gold)" strokeWidth={1} />
            <BoardIcon id={resIcon(best)} x={x + 9} y={y - 9} size={8} />
          </g>
        ) : null}
        </g>
      </g>,
    ]);
  });
  // 敌人和小队按落脚点从后往前画
  for (const [tile, node] of tokens) figures.push([center(tile)[1], node]);
  figures.sort((a, b) => a[0] - b[0]);

  return (
    <g className="fight-layer" pointerEvents="none">
      {masks.length ? <defs>{masks}</defs> : null}
      {figures.map((f) => f[1])}
      {out}
      {pops}
    </g>
  );
}

/** A beaten enemy token flying apart in four pieces. */
function Shards({ x, y, p }: { x: number; y: number; p: number }) {
  const d = p * 10;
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
        <rect key={k} x={x + sx * (3 + d) - 3} y={y + sy * (3 + d) - 3} width={6} height={6} fill={k % 2 ? 'var(--rift-lt)' : 'var(--map-token)'} stroke="var(--rift-dk)" strokeWidth={1} />
      ))}
      <rect x={x - 9 - d} y={y - 1} width={18 + d * 2} height={2} fill="var(--hazard)" opacity={o} />
    </g>
  );
}
