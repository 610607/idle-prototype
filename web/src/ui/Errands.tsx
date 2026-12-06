import { useState } from 'react';
import { t } from '../i18n';
import { Icon } from '../icons';
import type { MissionView, ParcelView, SkirmishView } from '../types';
import { useFigure } from '../art/figures';
import { Cost, Section, shows, useCtx } from './common';
import { ClassPortrait, classBust, enemyBust } from './Portrait';
import { RefChip } from './Term';

/** 家的出门（#257、#259、#260，家与远征骨架第 5 步）：暂停键、信箱、任务板。放在总部页最上面，
 *  位置等界面布局方案定了再挪。 */
export function HomeErrands() {
  const { view } = useCtx();
  if (view.phase !== 'active') return null;
  return (
    <>
      <PauseLine />
      <Mailbox />
      <MissionBoard />
    </>
  );
}

/** 暂停这张图（前期用：来潮预告时先停下来摆好）。在小地图里时只随步数走，不能暂停。 */
function PauseLine() {
  const { view, run } = useCtx();
  if (!shows(view, 'pause') || view.mode === 'stepping') return null;
  const paused = view.mode === 'paused';
  return (
    <div className={'card row ' + (paused ? 'striped' : '')} style={{ gap: 8 }}>
      <Icon id={paused ? 'alert' : 'clock'} size={20} />
      <span className="grow small">{paused ? t('errands.paused') : t('errands.pause_hint')}</span>
      <button className={'btn small' + (paused ? ' primary' : '')} onClick={() => run({ cmd: paused ? 'resume' : 'pause' }, paused ? t('errands.resumed') : t('errands.paused_done'))}>
        {paused ? t('errands.resume') : t('errands.pause')}
      </button>
    </div>
  );
}

function Mailbox() {
  const { view } = useCtx();
  const box = view.mailbox ?? [];
  if (!box.length || !shows(view, 'mailbox')) return null;
  return (
    <Section title={t('errands.mailbox.title')} icon="skill-parcel" tone="hazard" hint={t('errands.mailbox.hint')}>
      <div className="stack" style={{ gap: 8 }}>
        {box.map((p) => (
          <ParcelRow key={p.id} p={p} />
        ))}
      </div>
    </Section>
  );
}

function ParcelRow({ p }: { p: ParcelView }) {
  const { run } = useCtx();
  const hasRes = Object.values(p.resources).some((n) => (n ?? 0) > 0);
  return (
    <div className="card row wrap" style={{ gap: 8 }}>
      <div className="grow stack" style={{ gap: 4 }}>
        {p.people.length ? <span className="small">{t('errands.mailbox.people', { names: p.people.join(t('common.list_sep')) })}</span> : null}
        {p.items.length ? (
          <span className="row wrap" style={{ gap: 4 }}>
            {p.items.map((r, i) => (
              <RefChip key={i} r={r} compact />
            ))}
          </span>
        ) : null}
        {hasRes ? <Cost cost={p.resources} /> : null}
      </div>
      <button className="btn small primary" onClick={() => run({ cmd: 'claim_parcel', parcel: p.id }, t('errands.mailbox.claimed'))}>
        {t('errands.mailbox.claim')}
      </button>
    </div>
  );
}

function MissionBoard() {
  const { view, run } = useCtx();
  const m = view.missions;
  if (!m || !shows(view, 'missions')) return null;
  return (
    <Section title={t('errands.board.title')} icon="route" hint={t('errands.board.hint')}>
      <div className="stack" style={{ gap: 8 }}>
        {m.on ? (
          <div className="card striped stack" style={{ gap: 6 }}>
            <strong>{t('errands.on.title', { name: m.on.name })}</strong>
            <span className="small muted">{t('errands.on.people', { names: m.on.people.join(t('common.list_sep')), steps: m.on.steps })}</span>
            {m.on.skirmish ? <SkirmishPanel sk={m.on.skirmish} /> : null}
            <div className="row wrap" style={{ gap: 8 }}>
              <button className="btn primary" onClick={() => run({ cmd: 'mission_fight' })}>
                {m.on.skirmish ? t('errands.map.auto') : t('errands.on.fight')}
              </button>
              {m.on.skirmish ? (
                <button className="btn" onClick={() => run({ cmd: 'mission_leave' }, t('errands.map.left'))}>
                  {t('errands.map.leave')}
                </button>
              ) : null}
            </div>
          </div>
        ) : null}
        {m.board.map((x) => (
          <MissionCard key={x.id} m={x} busy={!!m.on} />
        ))}
      </div>
    </Section>
  );
}

