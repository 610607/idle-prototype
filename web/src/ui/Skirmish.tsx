import { useEffect, useSyncExternalStore } from 'react';
import { t } from '../i18n';
import { Icon } from '../icons';
import { useCtx } from './common';
import { ClassPortrait } from './Portrait';
import { SkirmishBoard, STEP_MS } from './SkirmishBoard';
import { reducedMotion } from './Fx';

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
import type { SkirmishView, View } from '../types';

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
      <button className="btn small" disabled={n <= 0} onClick={() => setN(n - 1)} aria-label={t('errands.potion.less')}>
        −
      </button>
      <button className="btn small" disabled={n >= have} onClick={() => setN(n + 1)} aria-label={t('errands.potion.more')}>
        +
      </button>
      <button className="btn small" disabled={med < cost} onClick={() => run({ cmd: 'brew', n: 1 }, t('errands.potion.brewed'))}>
        {t('errands.potion.brew')}
      </button>
      <span className="muted">{tn('errands.potion.brew_cost', { cost, medicine: <RefChip r={resRef(resWith('healing'))} compact /> })}</span>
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
    <button className="btn primary sk-back" onClick={() => setLookingHome(false)}>
      <Icon id="route" size={16} />
      <span className="ellipsis">{t('now.mission_back', { name: on.name })}</span>
    </button>
  );
}

/** 道具栏有几格（以后带进小地图的道具多了，一样一格）。 */
const ITEM_SLOTS = 4;

/** 小地图的道具栏（设计者 12-07：道具点开栏位使用，不单写按钮）：带进来的道具一样占一格，写着剩几个；
 *  点开一格看它是什么、选给谁用（血瓶：还站着、掉了血的人；倒下的人用不了）。现在只有血瓶。 */
function ItemBar({ sk, busy }: { sk: SkirmishView; busy: boolean }) {
  const { run, game } = useCtx();
  const [open, setOpen] = useState<number | null>(null);
  const potion = resWith('potion');
  const items = sk.potions > 0 ? [{ id: potion, n: sk.potions }] : [];
  const item = open !== null ? items[open] : undefined;
  const who = sk.party.filter((p) => !p.down && p.hp < p.max);
  return (
    <div className="stack" style={{ gap: 6 }}>
      <div className="sk-items" role="toolbar" aria-label={t('errands.item.bar')}>
        {Array.from({ length: Math.max(ITEM_SLOTS, items.length) }, (_, k) => {
          const it = items[k];
          return it ? (
            <button
              key={k}
              type="button"
              className={'sk-slot' + (open === k ? ' on' : '')}
              disabled={busy}
              aria-expanded={open === k}
              aria-label={t('errands.item.slot', { name: resName(it.id), n: it.n })}
              title={resName(it.id)}
              onClick={() => setOpen(open === k ? null : k)}
            >
              <Icon id={resIcon(it.id)} size={24} />
              <span className="sk-slot-n">{it.n}</span>
            </button>
          ) : (
            <span key={k} className="sk-slot empty" aria-hidden />
          );
        })}
      </div>
      {item && !busy ? (
        <div className="sk-use stack" style={{ gap: 6 }}>
          <span className="small">{tn('errands.item.potion', { potion: <RefChip r={resRef(item.id)} compact />, hp: game.balance.potion_heal })}</span>
          {who.length ? (
            <div className="row wrap" style={{ gap: 6 }}>
              {who.map((p) => (
                <button key={p.id} className="btn small" onClick={() => run({ cmd: 'mission_heal', op: p.id }) && sk.potions <= 1 && setOpen(null)}>
                  {t('errands.item.use_on', { name: p.name, hp: p.hp, max: p.max })}
                </button>
              ))}
            </div>
          ) : (
            <span className="small faint">{t('errands.item.nobody')}</span>
          )}
        </div>
      ) : null}
    </div>
  );
}

/** 走路的动画：从哪一张局面开始画（走之前的），走过的格子，现在到第几格，在第几格停下开打。 */
type Walking = { sk: SkirmishView; path: number[]; k: number; fightAt?: number; clash: boolean };

/** 任务的小地图（#288）：进了任务就整屏都是它，盖住家的地图和栏；打完、打输或撤出才回家。
 *  和大地图同一个地图画面（设计者 12-07）：能拖动、缩放，顶上浮着任务名和“看家”“撤出”，底下浮着
 *  点中的敌人、队员的伤和血瓶、自动打完。没进门时点门进去；进门后点一格，小队像下棋一样一格一格
 *  走过去（引擎先给走路预演，`previewWalk`），挨着敌人就停下打；点敌人先看是谁，再走过去打。 */
