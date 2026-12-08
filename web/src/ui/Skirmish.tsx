import { useEffect, useRef, useSyncExternalStore } from 'react';
import { t, type Key } from '../i18n';
import { Icon } from '../icons';
import { Cost, Page, useCtx } from './common';
import { BattleReport as BattleReportView } from './BattleReport';
import { CharPage, OpSheet } from './Sheets';
import { type BoardFx, SkirmishBoard, STEP_MS, type Talk } from './SkirmishBoard';
import { chatEmotes, emote } from './emotes';
import { BEAT_MS, reducedMotion } from './Fx';
import { ClassPortrait } from './Portrait';

// 小地图里随时能切回大地图看（设计者 12-06）：只是网页换个画面。引擎那边进了任务以后，家只在小地图
// 每走一步时推进，所以切出去看时小地图和家都停着，切回来接着走。任务结束（小地图没了）时复位。
let lookingHome = false;
const lookSubs = new Set<() => void>();
export function setLookingHome(on: boolean) {
  if (lookingHome === on) return;
  lookingHome = on;
  lookSubs.forEach((f) => f());
}
export function useLookingHome(): boolean {
  return useSyncExternalStore(
    (f) => {
      lookSubs.add(f);
      return () => lookSubs.delete(f);
    },
    () => lookingHome,
  );
}
import { RefChip, resRef } from './Term';
import { tn } from '../i18n';
import { useState } from 'react';
import { resIcon, resName, resWith } from '../resources';
import type { BattleReport, Ref, Resources, SkirmishKit, SkirmishView, SkirmishWare, View } from '../types';
import { Badge, Button, Empty, ListButton, ListRow, MoreKey, MoreSheet, NavKey, PrimaryKey, Section, Tabs } from './kit';
import { OpRow } from './Panels';

/** 进小地图带几瓶血瓶：默认 `balance.potion_carry`，家里不够就带全部。 */
export function defaultPotions(view: View, carry: number): number {
  const have = view.resources[resWith('potion')] ?? 0;
  return Math.max(0, Math.min(have, carry));
}

/** 进小地图前选带几瓶血瓶，旁边能用药品再做一瓶（#288）。`n`/`setN` 由调用的地方管。 */
export function PotionPicker({ n, setN }: { n: number; setN: (n: number) => void }) {
  const { view, game, run } = useCtx();
  const have = view.resources[resWith('potion')] ?? 0;
  const med = view.resources[resWith('healing')] ?? 0;
  const cost = game.balance.potion_medicine;
  return (
    <div className="row wrap small" style={{ gap: 6, alignItems: 'center' }}>
      <span>{tn('errands.potion.carry', { n, have, potion: <RefChip r={resRef(resWith('potion'))} compact /> })}</span>
      <Button small disabled={n <= 0} onClick={() => setN(n - 1)} aria-label={t('errands.potion.less')}>
        −
      </Button>
      <Button small disabled={n >= have} onClick={() => setN(n + 1)} aria-label={t('errands.potion.more')}>
        +
      </Button>
      <Button small disabled={med < cost} onClick={() => run({ cmd: 'brew', n: 1 }, t('errands.potion.brewed'))}>
        {t('errands.potion.brew')}
      </Button>
      <span className="muted">{tn('errands.potion.brew_cost', { cost, medicine: <RefChip r={resRef(resWith('healing'))} compact /> })}</span>
    </div>
  );
}

/** 进小地图带的道具（`kits.json`）：默认每种家里有的各带一件，血瓶和每种道具各占一格，至多 `bag_slots` 格。 */
export function defaultKit(view: View, kits: { id: string }[], slots: number, potions: number): [string, number][] {
  const out: [string, number][] = [];
  for (const k of kits) {
    if (out.length + (potions > 0 ? 1 : 0) >= slots) break;
    if ((view.resources[k.id] ?? 0) > 0) out.push([k.id, 1]);
  }
  return out;
}

/** 选道具的状态：没动过就跟着默认值走。 */
export function useKit(potions: number): [[string, number][], (k: [string, number][]) => void] {
  const { view, game } = useCtx();
  const [kit, setKit] = useState<[string, number][] | null>(null);
  const value = (kit ?? defaultKit(view, game.content.kits, game.balance.bag_slots, potions)).map(([id, n]) => [id, Math.min(n, view.resources[id] ?? 0)] as [string, number]).filter(([, n]) => n > 0);
  return [value, setKit];
}

/** 挑道具进背包：每种道具一行（家里有几件、带几件、做一件花多少），背包格数写在头上。 */
export function KitPicker({ kit, setKit, potions }: { kit: [string, number][]; setKit: (k: [string, number][]) => void; potions: number }) {
  const { view, game, run } = useCtx();
  const slots = game.balance.bag_slots;
  const used = kit.length + (potions > 0 ? 1 : 0);
  const set = (id: string, n: number) => {
    const rest = kit.filter(([i]) => i !== id);
    setKit(n > 0 ? [...kit.map(([i, m]) => [i, i === id ? n : m] as [string, number]), ...(kit.some(([i]) => i === id) ? [] : [[id, n] as [string, number]])] : rest);
  };
  return (
    <div className="stack small" style={{ gap: 4 }}>
      <span className="muted">{t('errands.kit.head', { n: used, cap: slots })}</span>
      {game.content.kits.map((k) => {
        const have = view.resources[k.id] ?? 0;
        const n = kit.find(([i]) => i === k.id)?.[1] ?? 0;
        const full = n === 0 && used >= slots;
        const afford = Object.entries(k.cost).every(([r, c]) => (view.resources[r] ?? 0) >= c);
        return (
          <div key={k.id} className="row wrap" style={{ gap: 6, alignItems: 'center' }}>
            <span className="grow">{tn('errands.kit.line', { item: <RefChip r={resRef(k.id)} compact />, n, have })}</span>
            <Button small disabled={n <= 0} onClick={() => set(k.id, n - 1)} aria-label={t('errands.potion.less')}>
              −
            </Button>
            <Button small disabled={n >= have || full} onClick={() => set(k.id, n + 1)} aria-label={t('errands.potion.more')}>
              +
            </Button>
            <Button small disabled={!afford} onClick={() => run({ cmd: 'make_kit', item: k.id, n: 1 }, t('errands.kit.made', { name: resName(k.id) }))}>
              {t('errands.kit.make')}
            </Button>
            <Cost cost={k.cost} />
          </div>
        );
      })}
    </div>
  );
}

/** 选瓶数的状态：没动过就跟着默认值走（库存变了也跟上）。 */
export function usePotions(): [number, (n: number) => void] {
  const { view, game } = useCtx();
  const [n, setN] = useState<number | null>(null);
  const have = view.resources[resWith('potion')] ?? 0;
  const value = Math.min(n ?? defaultPotions(view, game.balance.potion_carry), have);
  return [Math.max(0, value), setN];
}

/** 切回家看时，地图下方那一条：任务还开着、家停着，点它回小地图。 */
export function SkirmishBackLine() {
  const { view } = useCtx();
  const on = view.missions?.on;
  const looking = useLookingHome();
  if (!on?.skirmish || !looking) return null;
  return (
    <Button variant="primary" className="sk-back" onClick={() => setLookingHome(false)}>
      <Icon id="route" size={16} />
      <span className="ellipsis">{t('now.mission_back', { name: on.name })}</span>
    </Button>
  );
}


/** 小地图格子的名字，和引擎 `Grid::label` 一样：列字母 + 行号。 */
function cellLabel(sk: SkirmishView, c: number): string {
  return String.fromCharCode(65 + (c % sk.w)) + String(Math.floor(c / sk.w) + 1);
}

// 小地图的消息记录：每一趟一份，按局面前后的变化写（走到哪、打了谁、谁掉了多少血、谁喝了血瓶）。
// 只是把引擎给的局面翻成一行一行的话，不存档；刷新页面后从空的开始。
/** `minor`：走到哪、原地待机这类每回合都有的事，不上操作条。 */
/** `big`：镇上改了谁的标签、有人被押走这类事（按住待机时遇上就停）。 */
type LogLine = { key: string; text: string; tone?: 'good' | 'bad'; fight?: number; step?: number; chat?: boolean; minor?: boolean; big?: boolean };
const logs = new Map<string, LogLine[]>();
let cacheOwner: unknown = null;
// 观察模式一步能冒好几件事，记录要留得多些
const LOG_KEEP = 300;
/** 镇上的事和最近这么多行里的一句一字不差时不再记。 */
const CHAT_DEDUP = 30;
/** 强行动手时最多追几趟。 */
const CHARGE_TRIES = 4;

function logOf(id: string): LogLine[] {
  let l = logs.get(id);
  if (!l) logs.set(id, (l = []));
  return l;
}
/** 这一格的地形：叫什么、在这里开打时谁开场挂什么（没有地形时不画）。 */
/** 这一格上扔着的道具：哪一种、到第几回合为止。 */
function markLine(sk: SkirmishView, cell: number) {
  const ms = sk.marks?.filter((m) => m.cell === cell) ?? [];
  if (!ms.length) return null;
  return (
    <>
      {ms.map((m) => (
        <span key={m.item} className="small">
          {tn(m.until ? 'errands.kit.mark_until' : 'errands.kit.mark', { item: <RefChip r={resRef(m.item)} compact />, n: m.until ?? 0 })}
        </span>
      ))}
    </>
  );
}

function terrainLine(sk: SkirmishView, cell: number) {
  const id = sk.terrain?.[cell];
  const d = id ? sk.terrains?.find((x) => x.id === id) : undefined;
  if (!d) return sk.lit?.[cell] ? <span className="small">{t('errands.sk.lit')}</span> : null;
  return (
    <span className="small row wrap" style={{ gap: 4, alignItems: 'center' }}>
      <strong>{t('errands.sk.terrain_head', { name: t(`errands.sk.terrain.${d.id}` as Key) })}</strong>
      {d.both.length ? (
        <>
          {t('errands.sk.terrain_both')}
          {d.both.map(([r, n], k) => (
            <span key={'b' + k} className="row" style={{ gap: 2, alignItems: 'center' }}>
              {t('errands.sk.terrain_n', { n })}
              <RefChip r={r} compact />
            </span>
          ))}
        </>
      ) : null}
      {d.light ? <>{t('errands.sk.terrain_light', { n: d.light })}</> : null}
      {d.own.length ? (
        <>
          {t('errands.sk.terrain_own')}
          {d.own.map(([r, n], k) => (
            <span key={'o' + k} className="row" style={{ gap: 2, alignItems: 'center' }}>
              {t('errands.sk.terrain_n', { n })}
              <RefChip r={r} compact />
            </span>
          ))}
        </>
      ) : null}
    </span>
  );
}

