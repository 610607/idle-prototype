// 反应飘字 (docs/design-v2-one-vocabulary.md, 交互引导与视觉反馈补充约定 3): a reaction that goes
// off on the map rises from beside its tile as a line of small text (the reaction's name and what
// it did) and fades. Several on one tile in a short while go up one after another at a fixed
// interval, never on top of each other; the same reaction still waiting its turn on that tile
// counts up instead of queueing again. The words never take a tap (the layer ignores the
// pointer), hide while a route or a building is being planned, and can be switched off in the menu.
//
// Fights send their reactions as they play back (`Fight.tsx`); the city's three occasions (同格,
// 相邻, 叠到门槛) have no event of their own, so the board compares two views: a 邻格联动 that was not
// there before, a building put on a plot that used to be that building, a district's 专精 reaching
// a new tier.
import { useEffect, useLayoutEffect, useRef, useState, useSyncExternalStore, type RefObject } from 'react';
import { sameGame, type Game } from '../engine/client';
import type { Glossary, GlossaryRow, Tag, View } from '../types';
import { t } from '../i18n';
import { fx, reducedMotion, type FxEvent } from './Fx';
import { TAG_HEX, useCtx } from './common';
import { useGlossary } from './Term';

// ---- the switch in the menu (this device only) ----

const KEY = 'idle-proto/v1/rx-floats';
const subs = new Set<() => void>();
function readOn(): boolean {
  try {
    return localStorage.getItem(KEY) !== '0';
  } catch {
    return true;
  }
}
let on = readOn();
export function setFloatsOn(next: boolean) {
  on = next;
  try {
    if (next) localStorage.removeItem(KEY);
    else localStorage.setItem(KEY, '0');
  } catch {
    // Not remembered on this device; the switch still holds for this visit.
  }
  subs.forEach((f) => f());
}
export function useFloatsOn(): boolean {
  return useSyncExternalStore(
    (f) => {
      subs.add(f);
      return () => subs.delete(f);
    },
    () => on,
  );
}

// ---- reaction rows by id, from the glossary ----

const rowsOf = new WeakMap<Glossary, Map<string, GlossaryRow>>();
/** The reaction table rows of this game, by reaction id (names are "？？？" until found). */
export function reactionRows(g: Glossary): Map<string, GlossaryRow> {
  let m = rowsOf.get(g);
  if (!m) {
    m = new Map();
    for (const x of g.terms) if (x.kind === 'reaction' && x.row) m.set(x.row.id, x.row);
    rowsOf.set(g, m);
  }
  return m;
}

/** What a row did, short: its effects in one line (a combat row's first effect is what it used up). */
function rowEffect(row: GlossaryRow): string | undefined {
  // A base combat row's first effect is what it used up; a second-stage row (研究加的) uses nothing up.
  if (row.at === 'target') return row.by ? row.effects[0] : (row.effects[1] ?? row.effects[0]);
  return row.effects.length ? row.effects.join(t('fx.float.sep')) : undefined;
}

type Rise = Extract<FxEvent, { kind: 'reaction' }>;

