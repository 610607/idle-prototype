import { useState } from 'react';
import { t } from '../i18n';
import { Icon } from '../icons';
import type { MissionView, ParcelView } from '../types';
import { Cost, Section, shows, useCtx } from './common';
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
  const { view, run } = useCtx();
  const box = view.mailbox ?? [];
  if (!box.length || !shows(view, 'mailbox')) return null;
  // 一键领取：按顺序逐件领，哪一件领不了就停在那里（报错照常弹出）。
  const claimAll = () => {
    const ids = box.map((p) => p.id);
    ids.every((id, i) => run({ cmd: 'claim_parcel', parcel: id }, i === ids.length - 1 ? t('errands.mailbox.claimed_all') : undefined));
  };
  return (
    <Section title={t('errands.mailbox.title')} icon="skill-parcel" tone="hazard" hint={t('errands.mailbox.hint')}>
      <div className="stack" style={{ gap: 8 }}>
        {box.length > 1 ? (
          <div className="row" style={{ justifyContent: 'flex-end' }}>
            <button className="btn small primary" onClick={claimAll}>
              {t('errands.mailbox.claim_all', { n: box.length })}
            </button>
          </div>
        ) : null}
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
            {m.on.skirmish ? null : (
              <button className="btn primary" onClick={() => run({ cmd: 'mission_fight' })}>
                {t('errands.on.fight')}
              </button>
            )}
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