function diffLog(prev: SkirmishView | null, next: SkirmishView, potion: string): LogLine[] {
  const out: LogLine[] = [];
  const step = next.steps;
  if (prev && prev.at === null && next.at !== null) out.push({ key: 'e', text: t('errands.sk.log.enter', { step, at: cellLabel(next, next.at) }), minor: true });
  else if (prev && next.at !== null && prev.at !== next.at && !(next.last_fight && next.last_fight.step === step && next.last_fight.step !== prev.last_fight?.step))
    out.push({ key: 'w', text: t('errands.sk.log.walk', { step, at: cellLabel(next, next.at) }), minor: true });
  const f = next.last_fight;
  if (f && (!prev?.last_fight || prev.last_fight.step !== f.step)) {
    // 一趟路上打了不止一仗时只记得最后一仗：按前后少了几组写，免得和顶上的“剩几队”对不上
    const killed = prev ? next.groups.filter((g, k) => g.foe && !g.alive && prev.groups[k]?.alive).length : 0;
    out.push({ key: 'f', text: t(f.won ? 'errands.sk.log.won' : 'errands.sk.log.lost', { step: f.step, at: f.label, n: Math.max(f.groups, killed) }), tone: f.won ? 'good' : 'bad', fight: f.step });
  }
  // 用掉的道具：投掷的算一回合，对人用的不算。
  const used = prev ? (prev.kit ?? []).filter((k) => (next.kit?.find((x) => x.id === k.id)?.n ?? 0) < k.n) : [];
  used.forEach((k) => out.push({ key: 'u' + k.id, text: t(next.steps > (prev?.steps ?? 0) ? 'errands.sk.log.use' : 'errands.sk.log.use_free', { step, name: resName(k.id) }) }));
  if (prev && prev.at !== null && next.at === prev.at && next.steps > prev.steps && !used.length && !(f && f.step === step && prev.last_fight?.step !== f.step))
    out.push({ key: 'z', text: t('errands.sk.log.wait', { step }), minor: true });
  if (prev)
    next.groups.forEach((g, k) => {
      if (g.alive && g.roused && !prev.groups[k]?.roused) out.push({ key: 'r' + k, text: t('errands.sk.log.roused', { step, n: k + 1 }), tone: 'bad' });
    });
  // 镇上的事：新添的每一件写一行。
  if (prev)
    (next.chatter ?? []).slice(prev.chatter?.length ?? 0).forEach((c, k) => {
      out.push({ key: 'c' + k, text: t('errands.sk.log.chat', { step: c.step, text: c.text }), step: c.step, chat: true, big: !!(c.changes?.length || c.left?.length) });
    });
  // 敌人互打：新添的每一仗写一行（谁和谁、谁赢了）。
  if (prev)
    (next.brawls ?? []).slice(prev.brawls?.length ?? 0).forEach((b, k) => {
      out.push({ key: 'b' + k, text: t('errands.sk.log.brawl', { step: b.step, a: b.a + 1, b: b.b + 1, w: b.winner + 1, at: b.label }), step: b.step });
    });
  if (prev) {
    const hurt: string[] = [];
    for (const p of next.party) {
      const q = prev.party.find((x) => x.id === p.id);
      if (!q) continue;
      if (p.down && !q.down) out.push({ key: 'd' + p.id, text: t('errands.sk.log.down', { name: p.name }), tone: 'bad' });
      else if (p.hp < q.hp) hurt.push(t('errands.sk.log.hurt', { name: p.name, d: q.hp - p.hp }));
      else if (p.hp > q.hp && next.potions < prev.potions) out.push({ key: 'h' + p.id, text: t('errands.sk.log.drink', { name: p.name, potion, hp: p.hp - q.hp }), tone: 'good' });
    }
    if (hurt.length) out.push({ key: 'x', text: t('errands.sk.log.hurt_line', { step, who: hurt.join(t('errands.sk.log.sep')) }), tone: 'bad' });
  }
  return out.map((l) => ({ ...l, step: l.step ?? (l.fight !== undefined ? l.fight : step) }));
}

/** 镇上的事在头顶冒的字：碰面、说话是“…”，交易“$”，传话“!”，起疑“?”。 */
const TALK_GLYPH: Record<string, string> = { met: '…', talk: '…', trade: '$', rumor: '!', doubt: '?' };

/** 这一回合镇上的事，画成头顶的气泡：一件接一件冒，头一件等三拍，往后每件少半拍，最短一拍（12-06 定的连锁节奏）。 */
function talkFx(sk: SkirmishView): Talk[] {
  const now = (sk.chatter ?? []).filter((c) => c.step === sk.steps && c.a !== undefined).slice(-TALK_MAX);
  let at = 0;
  const out: Talk[] = now.map((c, k) => {
    const delay = at;
    at += Math.max(BEAT_MS, BEAT_MS * 3 - (k * BEAT_MS) / 2);
    const glyph = TALK_GLYPH[c.kind] ?? '…';
    const img = chatEmotes(c.row, c.kind);
    return { a: c.a, b: c.b, glyph, reply: c.kind === 'met' || c.kind === 'talk' ? glyph : undefined, img: img.a, replyImg: img.b, delay };
  });
  // 敌人之间这一回合打起来的：赢的那组头上冒打架泡。
  (sk.brawls ?? [])
    .filter((b) => b.step === sk.steps)
    .forEach((b) => {
      out.push({ a: b.winner, b: b.winner === b.a ? b.b : b.a, glyph: '!', img: emote('fight'), delay: at });
      at += BEAT_MS * 2;
    });
  return out;
}
/** 说完话以后变了什么：他的话带来的标签得失（谁 +某某），和同一回合由它引起的事（连锁），一行一件，最多三行。 */
function talkResults(sk: SkirmishView, from: number): string[] {
  const all = sk.chatter ?? [];
  const said = all[from];
  if (!said) return [];
  const name = (k: number) => sk.groups[k]?.name ?? '';
  const out = (said.changes ?? []).map((c) => t('errands.sk.talk_change', { who: name(c.who), tag: t(c.gain ? 'errands.sk.float_gain' : 'errands.sk.float_lose', { name: c.tag.name }) }));
  // 由这句话引起的（cause 一路指回它）
  const caused = (k: number): boolean => {
    for (let c = all[k]?.cause, n = 0; c !== undefined && n < 8; c = all[c]?.cause, n++) if (c === from) return true;
    return false;
  };
  all.forEach((c, k) => {
    if (k > from && caused(k)) out.push(c.text);
  });
  return out.slice(0, 3);
}

/** 一回合最多画几件（多了满屏都是气泡）。 */
const TALK_MAX = 6;
/** 键盘走一格：按键 → 格子的 x、y 怎么变。 */
const KEY_STEP: Record<string, [number, number]> = {
  ArrowUp: [0, -1],
  w: [0, -1],
  ArrowRight: [1, 0],
  d: [1, 0],
  ArrowDown: [0, 1],
  s: [0, 1],
  ArrowLeft: [-1, 0],
  a: [-1, 0],
};
/** 观察模式一倍速时一步多久（毫秒）。 */
const OBSERVE_MS = 900;
/** 观察模式的几档速度。 */
const OBSERVE_SPEEDS = [1, 2, 4];
/** 气泡冒出来要多久（和 style.css 的 sk-pop 一致）。 */
const POP_MS = 240;
/** 走到开打的那一格后停多久再往下（毫秒），让人看清开打。 */
const CLASH_MS = 1000;
/** 开打、扔东西的演出留多久（毫秒）。 */
const FX_MS = 1100;

/** 标签按组分栏（身份、职业、心情……各占一行，组名在前）；没有组的放最后一行。组的先后照第一次出现的先后。 */
function TagGroups({ tags }: { tags: Ref[] }) {
  const groups: { id: string; name?: string; tags: Ref[] }[] = [];
  for (const r of tags) {
    const id = r.group?.id ?? '';
    let g = groups.find((x) => x.id === id);
    if (!g) groups.push((g = { id, name: r.group?.name, tags: [] }));
    g.tags.push(r);
  }
  groups.sort((a, b) => (a.id ? 0 : 1) - (b.id ? 0 : 1));
  return (
    <div className="sk-taggroups">
      {groups.map((g) => (
        <div key={g.id} className="sk-taggroup">
          {g.name ? <span className="sk-taggroup-name">{g.name}</span> : <span className="sk-taggroup-name" />}
          <span className="row wrap" style={{ gap: 4 }}>
            {g.tags.map((r, i) => (
              <RefChip key={i} r={r} />
            ))}
          </span>
        </div>
      ))}
    </div>
  );
}

/** 教人怎么点的提示看过没有（存在这台设备上；存不了就每次都写）。 */
function hintSeen(k: string): boolean {
  try {
    return localStorage.getItem('sk.hint.' + k) === '1';
  } catch {
    return false;
  }
}
function markHint(k: string) {
  try {
    if (!hintSeen(k)) localStorage.setItem('sk.hint.' + k, '1');
  } catch {
    // 存不了：下次照样提示
  }
}

/** 飘字留多久（毫秒），和 style.css 的 sk-float 动画一样长再多一点。 */
const FLOAT_MS = 1800;

/** 前后两张局面之间，要从棋子上飘起来的字：谁得到、失去了什么标签（按标签 id 比），小队掉了多少血。 */
function floatsOf(prev: SkirmishView, next: SkirmishView): { cell: number; text: string; tone?: string }[] {
  const out: { cell: number; text: string; tone?: string }[] = [];
  next.groups.forEach((g, k) => {
    const q = prev.groups[k];
    if (!g.alive || !q) return;
    const had = new Set((q.tags ?? []).map((r) => r.id));
    const has = new Set((g.tags ?? []).map((r) => r.id));
    const lines = [
      ...(g.tags ?? []).filter((r) => !had.has(r.id)).map((r) => ({ text: t('errands.sk.float_gain', { name: r.name }), tone: 'good' })),
      ...(q.tags ?? []).filter((r) => !has.has(r.id)).map((r) => ({ text: t('errands.sk.float_lose', { name: r.name }), tone: 'bad' })),
    ];
    lines.forEach((l) => out.push({ cell: g.cell, ...l }));
  });
  if (next.at !== null) {
    const lost = next.party.reduce((n, p) => n + Math.max(0, (prev.party.find((x) => x.id === p.id)?.hp ?? p.hp) - p.hp), 0);
    if (lost > 0) out.push({ cell: next.at, text: t('errands.sk.float_hp', { n: lost }), tone: 'bad' });
  }
  return out;
}

/** 这一趟结束时的样子（任务没了以后还要给玩家看一眼结果）。 */
type Ended = { name: string; sweep: boolean; outcome: 'won' | 'lost' | 'left'; log: LogLine[]; hurt: boolean; sum: TripSum };
let ended: Ended | null = null;

/** 这一趟的账：进来时的样子，店里花的、卖得的家里的钱，买进背包的件数。 */
type Trip = { start: SkirmishView; spent: Resources; earned: Resources; bought: Record<string, number> };
const trips = new Map<string, Trip>();
/** 结算卡上的汇总：带回什么、花了多少、卖得多少、用掉什么、谁伤了。 */
type TripSum = { loot: Resources; spent: Resources; earned: Resources; used: [string, number][]; won: number; people: { name: string; from: number; to: number; max: number; down: boolean }[] };
function addRes(into: Resources, r: Resources) {
  for (const [k, v] of Object.entries(r)) if (v) into[k] = (into[k] ?? 0) + v;
}
function tripSum(trip: Trip | undefined, end: SkirmishView, log: LogLine[]): TripSum {
  const start = trip?.start ?? end;
  const used: [string, number][] = [];
  for (const k of start.kit ?? []) {
    const n = k.n + (trip?.bought[k.id] ?? 0) - (end.kit?.find((x) => x.id === k.id)?.n ?? 0);
    if (n > 0) used.push([k.id, n]);
  }
  for (const k of end.kit ?? []) {
    if (start.kit?.some((x) => x.id === k.id)) continue;
    const n = (trip?.bought[k.id] ?? 0) - k.n;
    if (n > 0) used.push([k.id, n]);
  }
  const potions = start.potions - end.potions;
  if (potions > 0) used.push([resWith('potion'), potions]);
  const people = end.party.map((p) => {
    const q = start.party.find((x) => x.id === p.id);
    return { name: p.name, from: q?.hp ?? p.hp, to: p.hp, max: p.max, down: p.down };
  });
  return { loot: end.loot ?? {}, spent: trip?.spent ?? {}, earned: trip?.earned ?? {}, used, won: log.filter((l) => l.fight !== undefined && l.tone === 'good').length, people };
}

/** 走路的动画：从哪一张局面开始画（走之前的），走过的格子，现在到第几格，在第几格停下开打。 */
type Walking = { sk: SkirmishView; path: number[]; k: number; fightAt?: number; clash: boolean; report?: BattleReport; title?: string; step: number; foes?: number[][] };
/** 打过的仗的战报（按这一趟和第几步记，消息记录里“回看”用；只留最近几场）。 */
const fights = new Map<string, BattleReport>();
function keepFight(id: string, step: number, r: BattleReport) {
  fights.set(`${id}|${step}`, r);
  if (fights.size > 12) fights.delete(fights.keys().next().value!);
}
type Overlay = { kind: 'op'; op: number } | { kind: 'char'; def: string } | { kind: 'fight'; report: BattleReport; title: string };
/** 点了什么：一格（看路线、再点出发）、一组敌人、一个入口。 */
type Sel = { kind: 'cell'; cell: number } | { kind: 'group'; k: number } | { kind: 'door'; k: number };
type Sheet = 'party' | 'bag' | 'leave' | 'shop' | 'build' | null;

/** 任务的小地图（#288；设计者 12-07：先把一张小地图打磨到像传统 RPG 一样顺手）。整屏：顶上任务名和
 *  “看家”，中间是能拖动缩放的地图，底下一张卡片和一排键（地图、队伍、背包、撤出）。
 *  点一格先画路线（会在哪停下开打），再点一下同一格或按“出发”才走，小队一格一格走过去；点敌人看是谁、
 *  警戒多远，再走过去打。打完卡片上写打掉几组、谁掉了多少血。背包是限格的：点一格道具，再点给谁用。
 *  “地图”那张卡片平时是消息记录。 */