/** 板上一个任务：说明、档、敌人、打赢带回什么；挑人（闲着、没倒下的，至多 party_max 个）出发。 */
function MissionCard({ m, busy }: { m: MissionView; busy: boolean }) {
  const { view, run } = useCtx();
  const idle = view.operatives.filter((o) => o.assignment.t === 'idle' && !o.health.down);
  const [picked, setPicked] = useState<number[]>([]);
  const chosen = picked.filter((id) => idle.some((o) => o.id === id));
  const toggle = (id: number) =>
    setPicked(chosen.includes(id) ? chosen.filter((x) => x !== id) : chosen.length < m.party_max ? [...chosen, id] : chosen);
  const hasRes = Object.values(m.reward).some((n) => (n ?? 0) > 0);
  return (
    <div className="card stack" style={{ gap: 6 }}>
      <div className="row" style={{ gap: 8 }}>
        <strong className="grow">{m.name}</strong>
        <span className="chip">{t('errands.board.level', { n: m.level })}</span>
      </div>
      <span className="small">{m.desc}</span>
      <span className="small muted">{t('errands.board.limits', { party: m.party_max, mins: Math.round(m.secs / 60) })}</span>
      <div className="row wrap small" style={{ gap: 4 }}>
        <span className="muted">{t('errands.board.foes')}</span>
        {m.waves.flat().map((r, i) => (
          <RefChip key={i} r={r} compact />
        ))}
      </div>
      <div className="row wrap small" style={{ gap: 4 }}>
        <span className="muted">{t('errands.board.reward')}</span>
        {m.rescue.map((r, i) => (
          <RefChip key={'r' + i} r={r} compact />
        ))}
        {hasRes ? <Cost cost={m.reward} /> : null}
      </div>
      {busy ? (
        <span className="small faint">{t('errands.board.busy')}</span>
      ) : idle.length ? (
        <>
          <div className="row wrap" style={{ gap: 4 }}>
            {idle.map((o) => (
              <label key={o.id} className="switch small">
                <input type="checkbox" checked={chosen.includes(o.id)} onChange={() => toggle(o.id)} />
                <RefChip r={o.ref} compact />
              </label>
            ))}
          </div>
          <button
            className="btn primary small"
            disabled={!chosen.length}
            onClick={() => {
              if (run({ cmd: 'start_mission', mission: m.id, people: chosen, items: [] }, t('errands.board.left', { name: m.name }))) setPicked([]);
            }}
          >
            {t('errands.board.go', { n: chosen.length })}
          </button>
        </>
      ) : (
        <span className="small faint">{t('errands.board.nobody')}</span>
      )}
    </div>
  );
}

/** 任务的小地图（#288）：没进门时点一个入口进门；进门后点一格走过去（挨着敌人就停下打），点敌人
 *  走到它旁边。全队一起走，画成一个人（领头的，出门的职业服装）；敌人一组画一个，数字是组号，
 *  淡色是还在的组的警戒范围。下面每组一个“走向”按钮，再下面是队员的伤。 */
function SkirmishPanel({ sk }: { sk: SkirmishView }) {
  const { run } = useCtx();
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
    <div className="stack" style={{ gap: 8 }}>
      <span className="small">{entered ? t('errands.map.hint_walk') : t('errands.map.hint_enter')}</span>
      <div className="skirmish-map" style={{ gridTemplateColumns: `repeat(${sk.w}, 1fr)`, maxWidth: sk.w * 40 }}>
        {sk.ground.map((g, c) => {
          const grp = sk.groups.findIndex((x) => x.alive && x.cell === c);
          const here = sk.at === c;
          const door = !entered && g === 'entrance';
          const go = entered && g !== 'wall' && !here;
          const cls = ['sk-cell', 'sk-' + g, watched(c) && g !== 'wall' ? 'sk-watched' : '', target.has(c) ? 'sk-target' : '', door ? 'sk-door' : ''].join(' ');
          return (
            <button
              key={c}
              className={cls}
              disabled={!(door || go || grp >= 0)}
              onClick={() => click(c)}
              aria-label={grp >= 0 ? t('errands.map.group', { n: grp + 1 }) : undefined}
            >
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
      {sk.last_fight ? (
        <span className="small muted">
          {t(sk.last_fight.won ? 'errands.map.fight_won' : 'errands.map.fight_lost', { at: sk.last_fight.label, n: sk.last_fight.groups })}
        </span>
      ) : null}
      <div className="row wrap" style={{ gap: 8 }}>
        {sk.party.map((p, i) => (
          <div key={i} className="row" style={{ gap: 6, minWidth: 140 }}>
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
  );
}

/** 小地图格子里的一张棋子图（还没算好时空着）。 */
function Token({ id }: { id: string | undefined }) {
  const url = useFigure(id);
  return url ? <img className="sk-token" src={url} alt="" /> : null;
}