export function SkirmishScreen() {
  const { view, run, game } = useCtx();
  const on = view.missions?.on;
  const live = on?.skirmish;
  const looking = useLookingHome();
  const [sel, setSel] = useState<number | null>(null);
  const [walking, setWalking] = useState<Walking | null>(null);
  // 一格一格往前走；走到开打的那一格停一下，再换成打完的局面。
  useEffect(() => {
    if (!walking) return;
    const last = walking.k >= walking.path.length - 1;
    const atFight = walking.fightAt === walking.k;
    const wait = atFight && !walking.clash ? STEP_MS : atFight ? 600 : STEP_MS;
    const id = window.setTimeout(() => {
      if (atFight && !walking.clash) setWalking({ ...walking, clash: true });
      else if (last) setWalking(null);
      else setWalking({ ...walking, k: walking.k + 1 });
    }, wait);
    return () => window.clearTimeout(id);
  }, [walking]);
  // 走的时候画走之前的局面（打完以后、或者这一趟已经结束了，才换）。
  const sk = walking && !(walking.clash && live) ? walking.sk : live;
  if (!on || !sk || view.phase !== 'active' || looking) return null;
  const at = walking ? walking.path[walking.k]! : sk.at;
  const entered = at !== null;
  const alive = sk.groups.filter((g) => g.alive);
  const dist = (a: number, b: number) => Math.abs((a % sk.w) - (b % sk.w)) + Math.abs(Math.floor(a / sk.w) - Math.floor(b / sk.w));
  const watched = (c: number) => alive.some((g) => dist(c, g.cell) <= g.alert);
  const picked = sel !== null && !walking ? sk.groups.findIndex((g) => g.alive && g.cell === sel) : -1;
  const target = new Set(picked >= 0 && sk.groups[picked]!.approach ? [sk.groups[picked]!.approach!.cell] : []);
  /** 下走路的命令，再按预演一格一格画过去（旧的 WebAssembly 没有预演、或者减少动画时直接跳）。 */
  const go = (cell: number) => {
    if (walking || !live) return;
    const entrance = live.at === null ? live.entrances.findIndex((e) => e.cell === cell) : -1;
    if (live.at === null && entrance < 0) return;
    const pv = game.previewWalk(cell);
    setSel(null);
    if (!run(entrance >= 0 ? { cmd: 'mission_enter', entrance } : { cmd: 'mission_walk', cell })) return;
    if (pv.ok && pv.path.length && !reducedMotion()) setWalking({ sk: live, path: pv.path, k: 0, fightAt: pv.fight_at, clash: false });
  };
  const click = (c: number) => {
    if (!entered) return go(c);
    if (alive.some((g) => g.cell === c)) return setSel(sel === c ? null : c);
    if (c !== at && sk.ground[c] !== 'wall') go(c);
  };
  const group = picked >= 0 ? sk.groups[picked]! : undefined;
  const busy = walking !== null;
  return (
    <div className="skirmish-screen stage" role="dialog" aria-modal="true" aria-label={on.name}>
      <SkirmishBoard
        sk={sk}
        at={at}
        onCell={click}
        watched={watched}
        target={target}
        selected={walking?.clash ? (walking.path[walking.k] ?? null) : sel}
        canTap={(c) => !busy && (!entered ? sk.ground[c] === 'entrance' : sk.ground[c] !== 'wall' && c !== at)}
      />
      <div className="pills">
        <div className="pill grow stack sk-title" style={{ gap: 0, alignItems: 'flex-start', justifyContent: 'center' }}>
          <strong className="ellipsis">{on.name}</strong>
          <span className="small muted">{t('errands.map.steps', { steps: sk.steps })}</span>
        </div>
        <button className="pill" onClick={() => setLookingHome(true)}>
          {t('errands.map.home')}
        </button>
        <button className="pill" disabled={busy} onClick={() => run({ cmd: 'mission_leave' }, t(on.sweep !== undefined ? 'errands.map.left_sweep' : 'errands.map.left'))}>
          {t('errands.map.leave')}
        </button>
      </div>
      <div className="dock">
        <div className="dock-play sk-dock">
          {group ? (
            <div className="sk-sheet stack" style={{ gap: 6 }}>
              <div className="row wrap small" style={{ gap: 4, alignItems: 'center' }}>
                <span className="chip">{t('errands.map.group', { n: picked + 1 })}</span>
                {group.foes.map((r, i) => (
                  <RefChip key={i} r={r} compact />
                ))}
                <span className="grow" />
                <button className="btn small" onClick={() => setSel(null)}>
                  {t('errands.map.close')}
                </button>
              </div>
              {group.approach ? (
                <button className="btn primary small" onClick={() => go(group.approach!.cell)}>
                  {t('errands.map.toward', { steps: group.approach.steps })}
                </button>
              ) : (
                <span className="small faint">{t('errands.map.no_way')}</span>
              )}
            </div>
          ) : (
            <span className="small">{entered ? t('errands.map.hint_walk') : t('errands.map.hint_enter')}</span>
          )}
          {sk.last_fight && !busy ? (
            <span className="small muted">{t(sk.last_fight.won ? 'errands.map.fight_won' : 'errands.map.fight_lost', { at: sk.last_fight.label, n: sk.last_fight.groups })}</span>
          ) : null}
          <div className="row wrap" style={{ gap: 8 }}>
            {sk.party.map((p, i) => (
              <div key={i} className="row" style={{ gap: 6, minWidth: 150, flex: '1 1 150px' }}>
                <ClassPortrait cls={p.class} size={48} out />
                <div className="stack grow" style={{ gap: 2 }}>
                  <span className="small">{p.name}</span>
                  <span className={'bar ' + (p.down ? 'bad' : p.hp * 2 < p.max ? 'warn' : 'good')}>
                    <i style={{ width: `${p.max ? Math.round((p.hp * 100) / p.max) : 0}%` }} />
                  </span>
                  <span className="small faint">{p.down ? t('errands.map.down') : t('errands.map.hp', { hp: p.hp, max: p.max })}</span>
                </div>
              </div>
            ))}
          </div>
          <ItemBar sk={sk} busy={busy} />
          <button className="btn primary" disabled={busy} onClick={() => run({ cmd: 'mission_fight' })}>
            {t('errands.map.auto')}
          </button>
        </div>
      </div>
    </div>
  );
}