export function SkirmishScreen() {
  const { view, run, game } = useCtx();
  // 新开一局（另一个引擎）时扔掉上一局的消息和战报，免得同一回合号回放出上一局的人。
  if (cacheOwner !== game) {
    cacheOwner = game;
    logs.clear();
    fights.clear();
    trips.clear();
    ended = null;
  }
  const on = view.missions?.on;
  const live = on?.skirmish;
  const looking = useLookingHome();
  const [sel, setSel] = useState<Sel | null>(null);
  const [sheet, setSheet] = useState<Sheet>(null);
  // 点中一个人时，“更多”向上展开其余能做的事。
  const [more, setMore] = useState(false);
  // 消息记录的页签：小队自己的事（默认）、镇上的事、全部。
  const [logTab, setLogTab] = useState<'all' | 'squad' | 'town'>('squad');
  // 按住待机键：一回合一回合往下等，松手或者出了事（打起来、被发现、掉血）就停。
  const [holding, setHolding] = useState<{ step: number } | null>(null);
  // 人的详情里见闻默认收起，只写一共几条。
  const [loreOpen, setLoreOpen] = useState(false);
  // 再点一下选中的人 = 按底栏的主键（走过去说话、交易）。
  const mainAct = useRef<(() => void) | null>(null);
  // 点过一下“动手”、等再点一下确定的那一组。
  const [arm, setArm] = useState<number | null>(null);
  useEffect(() => {
    setArm(null);
    setLoreOpen(false);
  }, [sel]);
  // 走过去说话、交易：走到以后接着做（`steps` 是下命令时的步数，局面走过这一步才看）。
  const [then, setThen] = useState<{ k: number; a: 'talk' | 'trade'; steps: number } | null>(null);
  // 刚说过话的那个人：卡片上写他答的那句（局面里镇上的事的第 `from` 件）。
  const [heard, setHeard] = useState<{ k: number; from: number } | null>(null);
  // 强行动手：挂上结仇以后，等局面刷新了再走过去打（要用刷新后的局面算路和战报）。
  const [charge, setCharge] = useState<{ k: number; at: number; n: number } | null>(null);
  const moves = useRef<{ go: (c: number) => boolean; wait: () => void } | null>(null);
  const [item, setItem] = useState<number | null>(null);
  // 选了一件投掷道具：在地图上点目标格（投掷距离内的格子描边）。
  const [aim, setAim] = useState<string | null>(null);
  // 投掷先点一格看落点管多大一片（描出来），再点同一格才扔。
  const [aimAt, setAimAt] = useState<number | null>(null);
  useEffect(() => setAimAt(null), [aim]);
  // 据点里选了一种屋子：在地图上点左上角那一格（放得下的格子描边）。
  const [placing, setPlacing] = useState<string | null>(null);
  const [walking, setWalking] = useState<Walking | null>(null);
  const [auto, setAuto] = useState(false);
  const [overlay, setOverlay] = useState<Overlay | null>(null);
  // 小仗在地图上打完：底下出结果条（打赢打输、谁掉了血），“重播”才开战报页。
  const [clashRes, setClashRes] = useState<{ report: BattleReport; title: string; step: number } | null>(null);
  // 地图上的演出（开打的尘土、扔出去的道具），放完拿掉。
  const [boardFx, setBoardFx] = useState<BoardFx[]>([]);
  const fxId = useRef(0);
  const addFx = (f: Omit<BoardFx, 'key'>) => {
    if (reducedMotion()) return;
    const key = ++fxId.current;
    setBoardFx((xs) => [...xs, { ...f, key }]);
    window.setTimeout(() => setBoardFx((xs) => xs.filter((x) => x.key !== key)), FX_MS);
  };
  /** 在一格上飘一句短话（够不着、走不过去）。 */
  const flash = (cell: number, text: string) => {
    const id = ++floatId.current;
    setFloats((fs) => [...fs, { id, cell, text, tone: 'bad' }]);
    window.setTimeout(() => setFloats((fs) => fs.filter((f) => f.id !== id)), FLOAT_MS);
  };
  // 一回合的连锁气泡正在一件件冒时点了地图：一下全冒出来（记着是哪一回合）。
  const [fxDone, setFxDone] = useState(-1);
  // 这一回合的连锁气泡还在一件件冒（第几回合；冒完是 -1）：这时点地图只是让它们一下冒完，不走路。
  const [chainOn, setChainOn] = useState(-1);
  // 观察模式（#523）：还没进门时在外面看镇上自己过，按速度一步步自动走；`paused` 是停在这一步。
  const [watch, setWatch] = useState<{ speed: number; paused: boolean } | null>(null);
  // 键盘：方向键或 WASD 走一格，空格待机，回车按主键，Esc 收起（处理函数每次画的时候换成最新的）。
  const onKey = useRef<((e: KeyboardEvent) => void) | null>(null);
  useEffect(() => {
    const h = (e: KeyboardEvent) => {
      const el = e.target as HTMLElement | null;
      if (e.ctrlKey || e.metaKey || e.altKey || (el && /^(INPUT|TEXTAREA|SELECT)$/.test(el.tagName))) return;
      onKey.current?.(e);
    };
    window.addEventListener('keydown', h);
    return () => window.removeEventListener('keydown', h);
  }, []);
  useEffect(() => {
    if (!live) return;
    const last = Math.max(0, ...talkFx(live).map((x) => x.delay));
    if (last <= 0 || reducedMotion()) return;
    setChainOn(live.steps);
    const id = window.setTimeout(() => setChainOn(-1), last + POP_MS);
    return () => window.clearTimeout(id);
  }, [live?.steps]); // eslint-disable-line react-hooks/exhaustive-deps
  /** 开打：在地图上冒尘土，底下出结果条；这一仗打完这一趟就结束了（局面里没有小地图）时照旧开战报页。 */
  const clash = (report: BattleReport, title: string, step: number, cell: number | null) => {
    if (auto) return;
    if (cell !== null) addFx({ kind: 'burst', cell });
    setSel(null);
    setClashRes({ report, title, step });
  };
  // 从棋子上飘起来的字（标签得失、掉血），放完拿掉。
  const [floats, setFloats] = useState<{ id: number; cell: number; text: string; tone?: string }[]>([]);
  const floatId = useRef(0);
  const [, bump] = useState(0);
  const prev = useRef<{ id: string; sk: SkirmishView } | null>(null);
  // 下命令前算好的“走完、打完以后”（这一趟打完就结束时，局面里没有小地图了，最后一仗靠它记下来）。
  const predicted = useRef<{ id: string; sk: SkirmishView } | null>(null);
  const potionName = resName(resWith('potion'));
  // 局面一变就记几行；这一趟没了（打完、打输、撤出）就记下结果，给玩家看一眼。
  useEffect(() => {
    const p = prev.current;
    if (on && live) {
      const id = on.id + (on.sweep ?? '');
      const lines = diffLog(p && p.id === id ? p.sk : null, live, potionName);
      if (lines.length) {
        const l = logOf(id);
        // 镇上同一句话（打招呼、听曲）反复出现时只记一次
        const recent = new Set(l.slice(-CHAT_DEDUP).filter((x) => x.chat).map((x) => x.text));
        lines.splice(0, lines.length, ...lines.filter((x) => !x.chat || !recent.has(x.text)));
        l.push(...lines.map((x, k) => ({ ...x, key: `${live.steps}-${l.length + k}-${x.key}` })));
        // 镇上的事带着自己的回合，按回合排好，最后一行总是最近的事。
        l.sort((a, b) => (a.step ?? 0) - (b.step ?? 0));
        l.splice(0, Math.max(0, l.length - LOG_KEEP));
        // 结果条写的是记录里的行：记下了就再画一次
        if (clashRes) bump((n) => n + 1);
      }
      if (p && p.id === id && p.sk !== live) {
        const add = floatsOf(p.sk, live).map((f) => ({ ...f, id: ++floatId.current }));
        if (add.length) {
          // 走路时等走到了再飘（局面已经是走完的，画面还在一格一格走）。
          const wait = walking ? Math.max(0, walking.path.length - walking.k) * STEP_MS : 0;
          const ids = new Set(add.map((f) => f.id));
          window.setTimeout(() => setFloats((fs) => [...fs, ...add]), wait);
          window.setTimeout(() => setFloats((fs) => fs.filter((f) => !ids.has(f.id))), wait + FLOAT_MS);
        }
      }
      if (!p || p.id !== id) ended = null;
      if (!trips.has(id)) trips.set(id, { start: live, spent: {}, earned: {}, bought: {} });
      prev.current = { id, sk: live };
    } else if (p) {
      const fin = predicted.current && predicted.current.id === p.id ? predicted.current.sk : null;
      if (fin) logOf(p.id).push(...diffLog(p.sk, fin, potionName).map((x, k) => ({ ...x, key: `fin-${k}-${x.key}` })));
      const s = fin ?? p.sk;
      const won = lastSweep.current !== undefined ? !!view.tiles[lastSweep.current]?.claimable : (view.missions?.done ?? []).includes(lastId.current);
      const outcome = won || s.groups.every((g) => !g.alive) ? 'won' : s.party.every((m) => m.down) || (s.last_fight && !s.last_fight.won) ? 'lost' : 'left';
      const log = logOf(p.id).slice();
      if (outcome !== 'left')
        log.push({ key: 'end', text: t(outcome === 'won' ? 'errands.sk.log.last_won' : 'errands.sk.log.last_lost'), tone: outcome === 'won' ? 'good' : 'bad' });
      ended = { name: on?.name ?? lastName.current, sweep: lastSweep.current !== undefined, outcome, log, hurt: s.party.some((m) => m.down || m.hp < m.max), sum: tripSum(trips.get(p.id), s, log) };
      trips.delete(p.id);
      setAuto(false);
      logs.delete(p.id);
      prev.current = null;
      predicted.current = null;
      bump((n) => n + 1);
    }
  });
  const lastName = useRef('');
  const lastId = useRef('');
  const lastSweep = useRef<number | undefined>(undefined);
  if (on) {
    lastName.current = on.name;
    lastId.current = on.id;
    lastSweep.current = on.sweep;
  }
  // 一格一格往前走；走到开打的那一格停一下，再换成打完的局面。
  useEffect(() => {
    if (!walking) return;
    const last = walking.k >= walking.path.length - 1;
    const atFight = walking.fightAt === walking.k;
    const wait = atFight && !walking.clash ? STEP_MS * 2 : atFight ? CLASH_MS : STEP_MS;
    const id = window.setTimeout(() => {
      if (atFight && !walking.clash) {
        setWalking({ ...walking, clash: true });
        if (walking.report) clash(walking.report, walking.title ?? '', walking.step, walking.path[walking.k]!);
      }
      else if (last) setWalking(null);
      else setWalking({ ...walking, k: walking.k + 1 });
    }, wait);
    return () => window.clearTimeout(id);
  }, [walking]);
  // 走过去说话、交易：走完了，挨着就接着做；他走开了，卡片留着，写着再走几步。
  useEffect(() => {
    if (!then || walking || !live || live.steps <= then.steps) return;
    const k = then.k;
    setThen(null);
    setSel({ kind: 'group', k });
    if (!live.groups[k]?.beside) return;
    if (then.a === 'trade') return void setSheet('shop');
    const from = live.chatter?.length ?? 0;
    if (run({ cmd: 'mission_talk', group: k })) setHeard({ k, from });
  }, [then, walking, live]);
  // 他会跑、会追：走一趟没碰上就再走一趟（最多几趟），挨着了等一回合让他撞上来；打过了就停。
  useEffect(() => {
    if (!charge || walking || !live || !moves.current) return;
    const g = live.groups[charge.k];
    if (charge.at < 0 ? g?.acts?.includes('fight') : live.steps <= charge.at) return; // 局面还没刷新
    const fought = charge.at >= 0 && live.last_fight && live.last_fight.step > charge.at;
    if (!g?.alive || !g.foe || live.at === null || fought || charge.n >= CHARGE_TRIES) return void setCharge(null);
    setSel({ kind: 'group', k: charge.k });
    const near = Math.abs((live.at % live.w) - (g.cell % live.w)) + Math.abs(Math.floor(live.at / live.w) - Math.floor(g.cell / live.w)) <= 1;
    setCharge({ ...charge, at: live.steps, n: charge.n + 1 });
    if (!near && g.approach && g.approach.steps > 0) {
      if (!moves.current.go(g.approach.cell)) setCharge(null);
    } else moves.current.wait();
  }, [charge, walking, live]);
  // 自动打完：和玩家自己点一样一步一步来，先给伤重的人喝血瓶，再走向最近的一组，走完一趟再走下一趟。
  useEffect(() => {
    if (!auto || walking || !live || !on || looking || view.phase !== 'active') return;
    const id = window.setTimeout(() => {
      const heal = game.balance.potion_heal;
      if (live.at === null) return go(live.entrances[0]!.cell);
      if (live.potions > 0) {
        const who = live.party.filter((p) => !p.down && (p.max - p.hp) * 2 >= heal).sort((a, b) => a.hp / a.max - b.hp / b.max)[0];
        if (who) return void run({ cmd: 'mission_heal', op: who.id });
      }
      const next = live.groups.filter((g) => g.alive && g.foe && g.approach).sort((a, b) => a.approach!.steps - b.approach!.steps)[0];
      if (!next) return setAuto(false);
      go(next.approach!.cell);
    }, 250);
    return () => window.clearTimeout(id);
  });
  // 按住待机：一拍一回合；出了事（不是走路、待机、镇上闲话的一行）、开了战报、有人倒下就停。
  useEffect(() => {
    if (!holding || walking || overlay || !live || !on || looking || view.phase !== 'active') return;
    const l = logOf(on.id + (on.sweep ?? ''));
    if (l.some((x) => (x.step ?? 0) > holding.step && !x.minor && (!x.chat || x.big))) return void setHolding(null);
    const id = window.setTimeout(() => moves.current?.wait(), 300);
    return () => window.clearTimeout(id);
  });
  // 观察模式：一拍一步（速度越快拍越短）；进了门、开着详情或停下就不走。
  useEffect(() => {
    if (!watch || watch.paused || !live || live.at !== null || !on || looking || view.phase !== 'active' || overlay || sheet) return;
    const id = window.setTimeout(() => run({ cmd: 'mission_observe' }), OBSERVE_MS / watch.speed);
    return () => window.clearTimeout(id);
  });
  useEffect(() => {
    if (watch && live && live.at !== null) setWatch(null);
  }, [live?.at]); // eslint-disable-line react-hooks/exhaustive-deps
  // 走的时候画走之前的局面（打完以后、或者这一趟已经结束了，才换）。
  // 会走的敌人：走到第 k 格时各组站在预演记下的格子上。
  const before = walking && !(walking.clash && live) ? walking.sk : live;
  const moved = walking && before && !walking.clash ? walking.foes?.[walking.k] : undefined;
  const sk = before && moved ? { ...before, groups: before.groups.map((g, i) => ({ ...g, cell: moved[i] ?? g.cell })) } : before;
  if (!on || !sk || view.phase !== 'active' || looking) {
    const end = ended && !looking && view.phase === 'active' && !on?.skirmish ? <EndCard e={ended} onClose={() => ((ended = null), bump((n) => n + 1))} /> : null;
    return (
      <>
        {end}
        {overlay && overlay.kind === 'fight' && end ? (
          <FightPage o={overlay} onClose={() => setOverlay(null)} />
        ) : clashRes && end ? (
          // 这一仗打完这一趟就结束了：地图没了，结果条放不下，照旧开战报页
          <FightPage o={clashRes} onClose={() => setClashRes(null)} />
        ) : null}
      </>
    );
  }
  const busy = walking !== null;
  const at = walking ? walking.path[walking.k]! : sk.at;
  const entered = at !== null;
  const dist = (a: number, b: number) => Math.abs((a % sk.w) - (b % sk.w)) + Math.abs(Math.floor(a / sk.w) - Math.floor(b / sk.w));
  // 警戒范围和远程射程罩着的格子（射程还要看中间有没有墙，这里只按距离标）。
  // 平时不画（设计者 12-08：满地红块太乱），点开某一组才画它的；路线预演照旧会写在哪停下开打。
  const eye = sel?.kind === 'group' && sk.groups[sel.k]?.alive ? sk.groups[sel.k]! : null;
  const watched = (c: number) => !!eye && dist(c, eye.cell) <= Math.max(eye.alert, eye.reach ?? 0);
  const groupAt = (c: number) => sk.groups.findIndex((g) => g.alive && g.cell === c);
  // 路线预演：点的格子，或点中那一组的“挨着它”的格子。
  const goal = busy || !sel ? null : sel.kind === 'cell' ? sel.cell : sel.kind === 'group' ? (sk.groups[sel.k]?.approach?.cell ?? null) : null;
  const pv = goal !== null && entered ? game.previewWalk(goal) : null;
  const route = pv && pv.ok && goal !== null ? { path: pv.path, stop: pv.fight_at, roused: pv.roused_at, goal } : null;
  const stopGroup = route && route.stop !== undefined ? sk.groups.findIndex((g) => g.alive && dist(g.cell, route.path[route.stop!]!) <= Math.max(1, g.alert)) : -1;

  /** 下走路的命令，再按预演一格一格画过去（旧的 WebAssembly 没有预演、或者减少动画时直接跳）。 */
  const go = (cell: number): boolean => {
    if (busy || !live) return false;
    const entrance = live.at === null ? live.entrances.findIndex((e) => e.cell === cell) : -1;
    if (live.at === null && entrance < 0) return false;
    const p = live.at === null ? null : game.previewWalk(cell);
    setSel(null);
    setSheet(null);
    const id = on.id + (on.sweep ?? '');
    const after = forecast(game, id, live, cell);
    predicted.current = after ? { id, sk: after } : null;
    // 路上要打的仗先算出战报（和真走同一算法），开打时播放，消息记录里也能回看。
    const fight = after?.last_fight && after.last_fight.step !== live.last_fight?.step ? after.last_fight : null;
    const first = fight ? game.walkFights(cell)[0] : undefined;
    const report = first?.log?.length ? first : undefined;
    if (!run(entrance >= 0 ? { cmd: 'mission_enter', entrance } : { cmd: 'mission_walk', cell })) return false;
    const title = fight ? t('errands.sk.fight_title', { step: fight.step, at: fight.label }) : undefined;
    if (fight && report) keepFight(id, fight.step, report);
    setClashRes(null);
    setFxDone(-1);
    if (p && p.ok && p.path.length && !reducedMotion()) setWalking({ sk: live, path: p.path, k: 0, fightAt: p.fight_at, clash: false, report, title, step: fight?.step ?? 0, foes: p.foes });
    else if (report && title && fight) clash(report, title, fight.step, p?.path[p.fight_at ?? p.path.length - 1] ?? cell);
    return true;
  };
  const aimKit = aim ? sk.kit?.find((k) => k.id === aim) : undefined;
  const plan = placing ? sk.plans?.find((p) => p.id === placing) : undefined;
  const roomCells = new Set((sk.shells ?? []).flatMap((s) => s.cells));
  // 放得下一间 `plan` 的左上角：占的格子都是空地，没有人、敌人、营地道具，不和别的屋子重叠。
  const fits = (c: number) => {
    if (!plan) return false;
    const [x0, y0] = [c % sk.w, Math.floor(c / sk.w)];
    if (x0 + plan.w > sk.w || y0 + plan.h > sk.h) return false;
    for (let dy = 0; dy < plan.h; dy++)
      for (let dx = 0; dx < plan.w; dx++) {
        const q = (y0 + dy) * sk.w + x0 + dx;
        if (sk.ground[q] !== 'floor' || q === sk.at || roomCells.has(q) || sk.groups.some((g) => g.alive && g.cell === q) || (sk.marks ?? []).some((m) => m.cell === q)) return false;
      }
    return true;
  };
  const inReach = (c: number) => !!aimKit && sk.at != null && sk.ground[c] !== 'wall' && Math.abs((c % sk.w) - (sk.at % sk.w)) + Math.abs(Math.floor(c / sk.w) - Math.floor(sk.at / sk.w)) <= aimKit.reach;
  const click = (c: number) => {
    if (plan) {
      if (!fits(c)) return;
      if (run({ cmd: 'mission_build', shell: plan.id, cell: c })) setPlacing(null);
      return;
    }
    if (aimKit) {
      if (!inReach(c)) return void (sk.ground[c] !== 'wall' && flash(c, t('errands.sk.too_far')));
      if (aimAt !== c) return setAimAt(c);
      const from = sk.at;
      if (!run({ cmd: 'mission_use', item: aimKit.id, cell: c })) return;
      setAim(null);
      if (from !== null) addFx({ kind: 'throw', cell: c, from, icon: resIcon(aimKit.id) });
      return;
    }
    setSheet(null);
    if (!entered) {
      const k = sk.entrances.findIndex((e) => e.cell === c);
      // 观察模式里点镇上的人：选中他，镜头跟着他走
      const who = groupAt(c);
      if (k < 0 && who >= 0 && !sk.groups[who]!.foe) return setSel({ kind: 'group', k: who });
      if (k < 0) return;
      if (sel?.kind === 'door' && sel.k === k) return go(c);
      return setSel({ kind: 'door', k });
    }
    const g = groupAt(c);
    if (g >= 0) {
      if (sel?.kind === 'group' && sel.k === g && !sk.groups[g]!.foe && mainAct.current) return mainAct.current();
      if (sel?.kind === 'group' && sel.k === g && sk.groups[g]!.approach) return go(sk.groups[g]!.approach!.cell);
      setMore(false);
      return setSel({ kind: 'group', k: g });
    }
    if (c === at) return setSel(null);
    if (sel?.kind === 'cell' && sel.cell === c && sk.ground[c] !== 'wall') return go(c);
    setSel({ kind: 'cell', cell: c });
  };
  // 原地等一回合：会走的敌人走一格；走过来挨上了就打，先算好战报开打时播放。
  const wait = () => {
    const id = on.id + (on.sweep ?? '');
    const report = game.waitFights()[0];
    const step = (live?.steps ?? 0) + 1;
    setClashRes(null);
    if (!run({ cmd: 'mission_wait' })) return;
    if (report?.log?.length) {
      const title = t('errands.sk.fight_title', { step, at: cellLabel(sk, sk.at ?? 0) });
      keepFight(id, step, report);
      clash(report, title, step, sk.at);
    }
  };
  moves.current = { go, wait };
  // 走路时点一下地图：直接到位；路上要打的仗照旧开战报。
  const skipWalk = () => {
    if (!walking) return;
    if (walking.fightAt !== undefined && walking.report) clash(walking.report, walking.title ?? '', walking.step, walking.path[walking.fightAt] ?? null);
    setWalking(null);
  };
  const leave = () => {
    setSheet(null);
    run({ cmd: 'mission_leave' });
  };
  const nav = (s: Sheet) => {
    setSel(null);
    setOverlay(null);
    setItem(null);
    setSheet(sheet === s ? null : s);
  };
  onKey.current = (e) => {
    if (e.key === 'Escape') {
      if (overlay) setOverlay(null);
      else if (more) setMore(false);
      else if (sheet) setSheet(null);
      else if (aim || placing) (setAim(null), setPlacing(null));
      else if (clashRes) setClashRes(null);
      else if (heard) setHeard(null);
      else setSel(null);
      return;
    }
    if (overlay || sheet || busy || auto || aim || placing) return;
    if (e.key === 'Enter') {
      if (sel?.kind === 'group' && mainAct.current) mainAct.current();
      else if (sel?.kind === 'group' && sk.groups[sel.k]?.approach) go(sk.groups[sel.k]!.approach!.cell);
      else if (sel?.kind === 'cell') go(sel.cell);
      else if (sel?.kind === 'door') go(sk.entrances[sel.k]!.cell);
      else return;
      e.preventDefault();
      return;
    }
    if (!entered || at === null) return;
    if (e.key === ' ') {
      e.preventDefault();
      if (!e.repeat) wait();
      return;
    }
    // 斜视角：上 = 往右上一格（y−1），右 = 右下（x+1），下 = 左下（y+1），左 = 左上（x−1）
    const d = KEY_STEP[e.key.length === 1 ? e.key.toLowerCase() : e.key];
    if (!d) return;
    e.preventDefault();
    const [x, y] = [(at % sk.w) + d[0], Math.floor(at / sk.w) + d[1]];
    if (x < 0 || y < 0 || x >= sk.w || y >= sk.h) return;
    const c = y * sk.w + x;
    if (sk.ground[c] === 'wall') return;
    const g = groupAt(c);
    if (g >= 0) return setSel({ kind: 'group', k: g });
    go(c);
  };
  const lines = logOf(on.id + (on.sweep ?? ''));
  const chaining = chainOn === sk.steps && fxDone !== sk.steps;
  // 结果条上的几行：这一仗那一回合的事（不算走路、待机、镇上的闲话）。
  const clashLines = clashRes ? lines.filter((l) => l.step === clashRes.step && !l.minor && !l.chat) : [];
  const talks = talkFx(sk).map((x) => (fxDone === sk.steps ? { ...x, delay: 0 } : x));
  // 教人怎么点的话（顶上“这里的人不会攻击你们……”、底栏“点击格子查看路线……”）只在头一回走动之前写。
  if (sk.steps >= 2) {
    markHint('idle');
    if (on.place) markHint('place_people');
  }
  const goalLine = goalText(view, on, sk);

  let card: React.ReactNode;
  // 点中地图上的一个人、一格、一个入口：底下是和大地图一样的操作条（左边“+”打开详情面板，中间写是谁、
  // 怎么样，右边是主要的那一下）；详情（原来的卡片）开在面板里。
  // `acts`：主键以外的动作，一排小键写在说明下面；`head`/`headExtra`：详情面板的标题和标题旁的键。
  // 观察模式的键：先在外面看镇上自己过（看的时候主键是停下/接着看，旁边几档速度）
  const watchGo =
    !entered && sk.places?.length ? (
      <PrimaryKey onClick={() => setWatch(watch ? { ...watch, paused: !watch.paused } : { speed: 1, paused: false })}>
        {!watch ? t('errands.sk.watch') : watch.paused ? t('errands.sk.watch_go') : t('errands.sk.watch_stop')}
      </PrimaryKey>
    ) : undefined;
  const watchActs = watch ? (
    <div className="sk-acts">
      {OBSERVE_SPEEDS.map((v) => (
        <Button key={v} small variant={watch.speed === v ? 'primary' : undefined} onClick={() => setWatch({ ...watch, speed: v })}>
          {t('errands.sk.watch_speed', { n: v })}
        </Button>
      ))}
      <Button small onClick={() => setWatch(null)}>
        {t('errands.sk.watch_end')}
      </Button>
    </div>
  ) : undefined;
  let bar: { title: React.ReactNode; sub?: React.ReactNode; go?: React.ReactNode; tone?: string; head?: React.ReactNode; headExtra?: React.ReactNode; acts?: React.ReactNode; talk?: { who: string; line: string; face: React.ReactNode; res: string[] } } | null = null;
  mainAct.current = null;
  // 别的面板（店）：标题、内容、关掉做什么。
  let panel: { title: React.ReactNode; body: React.ReactNode; onClose: () => void } | null = null;
  if (auto) {
    card = (
      <div className="stack" style={{ gap: 8 }}>
        {lines.length ? (
          <div className="sk-log" aria-live="polite">
            {lines.slice(-3).map((l) => (
              <div key={l.key} className={l.tone ?? ''}>
                {l.text}
              </div>
            ))}
          </div>
        ) : null}
        <div className="row" style={{ gap: 8 }}>
          <span className="small grow">{t('errands.sk.auto_on')}</span>
          <Button small onClick={() => setAuto(false)}>
            {t('errands.sk.auto_stop')}
          </Button>
        </div>
      </div>
    );
  } else if (busy) {
    card = <span className="small muted">{t('errands.sk.walking')}</span>;
  } else if (plan) {
    card = (
      <div className="stack" style={{ gap: 8 }}>
        <span className="small">{t('errands.sk.build_aim', { name: plan.name, w: plan.w, h: plan.h })}</span>
        <div className="sk-btns">
          <Button onClick={() => setPlacing(null)}>
            {t('errands.sk.cancel')}
          </Button>
        </div>
      </div>
    );
  } else if (sheet === 'build' && sk.plans?.length) {
    card = (
      <div className="stack" style={{ gap: 8 }}>
        {sk.yields ? (
          <span className="small row wrap" style={{ gap: 4, alignItems: 'center' }}>
            {t('errands.sk.yields')} <Cost cost={sk.yields} />
          </span>
        ) : (
          <span className="small muted">{t('errands.sk.yields_none')}</span>
        )}
        {(sk.shells ?? []).map((s, i) => (
          <span key={i} className="small">
            {t('errands.sk.room', { name: s.name, at: s.label, things: s.furniture.length ? s.furniture.map(resName).join(t('errands.sk.log.sep')) : t('errands.sk.room_empty') })}
          </span>
        ))}
        {sk.plans.map((p) => (
          <div key={p.id} className="stack" style={{ gap: 4 }}>
            <div className="row small" style={{ gap: 6, alignItems: 'center' }}>
              <strong className="grow">{t('errands.sk.plan', { name: p.name, w: p.w, h: p.h })}</strong>
              <Cost cost={p.cost} />
              <button
                className="btn small"
                disabled={!p.ok}
                onClick={() => {
                  setSheet(null);
                  setSel(null);
                  setPlacing(p.id);
                }}
              >
                {t('errands.sk.build')}
              </button>
            </div>
            {p.yields.map(([item, per]) => (
              <span key={item} className="small muted row wrap" style={{ gap: 4, alignItems: 'center' }}>
                {t('errands.sk.plan_yield', { item: resName(item) })} <Cost cost={per} />
              </span>
            ))}
          </div>
        ))}
        <span className="small faint">{t('errands.sk.build_hint')}</span>
      </div>
    );
  } else if (aimKit) {
    card = (
      <div className="stack" style={{ gap: 8 }}>
        <span className="small">{t('errands.kit.aim', { name: resName(aimKit.id), n: aimKit.reach })}</span>
        <span className="small muted">{kitText(aimKit)}</span>
        {aimAt !== null ? <span className="small">{t(aimKit.area ? 'errands.kit.aim_area' : 'errands.kit.aim_here', { n: aimKit.area ?? 0, at: cellLabel(sk, aimAt) })}</span> : null}
        <div className="sk-btns">
          {aimAt !== null ? (
            <Button variant="primary" onClick={() => click(aimAt)}>
              {t('errands.kit.throw')}
            </Button>
          ) : null}
          <Button onClick={() => setAim(null)}>
            {t('errands.sk.cancel')}
          </Button>
        </div>
      </div>
    );
  } else if (sheet === 'party') {
    card = null;
  } else if (sheet === 'bag') {
    card = null;
  } else if (sheet === 'leave') {
    card = (
      <div className="stack" style={{ gap: 8 }}>
        <span className="small">{t(on.place ? 'errands.sk.leave_q_place' : on.sweep !== undefined ? 'errands.sk.leave_q_sweep' : 'errands.sk.leave_q')}</span>
        <div className="sk-btns">
          <Button variant="primary" onClick={leave}>
            {t('errands.map.leave')}
          </Button>
          <Button onClick={() => setSheet(null)}>
            {t('errands.sk.cancel')}
          </Button>
        </div>
      </div>
    );
  } else if (sel?.kind === 'door') {
    const e = sk.entrances[sel.k]!;
    card = (
      <div className="stack" style={{ gap: 8 }}>
        <span className="small">{t('errands.sk.door', { at: e.label })}</span>
        <div className="sk-btns sk-bar-dup">
          <Button variant="primary" onClick={() => go(e.cell)}>
            {t('errands.sk.enter')}
          </Button>
          <Button onClick={() => setSel(null)}>
            {t('errands.sk.cancel')}
          </Button>
        </div>
        <span className="small faint">{t('errands.sk.again')}</span>
      </div>
    );
    bar = { title: t('errands.sk.door', { at: e.label }), sub: t('errands.sk.again'), go: <PrimaryKey onClick={() => go(e.cell)}>{t('errands.sk.enter')}</PrimaryKey>, tone: 'good' };
  } else if (sheet === 'shop' && sel?.kind === 'group' && sk.groups[sel.k]?.shop) {
    // 店：和仓库一样的列表（图标、名字、价钱、买卖键），开在面板里。
    const k = sel.k;
    const g = sk.groups[k]!;
    const ware = (w: SkirmishWare, buy: boolean) => (
      <ListRow key={(buy ? 'b' : 's') + w.item}>
        <span className="op-avatar">
          <Icon id={resIcon(w.item)} size={32} />
        </span>
        <div className="grow stack" style={{ gap: 2, alignItems: 'flex-start' }}>
          <RefChip r={resRef(w.item)} />
          <Cost cost={w.price} have={buy ? view.resources : undefined} />
        </div>
        <Button small variant={buy ? 'primary' : undefined} disabled={!w.ok || !g.beside} onClick={() => {
            if (!run({ cmd: 'mission_trade', group: k, item: w.item, buy }, t(buy ? 'errands.sk.bought' : 'errands.sk.sold', { name: resName(w.item) }))) return;
            const trip = trips.get(on!.id + (on!.sweep ?? ''));
            if (!trip) return;
            addRes(buy ? trip.spent : trip.earned, w.price);
            if (buy) trip.bought[w.item] = (trip.bought[w.item] ?? 0) + 1;
          }}>
          {t(buy ? 'errands.sk.buy' : 'errands.sk.sell')}
        </Button>
      </ListRow>
    );
    card = null;
    panel = {
      title: t('errands.sk.shop_of', { who: g.name }),
      onClose: () => setSheet(null),
      body: (
        <>
          <Section title={t('errands.sk.shop_sells')} icon="equip" hint={tn('errands.sk.shop_have', { cost: <Cost cost={Object.fromEntries(Object.keys(Object.assign({}, ...g.shop!.sells.map((w) => w.price))).map((r) => [r, view.resources[r] ?? 0]))} /> })}>
            <div className="list">{g.shop!.sells.map((w) => ware(w, true))}</div>
          </Section>
          {g.shop!.buys.length ? (
            <Section title={t('errands.sk.shop_buys')} icon="equip">
              <div className="list">{g.shop!.buys.map((w) => ware(w, false))}</div>
            </Section>
          ) : null}
        </>
      ),
    };
  } else if (sel?.kind === 'group') {
    const g = sk.groups[sel.k]!;
    const k = sel.k;
    // 对这个人能做的事：挨着就直接做，不挨着先走过去（攻击是走过去开打）。
    const act = (a: 'shoot' | 'trade' | 'attack' | 'talk' | 'fight') => {
      // 强行动手要点两下：头一下只把键换成“确定”，写明他会变成敌人。
      if (a === 'fight' && arm !== k) return void setArm(k);
      setArm(null);
      setMore(false);
      if (a === 'shoot') return void run({ cmd: 'mission_shoot', group: k });
      // 强行动手：他挂上“结仇”变成敌对，再走过去打（挨着就原地等一回合，碰上就打）。
      if (a === 'fight') {
        if (run({ cmd: 'mission_provoke', group: k }, t('errands.sk.provoked', { who: g.name }))) setCharge({ k, at: -1, n: 0 });
        return;
      }
      if (a === 'attack' || !g.beside) {
        if (g.approach && go(g.approach.cell) && a !== 'attack') setThen({ k, a, steps: sk.steps });
        return;
      }
      if (a === 'talk') {
        const from = sk.chatter?.length ?? 0;
        if (run({ cmd: 'mission_talk', group: k })) setHeard({ k, from });
      } else setSheet('shop');
    };
    const actName = (a: 'shoot' | 'trade' | 'attack' | 'talk' | 'fight') => (a === 'fight' ? t('errands.sk.act_fight') : a === 'shoot' ? t('errands.sk.shoot') : a === 'attack' ? t('errands.sk.toward', { n: g.approach?.steps ?? 0 }) : !g.beside && g.approach ? t(`errands.sk.go_${a}`, { n: g.approach.steps }) : t(`errands.sk.act_do_${a}`));
    const acts = g.acts ?? [];
    const main = acts[0];
    const canAct = (a: 'shoot' | 'trade' | 'attack' | 'talk' | 'fight') => g.beside || !!g.approach || a === 'trade' || a === 'fight';
    if (!g.foe) {
      // 详情面板只放看的东西（名字在面板标题，动作都在底栏）：标签、答话、认定，见闻收成一行。
      const lore = g.lore?.slice(-game.balance.lore_shown) ?? [];
      card = (
        <div className="stack" style={{ gap: 8 }}>
          {g.tags?.length ? <TagGroups tags={g.tags} /> : null}
          {/* 身上的钱和货（货只在有时写） */}
          {g.purse ? <div className="small">{t(g.purse[1] ? 'errands.sk.purse_goods' : 'errands.sk.purse', { money: g.purse[0], goods: g.purse[1] })}</div> : null}
          {heard?.k === k
            ? (sk.chatter ?? []).slice(heard.from, heard.from + 1).map((c, i) => (
                <div key={'h' + i} className="small good">
                  {c.text}
                </div>
              ))
            : null}
          {g.beliefs?.length ? (
            <div className="stack small" style={{ gap: 2 }}>
              {g.beliefs.map((l, i) => (
                <div key={i}>{t('errands.sk.belief_line', { text: l })}</div>
              ))}
            </div>
          ) : null}
          {lore.length ? (
            <div className="stack small muted" style={{ gap: 2 }}>
              <Button variant="ghost" small className="sk-fold" aria-expanded={loreOpen} onClick={() => setLoreOpen(!loreOpen)}>
                {t(loreOpen ? 'errands.sk.lore_hide' : 'errands.sk.lore_show', { n: lore.length })}
              </Button>
              {loreOpen ? lore.map((l, i) => <div key={i}>{t('errands.sk.lore_line', { text: l })}</div>) : null}
            </div>
          ) : null}
          {terrainLine(sk, g.cell)}
        </div>
      );
      const said = heard?.k === k ? sk.chatter?.[heard.from]?.text : undefined;
      // 主键以外的动作：只写动词（步数在主键上写过一次），“动手”排最后、描红边，点两下。
      const verb = (a: 'shoot' | 'trade' | 'attack' | 'talk' | 'fight') => (a === 'talk' || a === 'trade' ? t(`errands.sk.act_do_${a}`) : actName(a));
      const others = acts.filter((a) => a !== main && a !== 'fight');
      const fight = main !== 'fight' && acts.includes('fight');
      if (main) mainAct.current = () => canAct(main) && act(main);
      bar = {
        title: (
          <>
            <strong>{g.name}</strong>
            {g.beside ? <span className="good"> {t('errands.sk.beside')}</span> : null}
          </>
        ),
        sub:
          arm === k ? (
            <span className="warn">{t('errands.sk.fight_warn', { who: g.name })}</span>
          ) : said ? (
            <span className="good">{said}</span>
          ) : g.beliefs?.[0] ? (
            t('errands.sk.belief_line', { text: g.beliefs[0] })
          ) : g.tags?.length ? (
            g.tags.map((r) => r.name).join(t('errands.sk.log.sep'))
          ) : undefined,
        acts:
          others.length || fight ? (
            <div className="sk-acts">
              {others.map((a) => (
                <Button key={a} small disabled={!canAct(a)} onClick={() => act(a)}>
                  {verb(a)}
                </Button>
              ))}
              {fight ? (
                <Button small variant={arm === k ? 'danger' : undefined} className="sk-fight" onClick={() => act('fight')}>
                  {arm === k ? t('errands.sk.act_fight_sure') : t('errands.sk.act_fight')}
                </Button>
              ) : null}
            </div>
          ) : undefined,
        go: main ? (
          <PrimaryKey disabled={!canAct(main)} onClick={() => act(main)}>
            {main === 'fight' && arm === k ? t('errands.sk.act_fight_sure') : actName(main)}
          </PrimaryKey>
        ) : undefined,
        tone: 'good',
        // 刚和他说过话：操作条换成对话框（头像、名字、他的话），点一下回到操作条。
        talk: said && g.foes[0] ? {
          res: talkResults(sk, heard!.from), who: g.name, line: said.startsWith(g.name) ? said.slice(g.name.length).replace(/^[：:]\s*/, '') : said, face: <ClassPortrait cls={g.foes[0].id} icon={g.foes[0].icon} size={48} /> } : undefined,
        head: g.name,
        headExtra: g.defs[0] ? (
          <Button small onClick={() => setOverlay({ kind: 'char', def: g.defs[0]! })}>
            <Icon id="roster" size={16} /> {t('term.char_page')}
          </Button>
        ) : undefined,
      };
      // 还没进门（观察模式里点人）：只看，不能做事
      if (!entered) bar = { ...bar, go: watchGo, acts: watchActs, sub: undefined };
    } else {

    // 走过去的路上先惊动了会走的敌人就会停下：那时不写“打完预计”（打不到它），写会在哪停。
    const toward = g.approach && entered ? game.previewWalk(g.approach.cell) : null;
    card = (
      <div className="stack" style={{ gap: 8 }}>
        {/* 和队伍页同一种列表：每人一行（头像、名字、生命条、攻击），点一行开人物页 */}
        <div className="list sk-foes">
          {g.foes.map((r, i) => (
            <FoeRow key={i} r={r} stat={g.stats?.[i]} onClick={g.defs.length === g.foes.length ? () => setOverlay({ kind: 'char', def: g.defs[i]! }) : undefined} />
          ))}
        </div>
        {g.reach ? <span className="small bad">{t('errands.sk.reach', { n: g.reach })}</span> : null}
        {g.approach && toward?.roused_at !== undefined ? (
          <span className="small">{t('errands.sk.walk_roused', { n: toward.roused_at + 1, at: cellLabel(sk, toward.path[toward.roused_at]!) })}</span>
        ) : g.approach ? (
          <Forecast before={sk} after={forecast(game, on.id + (on.sweep ?? ''), live!, g.approach.cell)} />
        ) : null}
        {g.stunned ? <span className="small good">{t('errands.kit.stunned')}</span> : null}
        <span className={'small' + (g.roused ? ' bad' : '')}>{t(g.roused ? 'errands.sk.roused' : `errands.sk.act_${g.act ?? 'guard'}`, { n: g.alert })}</span>
        {g.mods?.map((m) => (
          <span key={m} className="small">
            {t(`errands.sk.mod_${m}`)}
          </span>
        ))}
        {g.heard && !g.roused ? <span className="small">{t('errands.sk.heard', { at: g.heard.label })}</span> : null}
        {g.faction ? <span className="small muted">{tn('errands.sk.faction', { f: <RefChip r={g.faction} /> })}</span> : null}
        {terrainLine(sk, g.cell)}
        <span className="small muted">{t('errands.sk.alert', { n: g.alert })}</span>
        <div className="sk-btns sk-bar-dup">
          {g.acts?.[0] === 'shoot' ? (
            <Button variant="danger" onClick={() => run({ cmd: 'mission_shoot', group: sel.k })}>
              {t('errands.sk.shoot')}
            </Button>
          ) : null}
          {g.approach ? (
            <button className={'btn' + (g.acts?.[0] === 'shoot' ? '' : ' danger')} onClick={() => go(g.approach!.cell)}>
              {t('errands.sk.toward', { n: g.approach.steps })}
            </button>
          ) : g.acts?.[0] === 'shoot' ? null : (
            <span className="small faint">{t('errands.map.no_way')}</span>
          )}
          <Button onClick={() => setSel(null)}>
            {t('errands.sk.cancel')}
          </Button>
        </div>
      </div>
    );
    bar = {
      title: (
        <>
          <strong>{t('errands.map.group', { n: sel.k + 1 })}</strong> <span className="muted">{t('errands.sk.foes_n', { n: g.foes.length })}</span>
        </>
      ),
      sub: g.approach && toward?.roused_at !== undefined ? t('errands.sk.walk_roused', { n: toward.roused_at + 1, at: cellLabel(sk, toward.path[toward.roused_at]!) }) : t(g.roused ? 'errands.sk.roused' : `errands.sk.act_${g.act ?? 'guard'}`, { n: g.alert }),
      go:
        g.acts?.[0] === 'shoot' ? (
          <PrimaryKey onClick={() => run({ cmd: 'mission_shoot', group: sel.k })}>{t('errands.sk.shoot')}</PrimaryKey>
        ) : g.approach ? (
          <PrimaryKey onClick={() => go(g.approach!.cell)}>{t('errands.sk.toward', { n: g.approach.steps })}</PrimaryKey>
        ) : undefined,
      tone: 'warn',
    };
    }
  } else if (sel?.kind === 'cell') {
    const to = cellLabel(sk, sel.cell);
    card = (
      <div className="stack" style={{ gap: 8 }}>
        {route ? (
          <span className="small">
            {route.stop !== undefined
              ? t('errands.sk.walk_stop', { n: route.stop + 1, at: cellLabel(sk, route.path[route.stop]!), group: stopGroup >= 0 ? t('errands.map.group', { n: stopGroup + 1 }) : t('errands.sk.foe') })
              : route.roused !== undefined
                ? t('errands.sk.walk_roused', { n: route.roused + 1, at: cellLabel(sk, route.path[route.roused]!) })
                : t('errands.sk.walk', { n: route.path.length, at: to })}
          </span>
        ) : (
          <span className="small">{sk.ground[sel.cell] === 'wall' ? t('errands.sk.wall', { at: to }) : t('errands.sk.no_way', { at: to })}</span>
        )}
        {terrainLine(sk, sel.cell)}
        {markLine(sk, sel.cell)}
        {route && route.stop !== undefined ? <Forecast before={sk} after={forecast(game, on.id + (on.sweep ?? ''), live!, sel.cell)} /> : null}
        <div className="sk-btns sk-bar-dup">
          {route ? (
            <Button variant="primary" onClick={() => go(sel.cell)}>
              {t('errands.sk.go')}
            </Button>
          ) : null}
          <Button onClick={() => setSel(null)}>
            {t('errands.sk.cancel')}
          </Button>
        </div>
        {route ? <span className="small faint">{t('errands.sk.again')}</span> : null}
      </div>
    );
    const walkText = route
      ? route.stop !== undefined
        ? t('errands.sk.walk_stop', { n: route.stop + 1, at: cellLabel(sk, route.path[route.stop]!), group: stopGroup >= 0 ? t('errands.map.group', { n: stopGroup + 1 }) : t('errands.sk.foe') })
        : route.roused !== undefined
          ? t('errands.sk.walk_roused', { n: route.roused + 1, at: cellLabel(sk, route.path[route.roused]!) })
          : t('errands.sk.walk', { n: route.path.length, at: to })
      : sk.ground[sel.cell] === 'wall'
        ? t('errands.sk.wall', { at: to })
        : t('errands.sk.no_way', { at: to });
    bar = {
      title: walkText,
      sub: terrainLine(sk, sel.cell) ?? markLine(sk, sel.cell) ?? (route ? t('errands.sk.again') : undefined),
      go: route ? <PrimaryKey onClick={() => go(sel.cell)}>{t('errands.sk.go')}</PrimaryKey> : undefined,
      tone: route && route.stop !== undefined ? 'warn' : 'good',
    };
  } else {
    // 消息记录：操作条上写最近一条，“+”打开整页记录（能回看每一仗）。
    const chats = lines.filter((l) => l.chat).length;
    // “小队”页不写走路、待机（太多），“全部”页照写。
    const shown = logTab === 'all' ? lines : lines.filter((l) => !!l.chat === (logTab === 'town') && !(logTab === 'squad' && l.minor));
    // 操作条上写最近一件有内容的事（走路、待机不算；镇上的事也算）。
    const last = [...lines].reverse().find((l) => !l.minor);
    const foes = entered && sk.groups.some((g) => g.alive && g.foe);
    bar = {
      title: last ? (
        <span className={last.tone ?? ''}>{t('errands.sk.log_line', { step: last.step ?? 0, text: last.text })}</span>
      ) : entered ? (
        hintSeen('idle') ? t('errands.sk.log_title') : t('errands.sk.idle')
      ) : (
        t('errands.sk.idle_enter')
      ),
      sub: last ? (entered ? (hintSeen('idle') ? undefined : t('errands.sk.idle')) : t('errands.sk.idle_enter')) : undefined,
      // 待机只放地图右上角那个常驻键：这里再放一个，点了人以后同一个位置变成“说话”，容易点错
      go: watchGo ?? (foes ? (
        <PrimaryKey onClick={() => setAuto(true)}>{t('errands.map.auto')}</PrimaryKey>
      ) : undefined),
      tone: last?.tone === 'bad' ? 'warn' : 'good',
      head: t('errands.sk.log_title'),
      // 观察模式：几档速度，和“进镇”（回到选入口）
      acts: watchActs,
    };
    card = (
      <div className="stack" style={{ gap: 8 }}>
        {chats ? (
          <Tabs
            row="op-tabs sk-logtabs"
            current={logTab}
            onPick={setLogTab}
            items={[
              { id: 'squad', name: t('errands.sk.log_tab.squad') },
              { id: 'town', name: t('errands.sk.log_tab.town'), badge: <span className="muted small">{chats}</span> },
              { id: 'all', name: t('errands.sk.log_tab.all') },
            ]}
          />
        ) : null}
        {shown.length ? (
          <div className="sk-log" aria-live="polite">
            {shown.map((l) => {
              const rep = l.fight !== undefined ? fights.get(`${on.id + (on.sweep ?? '')}|${l.fight}`) : undefined;
              return (
                <div key={l.key} className={'row ' + (l.tone ?? '') + (l.chat ? ' faint' : '')} style={{ gap: 6 }}>
                  <span className="sk-step">{t('errands.sk.log_step', { n: l.step ?? 0 })}</span>
                  <span className="grow">{l.text}</span>
                  {rep ? (
                    <Button variant="ghost" small onClick={() => setOverlay({ kind: 'fight', report: rep, title: l.text })}>
                      {t('errands.sk.replay')}
                    </Button>
                  ) : null}
                </div>
              );
            })}
          </div>
        ) : null}
        <span className="small">{entered ? t('errands.sk.idle') : t('errands.sk.idle_enter')}</span>
        {entered ? (
          <div className="row wrap sk-bar-dup" style={{ gap: 8 }}>
            {sk.groups.some((g) => g.alive && g.act) ? (
              <Button small onClick={wait}>
                {t('errands.sk.wait')}
              </Button>
            ) : null}
            {sk.groups.some((g) => g.alive && g.foe) ? (
              <Button small className="sk-auto" onClick={() => setAuto(true)}>
                {t('errands.map.auto')}
              </Button>
            ) : null}
          </div>
        ) : null}
      </div>
    );
  }
  const keys: { id: Exclude<Sheet, null> | 'map'; icon: string; name: string }[] = [
    { id: 'map', icon: 'map', name: t('errands.sk.nav.map') },
    { id: 'party', icon: 'squad', name: t('errands.sk.nav.party') },
    { id: 'bag', icon: 'equip', name: t('errands.sk.nav.bag') },
    ...(sk.plans?.length && entered ? [{ id: 'build' as const, icon: 'housing', name: t('errands.sk.nav.build') }] : []),
    { id: 'leave', icon: 'route', name: t('errands.map.leave') },
  ];
  const down = sk.party.filter((p) => p.down).length;
  // 背包按格算（血瓶一格，每种道具一格），和背包里写的“几格/几格”一致。
  const bagN = (sk.potions > 0 ? 1 : 0) + (sk.kit ?? []).filter((k) => k.n > 0).length;
  const bagTotal = sk.potions + (sk.kit ?? []).reduce((n, k) => n + k.n, 0);
  return (
    <div className="skirmish-screen stage" role="dialog" aria-modal="true" aria-label={on.name}>
      {sheet === 'party' || sheet === 'bag' || panel || (overlay && overlay.kind !== 'fight') ? (
        // 和大地图一样：底栏的键打开一张盖在地图上的面板，底栏还在（人物页也开在这张面板里）。
        <div className="work sk-sheet">
          {overlay && overlay.kind === 'op' ? (
            <div className="work-body">
              <OpSheet op={overlay.op} hp={sk.party.find((m) => m.id === overlay.op)} onClose={() => setOverlay(null)} />
            </div>
          ) : overlay && overlay.kind === 'char' ? (
            <div className="work-body">
              <CharPage def={overlay.def} onClose={() => setOverlay(null)} />
            </div>
          ) : panel ? (
            <>
              <div className="sheet-head">
                <h2 className="ellipsis">{panel.title}</h2>
                <Button variant="ghost" small onClick={panel.onClose} aria-label={t('shell.sheet.close')} title={t('shell.sheet.close')}>
                  <Icon id="close" size={16} />
                </Button>
              </div>
              <div className="work-body">{panel.body}</div>
            </>
          ) : sheet === 'bag' ? (
            <>
              <div className="sheet-head">
                <h2>{t('errands.sk.nav.bag')}</h2>
                <Button variant="ghost" small onClick={() => setSheet(null)} aria-label={t('shell.sheet.close')} title={t('shell.sheet.close')}>
                  <Icon id="close" size={16} />
                </Button>
              </div>
              <div className="work-body">
                <BagPage
                  sk={sk}
                  item={item}
                  setItem={setItem}
                  onAim={(id) => {
                    setSheet(null);
                    setItem(null);
                    setSel(null);
                    setAim(id);
                  }}
                />
              </div>
            </>
          ) : (
            <>
              <div className="sheet-head">
                <h2>{t('errands.sk.nav.party')}</h2>
                <Button variant="ghost" small onClick={() => setSheet(null)} aria-label={t('shell.sheet.close')} title={t('shell.sheet.close')}>
                  <Icon id="close" size={16} />
                </Button>
              </div>
              <div className="work-body">
                <PartyPage sk={sk} onOpen={(op) => setOverlay({ kind: 'op', op })} />
              </div>
            </>
          )}
        </div>
      ) : null}
      {overlay && overlay.kind === 'fight' ? (
        <div className="sk-page">
          <FightPage o={overlay} onClose={() => setOverlay(null)} />
        </div>
      ) : null}
      <SkirmishBoard
        sk={sk}
        at={at}
        onCell={click}
        watched={watched}
        target={aimKit ? new Set(sk.ground.map((_, c) => c).filter(inReach)) : plan ? new Set(sk.ground.map((_, c) => c).filter(fits)) : new Set()}
        areas={[
          ...(aimKit && aimAt !== null ? [{ cell: aimAt, n: aimKit.area ?? 0, aim: true }] : []),
          ...(sk.marks ?? []).filter((m) => m.until && m.area).map((m) => ({ cell: m.cell, n: m.area!, aim: false })),
        ]}
        rooms={roomCells}
        marks={sk.marks}
        selected={walking?.clash ? (walking.path[walking.k] ?? null) : sel?.kind === 'group' ? sk.groups[sel.k]!.cell : sel?.kind === 'door' ? sk.entrances[sel.k]!.cell : null}
        canTap={(c) => !busy && (!entered ? sk.ground[c] === 'entrance' || groupAt(c) >= 0 : true)}
        follow={watch && sel?.kind === 'group' ? (sk.groups[sel.k]?.cell ?? null) : null}
        route={route}
        floats={floats}
        talks={talks}
        fx={boardFx}
        onSkip={walking && !walking.clash ? skipWalk : chaining ? () => setFxDone(sk.steps) : undefined}
        waitKey={entered && !busy && !auto && sk.groups.some((g) => g.alive && g.act) ? { label: t('errands.sk.wait_hold'), tap: wait, hold: () => setHolding({ step: sk.steps }), release: () => setHolding(null) } : undefined}
      />
      <div className="pills">
        <div className="pill grow stack sk-title" style={{ gap: 0, alignItems: 'flex-start', justifyContent: 'center' }}>
          <strong className="ellipsis">{sk.part ? t('errands.sk.title_part', { name: on.name, part: sk.part }) : on.name}</strong>
          {goalLine ? <span className="small muted">{goalLine}</span> : null}
          {sk.yields ? (
            <span className="small row wrap" style={{ gap: 4, alignItems: 'center' }}>
              {t('errands.sk.yields')} <Cost cost={sk.yields} />
            </span>
          ) : null}
          {sk.loot ? (
            <span className="small row wrap" style={{ gap: 4, alignItems: 'center' }}>
              {t('errands.sk.loot')} <Cost cost={sk.loot} />
            </span>
          ) : null}
        </div>
        {/* 只占一小块、离地图远一点：之前整条高的框在右上角，点地图时容易误点回家园。 */}
        <button className="pill sk-home" onClick={() => setLookingHome(true)} aria-label={t('errands.map.home')}>
          <Icon id="map" size={14} />
          <span className="small">{t('errands.map.home')}</span>
        </button>
      </div>
      <div className="dock">
        {/* 点人、点格的详情：和大地图的地块面板一样，从操作条往上展开一张，只放看的东西，地图还露着 */}
        {bar && more && !panel && !overlay ? (
          <MoreSheet>
            <div className="sk-more-sheet stack">
              <div className="sheet-head">
                <h2 className="ellipsis">{bar.head ?? bar.title}</h2>
                {bar.headExtra}
              </div>
              <div className="work-body">{card}</div>
            </div>
          </MoreSheet>
        ) : null}
        {clashRes && !sel && !sheet ? (
          // 小仗打完：结果条（第一行打赢打输，下面谁掉了血、谁倒下），“重播”开战报页
          <div className={'actionbar sk-actionbar sk-result ' + (clashLines[0]?.tone ?? '')}>
            <div className="bar-text">
              <div className="bar-main">
                <span className="bar-title">{clashLines[0]?.text ?? clashRes.title}</span>
              </div>
              {clashLines.length > 1 ? <div className="bar-sub">{clashLines.slice(1).map((l) => l.text).join(t('errands.sk.result_sep'))}</div> : null}
            </div>
            <Button small onClick={() => setOverlay({ kind: 'fight', report: clashRes.report, title: clashRes.title })}>
              {t('errands.sk.replay')}
            </Button>
            <Button small variant="ghost" onClick={() => setClashRes(null)}>
              {t('errands.sk.fight_done')}
            </Button>
          </div>
        ) : bar?.talk && !more ? (
          <button type="button" className="actionbar sk-talk" onClick={() => setHeard(null)} aria-label={t('errands.sk.talk_next')}>
            <span className="sk-talk-face">{bar.talk.face}</span>
            <span className="sk-talk-text">
              <strong className="sk-talk-who">{bar.talk.who}</strong>
              <span className="sk-talk-line">{bar.talk.line}</span>
              {bar.talk.res.map((r, i) => (
                <span key={i} className="sk-talk-res">
                  {r}
                </span>
              ))}
            </span>
            <span className="sk-talk-next" aria-hidden>
              ▼
            </span>
          </button>
        ) : bar ? (
          <div className={'actionbar sk-actionbar ' + (bar.tone ?? '')}>
            <MoreKey open={more} label={t('errands.sk.bar_more')} onClick={() => setMore(!more)} />
            <div className="bar-text">
              {/* 详情开着时名字已在面板标题上，底栏不再写一遍 */}
              {more ? null : (
                <>
                  <div className="bar-main">
                    <span className="bar-title">{bar.title}</span>
                  </div>
                  {bar.sub ? <div className="bar-sub">{bar.sub}</div> : null}
                </>
              )}
            </div>
            {bar.go}
            {bar.acts}
          </div>
        ) : (
          <div className="dock-play sk-dock">{card}</div>
        )}
        <nav className="navkeys" aria-label={t('errands.map.board')} data-lane="c">
          {keys.map((k) => {
            const onKey = k.id === 'map' ? sheet === null : sheet === k.id;
            return (
              <NavKey
                key={k.id}
                on={onKey}
                icon={k.icon}
                name={k.name}
                disabled={busy || auto}
                onClick={() => (k.id === 'map' ? nav(null) : nav(k.id))}
                extra={k.id === 'party' ? <span className="nav-bars sk-bars">{sk.party.map((p) => <i key={p.id} className={p.down ? 'bad' : p.hp * 2 < p.max ? 'warn' : 'good'} style={{ width: `${p.max ? Math.round((p.hp * 100) / p.max) : 0}%` }} />)}</span> : null}
                badge={
                  <>
                    {k.id === 'bag' && bagN > 0 ? (
                      // 件数一变（买进、用掉）就换一个角标，跳一下
                      <Badge key={bagTotal} className="sk-n sk-pulse">
                        {bagN}
                      </Badge>
                    ) : null}
                    {k.id === 'party' && down > 0 ? <Badge>!</Badge> : null}
                  </>
                }
              />
            );
          })}
        </nav>
      </div>
    </div>
  );
}

