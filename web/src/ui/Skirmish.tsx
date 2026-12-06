import { useSyncExternalStore } from 'react';
import { t } from '../i18n';
import { Icon } from '../icons';
import { useCtx } from './common';
import { ClassPortrait } from './Portrait';
import { SkirmishBoard } from './SkirmishBoard';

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
import { RefChip } from './Term';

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

/** 任务的小地图（#288）：进了任务就整屏都是它，盖住家的地图和栏；打完、打输或撤出才回家。
 *  没进门时点门（或下面的按钮）选入口；进门后点一格走过去（挨着敌人就停下打），点敌人走到它
 *  旁边。棋盘画成斜视角（SkirmishBoard.tsx）：全队画成领头的人（出门的职业服装）；敌人一组画一个，
 *  数字是组号，淡黄是还在的组的警戒范围。下面是每组的“走过去”、队员的伤，最底下自动打完。 */
export function SkirmishScreen() {
  const { view, run } = useCtx();
  const on = view.missions?.on;
  const sk = on?.skirmish;
  const looking = useLookingHome();
  if (!on || !sk || view.phase !== 'active' || looking) return null;
  const entered = sk.at !== null;
  const alive = sk.groups.filter((g) => g.alive);
  const dist = (a: number, b: number) => Math.abs((a % sk.w) - (b % sk.w)) + Math.abs(Math.floor(a / sk.w) - Math.floor(b / sk.w));
  const watched = (c: number) => alive.some((g) => dist(c, g.cell) <= g.alert);
  const target = new Set(alive.flatMap((g) => (g.approach ? [g.approach.cell] : [])));
  const click = (c: number) => {
    if (!entered) {
      const k = sk.entrances.findIndex((e) => e.cell === c);
      if (k >= 0) run({ cmd: 'mission_enter', entrance: k });
      return;
    }
    const g = alive.find((x) => x.cell === c);
    const to = g ? g.approach?.cell : c;
    if (to !== undefined && to !== sk.at && sk.ground[to] !== 'wall') run({ cmd: 'mission_walk', cell: to });
  };
  return (
    <div className="skirmish-screen" role="dialog" aria-modal="true" aria-label={on.name}>
      <div className="skirmish-head row" style={{ gap: 8 }}>
        <div className="grow stack" style={{ gap: 2 }}>
          <strong>{on.name}</strong>
          <span className="small muted">{t('errands.map.steps', { steps: sk.steps })}</span>
        </div>
        <button className="btn small" onClick={() => setLookingHome(true)}>
          {t('errands.map.home')}
        </button>
        <button className="btn small" onClick={() => run({ cmd: 'mission_leave' }, t(on.sweep !== undefined ? 'errands.map.left_sweep' : 'errands.map.left'))}>
          {t('errands.map.leave')}
        </button>
      </div>
      <div className="skirmish-body stack" style={{ gap: 10 }}>
        <span className="small">{entered ? t('errands.map.hint_walk') : t('errands.map.hint_enter')}</span>
        <SkirmishBoard sk={sk} onCell={click} watched={watched} target={target} canTap={(c) => (!entered ? sk.ground[c] === 'entrance' : sk.ground[c] !== 'wall' && c !== sk.at)} />
        {sk.last_fight ? (
          <span className="small muted">
            {t(sk.last_fight.won ? 'errands.map.fight_won' : 'errands.map.fight_lost', { at: sk.last_fight.label, n: sk.last_fight.groups })}
          </span>
        ) : null}
        {entered ? (
          <div className="stack" style={{ gap: 6 }}>
            {sk.groups.map((g, k) =>
              g.alive ? (
                <div key={k} className="row wrap small" style={{ gap: 4 }}>
                  <span className="chip">{t('errands.map.group', { n: k + 1 })}</span>
                  {g.foes.map((r, i) => (
                    <RefChip key={i} r={r} compact />
                  ))}
                  <span className="grow" />
                  {g.approach ? (
                    <button className="btn small" onClick={() => run({ cmd: 'mission_walk', cell: g.approach!.cell })}>
                      {t('errands.map.toward', { steps: g.approach.steps })}
                    </button>
                  ) : (
                    <span className="faint">{t('errands.map.no_way')}</span>
                  )}
                </div>
              ) : null,
            )}
          </div>
        ) : (
          <div className="row wrap" style={{ gap: 6 }}>
            {sk.entrances.map((e, k) => (
              <button key={k} className="btn small" onClick={() => run({ cmd: 'mission_enter', entrance: k })}>
                {t('errands.map.enter', { at: e.label })}
              </button>
            ))}
          </div>
        )}
        <div className="row wrap" style={{ gap: 8 }}>
          {sk.party.map((p, i) => (
            <div key={i} className="row" style={{ gap: 6, minWidth: 150 }}>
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
      </div>
      <div className="skirmish-foot">
        <button className="btn primary" onClick={() => run({ cmd: 'mission_fight' })}>
          {t('errands.map.auto')}
        </button>
      </div>
    </div>
  );
}