/** The city's reactions that came into force between two views of the same game. */
function cityRises(prev: View, next: View, g: Glossary): Rise[] {
  const rows = [...reactionRows(g).values()];
  const out: Rise[] = [];
  const writes = (usage: string | undefined) => g.carries[`facility.${usage}`]?.writes ?? [];
  const rise = (tile: number, row: GlossaryRow) => out.push({ kind: 'reaction', tile, name: row.name, effect: rowEffect(row), tag: row.tags[row.tags.length - 1] });
  const changed = (i: number) => prev.tiles[i]?.usage_ref?.id !== next.tiles[i]?.usage_ref?.id || prev.tiles[i]?.usage_state !== next.tiles[i]?.usage_state;
  // A pair that works on each other goes up once, over the first of the two.
  const pairs = new Set<string>();
  for (const tile of next.tiles) {
    const before = prev.tiles[tile.i];
    if (!tile.owned || !before) continue;
    // 同格: a building put on a plot that used to be this very building.
    if ((tile.former_housing ? tile.usage_state === 'housing' : tile.former_ref && tile.former_ref.id === tile.usage_ref?.id) && changed(tile.i)) for (const row of rows) if (row.at === 'tile') rise(tile.i, row);
    // 相邻: a link this building did not have before.
    for (const l of tile.links ?? []) {
      if (!changed(tile.i) && !changed(l.near) && before.links?.some((x) => x.near === l.near)) continue;
      const mine = writes(tile.usage_ref?.id);
      const theirs = writes(next.tiles[l.near]?.usage_ref?.id);
      const row = rows.find((r) => {
        if (r.at !== 'adjacent') return false;
        const [a, b = a] = r.tags as [Tag, Tag?];
        return mine.includes(a) && theirs.includes(b!);
      });
      const pair = `${row?.id}:${Math.min(tile.i, l.near)}:${Math.max(tile.i, l.near)}`;
      if (row && !pairs.has(pair)) {
        pairs.add(pair);
        rise(tile.i, row);
      }
    }
  }
  // 叠到门槛: a district's 专精 reaching a tier it did not have.
  for (const d of next.districts ?? []) {
    const was = prev.districts?.find((x) => x.id === d.id);
    for (const sp of d.specialty ?? []) {
      const tier = was?.specialty?.find((x) => x.id === sp.id)?.tier ?? 0;
      if (sp.tier <= tier) continue;
      const card = g.terms.find((x) => x.id === `tag.${sp.id}`);
      const row = card?.groups?.find((x) => x.at === 'stacked')?.rows[sp.tier - 1];
      if (!row) continue;
      // Over the building that did it, else any building of the district carrying the tag.
      const carrying = d.tiles.filter((i) => writes(next.tiles[i]?.usage_ref?.id).includes(sp.id));
      const at = carrying.find(changed) ?? carrying[0] ?? d.tiles[0];
      if (at !== undefined) rise(at, row);
    }
  }
  return out;
}

// ---- the layer ----

/** Between two words rising from one tile; at the rise speed below that is one line apart. */
const STAGGER_MS = 800;
/** How long one word takes to rise and fade. */
const LIFE_MS = 2400;

interface Float {
  id: number;
  tile: number;
  name: string;
  effect?: string;
  /** The damage it dealt, summed over the times counted in `n`. */
  amount?: number;
  tag?: Tag;
  /** 战斗里的反应（战斗分档）：相撞的两个标签，画成牌匾；`second` 是二段反应。 */
  tags?: string[];
  second?: boolean;
  /** When it starts rising (ms, `performance.now`). */
  at: number;
  /** Its delay when it was put up: fixed, so a redraw never restarts it. */
  delay: number;
  /** The same reaction again on this tile before this one started. */
  n: number;
}