/** 一仗的回放：开打时自动播，也能从消息记录回看（大地图战报页同一个回放器）。 */
function FightPage({ o, onClose }: { o: { report: BattleReport; title: string }; onClose: () => void }) {
  return (
    <div className="sk-page">
      <Page
        title={o.title}
        icon="report"
        onClose={onClose}
        noCrumbs
        extra={
          <Button variant="primary" small onClick={onClose}>
            {t('errands.sk.fight_done')}
          </Button>
        }
      >
        <BattleReportView report={o.report} />
      </Page>
    </div>
  );
}

/** “走完、打完以后”算一次就记下来（打一仗要算整场战斗，卡片每次重画不必再算）。 */
const forecasts = new Map<string, SkirmishView | null>();
function forecast(game: { walkAfter(cell: number): SkirmishView | null }, id: string, sk: SkirmishView, cell: number): SkirmishView | null {
  const key = `${id}|${sk.steps}|${sk.at}|${sk.potions}|${sk.party.map((p) => p.hp).join(',')}|${sk.groups.map((g) => (g.acts ?? []).join('+')).join(',')}|${cell}`;
  if (!forecasts.has(key)) {
    if (forecasts.size > 64) forecasts.clear();
    forecasts.set(key, game.walkAfter(cell));
  }
  return forecasts.get(key) ?? null;
}

