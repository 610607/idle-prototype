import { useRef, useState } from 'react';
import { t } from '../i18n';
import { Icon } from '../icons';
import type { MissionView, ParcelView } from '../types';
import { Cost, Section, shows, useCtx } from './common';
import { useLayer } from './layers';
import { RefChip } from './Term';
import { KitPicker, PotionPicker, useKit, usePotions } from './Skirmish';

/** 家的出门（#257、#259、#260）：任务板。放在总部页最上面，拆总部时挪到“出门”。暂停和信箱在顶栏
 *  （界面结构 N1，#333）。 */
export function HomeErrands() {
  const { view } = useCtx();
  if (view.phase !== 'active') return null;
  return <MissionBoard />;
}

/** 顶栏的暂停键（前期用：敌袭预告时先停下来摆好）。停着时亮起来；在小地图里时家只随步数走，不出。 */
export function PauseKey() {
  const { view, run } = useCtx();
  if (view.phase !== 'active' || !shows(view, 'pause') || view.mode === 'stepping') return null;
  const paused = view.mode === 'paused';
  const label = paused ? t('errands.paused') : t('errands.pause_hint');
  return (
    <button
      className={'pill round pause-key' + (paused ? ' on' : '')}
      onClick={() => run({ cmd: paused ? 'resume' : 'pause' }, paused ? t('errands.resumed') : t('errands.paused_done'))}
      aria-pressed={paused}
      aria-label={paused ? t('errands.resume') : t('errands.pause')}
      title={label}
    >
      <Icon id={paused ? 'play' : 'pause'} size={16} />
    </button>
  );
}

/** 顶栏的信箱键：有包裹才出，带件数；点开是信箱。 */
export function MailKey() {
  const { view } = useCtx();
  const [open, setOpen] = useState(false);
  const key = useRef<HTMLButtonElement>(null);
  const pop = useRef<HTMLDivElement>(null);
  const n = view.mailbox?.length ?? 0;
  const live = view.phase === 'active' && n > 0 && shows(view, 'mailbox');
  useLayer(open && live, 'popover', () => setOpen(false), () => [key.current, pop.current]);
  if (!live) return null;
  return (
    <>
      <button ref={key} className="pill round mail-key" onClick={() => setOpen((o) => !o)} aria-expanded={open} aria-label={t('errands.mailbox.key', { n })} title={t('errands.mailbox.key', { n })}>
        <Icon id="skill-parcel" size={16} />
        <span className="badge hazard">{n}</span>
      </button>
      {open ? (
        <div ref={pop} className="menu-pop mail-pop" data-layer="popover">
          <Mailbox />
        </div>
      ) : null}
    </>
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
  const [potions, setPotions] = usePotions();
  const [kit, setKit] = useKit(potions);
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
          {m.small_map ? <PotionPicker n={potions} setN={setPotions} /> : null}
          {m.small_map ? <KitPicker kit={kit} setKit={setKit} potions={potions} /> : null}
          <button
            className="btn primary small"
            disabled={!chosen.length}
            onClick={() => {
              if (run({ cmd: 'start_mission', mission: m.id, people: chosen, items: [], potions: m.small_map ? potions : 0, kit: m.small_map ? kit : [] }, t('errands.board.left', { name: m.name }))) setPicked([]);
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