/** Board-only: words over the scrolling map, clipped to it. `point` is a tile centre on screen. */
export function BoardFloats({ scrollRef, point, half }: { scrollRef: RefObject<HTMLDivElement | null>; point: (tile: number) => { x: number; y: number } | null; half: number }) {
  const { game, view, plan, placing } = useCtx();
  const enabled = useFloatsOn();
  const hidden = !enabled || !!plan || !!placing;
  const g = useGlossary();
  const [list, setList] = useState<Float[]>([]);
  const [, redraw] = useState(0);
  const seq = useRef(0);
  const hiddenRef = useRef(hidden);
  hiddenRef.current = hidden;

  // Planning or switched off: what is up goes at once.
  useEffect(() => {
    if (hidden) setList([]);
  }, [hidden]);

  useEffect(() => {
    const add = (e: FxEvent) => {
      if (e.kind !== 'reaction' || hiddenRef.current) return;
      const now = performance.now();
      setList((l) => {
        const live = l.filter((f) => f.at + LIFE_MS > now);
        const waiting = live.find((f) => f.tile === e.tile && f.name === e.name && f.at > now);
        // The same one again while it waits: one word, its count up and its damage the sum of
        // both ("短路×2 −24" is what the two did together).
        if (waiting)
          return live.map((f) => {
            if (f !== waiting) return f;
            const amount = f.amount !== undefined || e.amount !== undefined ? (f.amount ?? 0) + (e.amount ?? 0) : undefined;
            return { ...f, n: f.n + 1, amount, effect: amount !== undefined ? t('fx.float.dmg', { n: amount }) : f.effect };
          });
        const last = Math.max(now, ...live.filter((f) => f.tile === e.tile).map((f) => f.at + STAGGER_MS));
        return [...live, { id: ++seq.current, tile: e.tile, name: e.name, effect: e.effect, amount: e.amount, tag: e.tag, tags: e.tags, second: e.second, at: last, delay: last - now, n: 1 }];
      });
    };
    return fx.on(add);
  }, []);

  // Drop the words that are done.
  useEffect(() => {
    if (!list.length) return;
    const end = Math.min(...list.map((f) => f.at + LIFE_MS));
    const id = window.setTimeout(() => setList((l) => l.filter((f) => f.at + LIFE_MS > performance.now() + 16)), Math.max(16, end - performance.now() + 20));
    return () => window.clearTimeout(id);
  }, [list]);

  // The city's reactions: compare each new view with the last one of the same game.
  const last = useRef<{ game: Game; view: View } | null>(null);
  useEffect(() => {
    const was = last.current;
    last.current = { game, view };
    // Another game loaded in place (a scene, an imported save): nothing came into force.
    if (!was || was.game !== game || !sameGame(was.view, view) || was.view.revision === view.revision || view.phase !== 'active' || was.view.phase !== 'active') return;
    for (const r of cityRises(was.view, view, g)) fx.emit(r);
  }, [game, view, g]);

  // Follow the map while it pans.
  useEffect(() => {
    const el = scrollRef.current;
    if (!el || !list.length) return;
    const on = () => redraw((x) => x + 1);
    el.addEventListener('scroll', on, { passive: true });
    window.addEventListener('resize', on);
    return () => {
      el.removeEventListener('scroll', on);
      window.removeEventListener('resize', on);
    };
  }, [scrollRef, list.length]);

  const el = scrollRef.current;
  if (hidden || !list.length || !el) return null;
  const box = el.getBoundingClientRect();
  const calm = reducedMotion();
  return (
    <div className="rx-floats" aria-hidden style={{ left: el.offsetLeft, top: el.offsetTop, width: el.clientWidth, height: el.clientHeight }}>
      {list.map((f) => {
        const p = point(f.tile);
        if (!p) return null;
        return <Word key={f.id} f={f} x={p.x - box.left} y={p.y - box.top - half} width={el.clientWidth} calm={calm} />;
      })}
    </div>
  );
}

/** One word, kept inside the map's width (it moves in from an edge rather than spill over it). */
function Word({ f, x, y, width, calm }: { f: Float; x: number; y: number; width: number; calm: boolean }) {
  const ref = useRef<HTMLDivElement>(null);
  const [w, setW] = useState(0);
  useLayoutEffect(() => {
    if (ref.current) setW(ref.current.offsetWidth);
  }, [f.name, f.effect, f.n]);
  const left = Math.max(2, Math.min(width - w - 2, x - w / 2));
  return (
    <div
      ref={ref}
      className={'rx-float' + (f.tags?.length ? ' plaque' + (f.second ? ' second' : '') : '') + (calm ? ' calm' : '')}
      style={{ left, top: Math.max(2, y - 16), animationDelay: `${f.delay}ms`, animationDuration: `${LIFE_MS}ms`, visibility: w ? undefined : 'hidden', ['--rx' as string]: f.tag ? TAG_HEX[f.tag] : undefined }}
    >
      {f.tags?.length
        ? f.tags.map((tg, k) => <span key={k} className="rx-float-tag" style={{ background: TAG_HEX[tg as Tag] ?? 'var(--gold)' }} />)
        : null}
      <span className="rx-float-name">{f.n > 1 ? t('fx.float.times', { name: f.name, n: f.n }) : f.name}</span>
      {f.effect ? <span className="rx-float-effect">{f.effect}</span> : null}
    </div>
  );
}