/** 打完预计：每人的血从多少到多少（倒下的写倒下），打输了先说打输。 */
function Forecast({ before, after }: { before: SkirmishView; after: SkirmishView | null }) {
  if (!after) return null;
  const lost = after.last_fight && !after.last_fight.won && after.last_fight.step !== before.last_fight?.step;
  const who = after.party.map((p) => {
    const q = before.party.find((x) => x.id === p.id);
    if (p.down) return { text: t('errands.sk.fc_down', { name: p.name }), tone: 'bad' };
    if (!q || q.hp === p.hp) return { text: t('errands.sk.fc_ok', { name: p.name }), tone: '' };
    return { text: t('errands.sk.fc_hp', { name: p.name, from: q.hp, to: p.hp }), tone: p.hp * 2 < p.max ? 'warn' : '' };
  });
  return (
    <div className="sk-forecast small">
      <span className={lost ? 'bad' : 'muted'}>{lost ? t('errands.sk.fc_lose') : t('errands.sk.fc')}</span>
      {who.map((w, i) => (
        <span key={i} className={w.tone}>
          {w.text}
        </span>
      ))}
    </div>
  );
}

/** 顶上第二行：这一趟要做成什么（清掉几组、救出谁），还剩几组。 */
function goalText(view: { missions?: { board: { id: string; rescue: { name: string }[] }[] } }, on: { id: string; sweep?: number; place?: boolean }, sk: SkirmishView): string {
  const left = sk.groups.filter((g) => g.alive && g.foe).length;
  if (on.place) return left ? t('errands.sk.place_left', { left }) : sk.groups.some((g) => g.alive) ? (hintSeen('place_people') ? '' : t('errands.sk.place_people')) : t('errands.sk.place_clear');
  const m = on.sweep === undefined ? view.missions?.board.find((x) => x.id === on.id) : undefined;
  const who = m?.rescue.map((r) => r.name).join(t('errands.sk.log.sep')) ?? '';
  return who ? t('errands.sk.goal_rescue', { n: sk.groups.length, left, who }) : t('errands.sk.goal', { n: sk.groups.length, left });
}

