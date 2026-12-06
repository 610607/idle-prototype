import { useFigure } from '../art/figures';
import { t } from '../i18n';
import { useCtx } from './common';
import { ClassPortrait, classBust, enemyBust } from './Portrait';
import { RefChip } from './Term';

/** 任务的小地图（#288）：进了任务就整屏都是它，盖住家的地图和栏；打完、打输或撤出才回家。
 *  没进门时点门（或下面的按钮）选入口；进门后点一格走过去（挨着敌人就停下打），点敌人走到它
 *  旁边。全队一起走，画成领头的人（出门的职业服装）；敌人一组画一个，数字是组号，淡色是还在的
 *  组的警戒范围。下面是每组的“走过去”、队员的伤，最底下自动打完。 */
export function SkirmishScreen() {
  const { view, run } = useCtx();
  const on = view.missions?.on;
  const sk = on?.skirmish;
  if (!on || !sk || view.phase !== 'active') return null;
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
  const leader = sk.party.find((p) => !p.down) ?? sk.party[0];
  return (
    <div className="skirmish-screen" role="dialog" aria-modal="true" aria-label={on.name}>
      <div className="skirmish-head row" style={{ gap: 8 }}>
        <div className="grow stack" style={{ gap: 2 }}>
          <strong>{on.name}</strong>
          <span className="small muted">{t('errands.map.steps', { steps: sk.steps })}</span>
        </div>
        <button className="btn small" onClick={() => run({ cmd: 'mission_leave' }, t('errands.map.left'))}>
          {t('errands.map.leave')}
        </button>
      </div>
      <div className="skirmish-body stack" style={{ gap: 10 }}>
        <span className="small">{entered ? t('errands.map.hint_walk') : t('errands.map.hint_enter')}</span>
        <div
          className="skirmish-map"
          style={{ gridTemplateColumns: `repeat(${sk.w}, 1fr)`, width: `min(100%, ${sk.w * 56}px, calc((100dvh - 360px) * ${sk.w / sk.h}))` }}
        >
          {sk.ground.map((g, c) => {
            const grp = sk.groups.findIndex((x) => x.alive && x.cell === c);
            const here = sk.at === c;
            const door = !entered && g === 'entrance';
            const go = entered && g !== 'wall' && !here;
            const cls = ['sk-cell', 'sk-' + g, watched(c) && g !== 'wall' ? 'sk-watched' : '', target.has(c) ? 'sk-target' : '', door ? 'sk-door' : ''].join(' ');
            return (
              <button key={c} className={cls} disabled={!(door || go || grp >= 0)} onClick={() => click(c)} aria-label={grp >= 0 ? t('errands.map.group', { n: grp + 1 }) : undefined}>
                {here && leader ? <Token id={classBust(leader.class, true)} /> : null}
                {grp >= 0 ? (
                  <>
                    <Token id={enemyBust(sk.groups[grp]!.foes[0]?.id ?? '')} />
                    <span className="sk-num">{grp + 1}</span>
                  </>
                ) : null}
              </button>
            );
          })}
        </div>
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

/** 小地图格子里的一张棋子图（还没算好时空着）。 */
function Token({ id }: { id: string | undefined }) {
  const url = useFigure(id);
  return url ? <img className="sk-token" src={url} alt="" /> : null;
}