/** 队伍：和大地图“队伍”同一种页面和人物行（头像、名字、职业、施加/遇到的标签、血条），血量用小地图上现在的；
 *  点一行打开人物页。 */
function PartyPage({ sk, onOpen }: { sk: SkirmishView; onOpen: (op: number) => void }) {
  const { view } = useCtx();
  const ops = sk.party
    .map((p) => {
      const o = view.operatives.find((x) => x.id === p.id) ?? view.away?.find((x) => x.id === p.id);
      return o ? { ...o, health: { ...o.health, hp: p.hp, max: p.max, down: p.down, heal: undefined, up_in: undefined }, status: '', status_segs: undefined } : null;
    })
    .filter((o): o is NonNullable<typeof o> => !!o);
  return (
    <Section title={t('errands.sk.nav.party')} icon="squad" hint={t('errands.sk.party_n', { up: sk.party.filter((p) => !p.down).length, n: sk.party.length })}>
        <div className="list">
          {ops.map((o) => (
            <OpRow key={o.id} o={o} onClick={() => onOpen(o.id)} />
          ))}
        </div>
    </Section>
  );
}

/** 敌人一行：和队伍页的人物行一样（头像、名字、生命条），多写攻击；点开人物页。 */
function FoeRow({ r, stat, onClick }: { r: Ref; stat?: { hp: number; max: number; atk: number }; onClick?: () => void }) {
  const gone = !!stat && stat.hp <= 0;
  const pct = stat ? Math.round((Math.max(0, stat.hp) * 100) / Math.max(1, stat.max)) : 100;
  const tone = gone || pct < 30 ? 'bad' : pct < 60 ? 'warn' : 'good';
  return (
    <ListButton onClick={onClick} disabled={!onClick}>
      <div className="op-avatar">
        <Icon id={r.icon ?? ''} size={32} />
      </div>
      <div className="grow">
        <div className="row wrap" style={{ gap: 6, alignItems: 'center' }}>
          <RefChip r={r} />
          {stat && !gone ? <span className="small muted">{t('errands.sk.foe_atk', { atk: stat.atk })}</span> : null}
        </div>
        {stat ? (
          <div className={'hp ' + tone + (gone ? ' down' : '')}>
            <span className="hp-bar">
              <i style={{ width: `${pct}%` }} />
            </span>
            <span className="hp-label">{gone ? t('errands.sk.foe_gone') : t('panels.hp.now', { hp: stat.hp, max: stat.max })}</span>
          </div>
        ) : null}
      </div>
    </ListButton>
  );
}

/** 一种道具做什么（`kits.json` 的用法和放下的标签），一句话。 */
export function kitText(k: SkirmishKit): string {
  const reach = k.reach;
  const turns = k.turns ?? 0;
  const u = k.use;
  switch (u?.t) {
    case 'heal':
      return t('errands.kit.use.heal', { hp: u.hp });
    case 'decoy':
      return t('errands.kit.use.decoy', { reach, turns });
    default: {
      const tags = (k.puts ?? []).map(([r, n]) => (n > 1 ? t('errands.kit.put_n', { name: r.name, n }) : r.name)).join(t('errands.kit.put_sep'));
      return turns > 0 ? t('errands.kit.use.puts_turns', { reach, tags, turns }) : t('errands.kit.use.puts', { reach, tags });
    }
  }
}

/** 背包：和大地图仓库同一种列表（图标、名字、说明、放下的标签），点一行打开这件东西的详情；按“使用”：
 *  对人用的在队伍的人物行里选给谁（用不了的写原因），投掷的回到地图上选目标格（`onAim`）。 */
function BagPage({ sk, item, setItem, onAim }: { sk: SkirmishView; item: number | null; setItem: (k: number | null) => void; onAim: (id: string) => void }) {
  const { run, game, view } = useCtx();
  const potion = resWith('potion');
  const heal = game.balance.potion_heal;
  const items: { id: string; n: number; kit?: SkirmishKit }[] = [...(sk.potions > 0 ? [{ id: potion, n: sk.potions }] : []), ...(sk.kit ?? []).map((k) => ({ id: k.id, n: k.n, kit: k }))];
  const it = item !== null ? items[item] : undefined;
  const slots = game.balance.bag_slots;
  const hpOf = (x: { kit?: SkirmishKit }) => (x.kit ? (x.kit.use?.t === 'heal' ? x.kit.use.hp : 0) : heal);
  const desc = (x: { kit?: SkirmishKit }) => (x.kit ? kitText(x.kit) : t('errands.sk.potion_short', { hp: heal }));
  const tags = (x: { kit?: SkirmishKit }) =>
    x.kit?.puts?.length ? (
      <span className="row wrap" style={{ gap: 4 }}>
        {x.kit.puts.map(([r], i) => (
          <RefChip key={i} r={r} />
        ))}
      </span>
    ) : null;
  if (it) {
    const ops = sk.party
      .map((p) => {
        const o = view.operatives.find((x) => x.id === p.id) ?? view.away?.find((x) => x.id === p.id);
        return o ? { p, o: { ...o, health: { ...o.health, hp: p.hp, max: p.max, down: p.down, heal: undefined, up_in: undefined }, status: '', status_segs: undefined } } : null;
      })
      .filter((x): x is NonNullable<typeof x> => !!x);
    const onSelf = !it.kit?.on_cell;
    return (
      <Page title={resName(it.id)} noCrumbs onClose={() => setItem(null)}>
        <ListRow>
          <span className="op-avatar">
            <Icon id={resIcon(it.id)} size={32} />
          </span>
          <div className="grow stack" style={{ gap: 4 }}>
            <span className="row wrap" style={{ gap: 6 }}>
              <RefChip r={resRef(it.id)} /> <span className="muted">×{it.n}</span>
            </span>
            {tags(it)}
            <span className="small">{desc(it)}</span>
          </div>
        </ListRow>
        {onSelf ? (
          <Section title={t('errands.sk.pick')} icon="squad">
            <div className="list">
              {ops.map(({ p, o }) => {
                const why = p.down ? t('errands.sk.cant_down') : p.hp >= p.max ? t('errands.sk.full') : undefined;
                const use = () => (it.kit ? run({ cmd: 'mission_use', item: it.id, op: p.id }) : run({ cmd: 'mission_heal', op: p.id }));
                return (
                  <OpRow
                    key={o.id}
                    o={o}
                    right={
                      why ? (
                        <span className="small faint">{why}</span>
                      ) : (
                        <Button variant="primary" small onClick={() => use() && it.n <= 1 && setItem(null)}>
                          {t('errands.sk.use_on')} <span className="good">{t('errands.sk.after', { hp: Math.min(p.max, p.hp + hpOf(it)) })}</span>
                        </Button>
                      )
                    }
                  />
                );
              })}
            </div>
          </Section>
        ) : (
          <div className="sk-btns">
            <Button variant="primary" disabled={sk.at == null} onClick={() => onAim(it.id)}>
              {t('errands.sk.use')}
            </Button>
          </div>
        )}
      </Page>
    );
  }
  return (
    <Section title={t('errands.sk.nav.bag')} icon="equip" hint={t('errands.sk.bag_cap', { n: items.length, cap: slots })}>
      {!items.length ? (
        <Empty>{t('errands.sk.bag_empty')}</Empty>
      ) : (
        <div className="list" role="list" aria-label={t('errands.item.bar')}>
          {items.map((x, k) => (
            <ListButton key={x.id} role="listitem" aria-label={t('errands.item.slot', { name: resName(x.id), n: x.n })} onClick={() => setItem(k)}>
              <span className="op-avatar">
                <Icon id={resIcon(x.id)} size={32} />
              </span>
              <div className="grow stack" style={{ gap: 2, alignItems: 'flex-start' }}>
                <span className="row wrap" style={{ gap: 6 }}>
                  <RefChip r={resRef(x.id)} /> <span className="muted">×{x.n}</span>
                </span>
                {tags(x)}
                <span className="small muted">{desc(x)}</span>
              </div>
              <Icon id="chevron-right" size={16} />
            </ListButton>
          ))}
        </div>
      )}
      {slots > items.length ? <span className="small faint">{t('errands.sk.bag_free', { n: slots - items.length })}</span> : null}
    </Section>
  );
}

/** 结算卡上的汇总：带回、花费、卖得、用掉的东西，打赢几仗，每个人的血。 */
function TripSummary({ s }: { s: TripSum }) {
  const has = (r: Resources) => Object.values(r).some((v) => v);
  const row = (label: string, body: React.ReactNode) => (
    <div className="row wrap" style={{ gap: 6 }}>
      <span className="muted">{label}</span>
      {body}
    </div>
  );
  return (
    <div className="stack sk-end-sum" style={{ gap: 4 }}>
      {has(s.loot) ? row(t('errands.sk.sum_loot'), <Cost cost={s.loot} />) : null}
      {has(s.spent) ? row(t('errands.sk.sum_spent'), <Cost cost={s.spent} />) : null}
      {has(s.earned) ? row(t('errands.sk.sum_earned'), <Cost cost={s.earned} />) : null}
      {s.used.length
        ? row(
            t('errands.sk.sum_used'),
            s.used.map(([id, n]) => (
              <span key={id} className="small">
                {t('errands.sk.sum_item', { name: resName(id), n })}
              </span>
            )),
          )
        : null}
      {s.won ? row(t('errands.sk.sum_fights'), <span className="small">{t('errands.sk.sum_won', { n: s.won })}</span>) : null}
      {row(
        t('errands.sk.sum_people'),
        s.people.map((p) => (
          <span key={p.name} className={'small ' + (p.down ? 'bad' : p.to < p.from ? 'warn' : '')}>
            {p.down ? t('errands.sk.sum_down', { name: p.name }) : p.to < p.from ? t('errands.sk.sum_hp', { name: p.name, from: p.from, to: p.to }) : t('errands.sk.sum_ok', { name: p.name })}
          </span>
        )),
      )}
    </div>
  );
}

/** 这一趟结束后的结果卡：做成没有、最后几行记录、人在哪。 */
function EndCard({ e, onClose }: { e: Ended; onClose: () => void }) {
  return (
    <div className="skirmish-screen stage sk-end" role="dialog" aria-modal="true" aria-label={e.name}>
      <div className="sk-end-card stack" style={{ gap: 10 }}>
        <strong className={'sk-end-title ' + (e.outcome === 'won' ? 'good' : e.outcome === 'lost' ? 'bad' : '')}>{t(e.outcome === 'won' ? 'errands.sk.end_won' : e.outcome === 'lost' ? 'errands.sk.end_lost' : 'errands.sk.end_left', { name: e.name })}</strong>
        <TripSummary s={e.sum} />
        {e.log.length ? (
          <div className="sk-log">
            {e.log.filter((l) => !l.chat).slice(-4).map((l) => (
              <div key={l.key} className={l.tone ?? ''}>
                {l.text}
              </div>
            ))}
          </div>
        ) : null}
        <span className="small">{t(e.sweep ? (e.hurt ? 'errands.sk.end_squad' : 'errands.sk.end_squad_ok') : 'errands.sk.end_mail')}</span>
        <Button variant="primary" onClick={onClose}>
          {t('errands.sk.end_ok')}
        </Button>
      </div>
    </div>
  );
}
