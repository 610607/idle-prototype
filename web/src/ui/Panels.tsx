import { useEffect, useRef, useState, useSyncExternalStore, type ReactNode } from 'react';
import { useLayer } from './layers';
import { t, tn } from '../i18n';
import { Icon } from '../icons';
import type { ArmoryView, OpView, PendingView, Ref, TideView, View } from '../types';
import { resWith } from '../resources';
import { Bar, Cost, fastPace, fmtAgo, fmtClock, fmtIn, Rarity, Section, shows, softDisabled, TagIO, useCtx } from './common';
import { cardRef, districtRef, opRef, RefChip, resRef, Said, TagChip, Term, TileLink, useGlossary } from './Term';
import { ReactionLedger } from './Codex';
import { startPlan } from './Plan';
import { HomeErrands } from './Errands';

export const PENDING_ICON: Record<string, string> = {
  map: 'map',
  alert: 'alert',
  claim: 'check',
  candidate: 'candidate',
  policy: 'policy',
  route: 'route',
  defend: 'garrison',
  research: 'trait-book',
  equip: 'equip',
  alert_more: 'alert',
  defend_more: 'garrison',
};

export function TideStrip() {
  const { game, view, now, open, flyToTile } = useCtx();
  const fast = fastPace(view);
  const H = fast && view.pace ? view.pace.tide_horizon : game.balance.tide_horizon;
  const unit = fast ? 60 : 3600;
  const last = Math.max(1, Math.round(H / unit));
  const W = 480;
  const lost = view.tide.filter((e) => !e.held && !e.skipped).length;
  const x = (tm: number) => 4 + ((tm - now) / H) * (W - 8);
  const hours = Array.from({ length: last + 1 }, (_, k) => k);
  const title = fast ? t('panels.tide_strip.title_min', { m: last }) : t('panels.tide_strip.title', { h: last });
  const lanes: number[] = [];
  const marks = view.tide
    .filter((e) => e.t - now <= H)
    .map((e) => {
      const px = x(e.t);
      let lane = 0;
      while (lanes[lane] !== undefined && px - lanes[lane]! < 7) lane++;
      lanes[lane] = px;
      return { e, px, lane: Math.min(lane, 2) };
    });
  return (
    <div className="tide-strip">
      <div className="head">
        <span className="section-badge">
          <Icon id="tide" />
        </span>
        <h4>{title}</h4>
        <span className="grow">
          {t('panels.tide_strip.count', { n: view.tide.length })}
          {lost ? <b className="bad">{t('panels.tide_strip.lost', { n: lost })}</b> : <span className="good">{t('panels.tide_strip.all_held')}</span>}
        </span>
        <button className="btn ghost small" onClick={() => open({ kind: 'tide' }, true)}>
          {t('panels.tide_strip.full_table')}
        </button>
      </div>
      <svg viewBox={`0 0 ${W} 40`} preserveAspectRatio="none" role="img" aria-label={title}>
        <rect x={0} y={4} width={W} height={22} fill="var(--sunk)" />
        {hours.map((h) => (
          <g key={h}>
            <rect x={x(now + h * unit) - 0.5} y={fast || h % 4 === 0 ? 4 : 20} width={1} height={fast || h % 4 === 0 ? 22 : 6} fill="var(--line)" />
            {fast || h % 3 === 0 ? (
              <text x={x(now + h * unit)} y={38} textAnchor={h === 0 ? 'start' : h === last ? 'end' : 'middle'}>
                {h === 0 ? t('panels.tide_strip.now') : fast ? t('panels.tide_strip.in_min', { m: h }) : fmtClock(now + h * unit)}
              </text>
            ) : null}
          </g>
        ))}
        {marks.map(({ e, px, lane }, k) => (
          <g
            key={k}
            className="tick"
            onClick={() => flyToTile(e.tile)}
          >
            <rect
              x={px - 2.5}
              y={6 + lane * 6.5}
              width={5}
              height={5.5}
              fill={e.skipped ? 'var(--ink-3)' : e.held ? 'var(--ink-2)' : 'var(--bad)'}
              opacity={e.skipped ? 0.5 : 1}
            />
            <title>
              {t('panels.tide_strip.mark', {
                time: fmtClock(e.t),
                tile: e.tile_ref.name,
                result: e.skipped ? t('panels.tide.skipped') : e.held ? t('panels.tide.held') : t('panels.tide_strip.lost_wave', { wave: String(e.lost_wave) }),
              })}
            </title>
          </g>
        ))}
      </svg>
    </div>
  );
}

/** 见习任务。`undone`：只列还没做完的（挂机下拉里，做完能领的已经在上面一条条列着）。 */
export function Apprentice({ undone }: { undone?: boolean }) {
  const { view, run } = useCtx();
  const g = useGlossary();
  const tasks = view.tasks;
  const list = tasks?.open.filter((x) => !undone || !x.done) ?? [];
  if (!tasks || !list.length) return null;
  return (
    <Section title={t('panels.tasks.title')} icon="check" tone="hazard" hint={`${tasks.claimed}/${tasks.total}`}>
      <div className="stack" style={{ gap: 6 }}>
        {list.map((x) => (
          <div key={x.id} className={'task-item' + (x.done ? ' done' : '')}>
            <div className="row wrap" style={{ gap: 6 }}>
              <span className="chip">{x.group}</span>
              <RefChip r={x.ref ?? cardRef(g, `task.${x.id}`, view)} />
              <span className="grow" />
              <Cost cost={x.reward} />
              {x.done ? (
                <button className="btn small primary" onClick={() => run({ cmd: 'claim_task', task: x.id }, t('panels.tasks.claimed', { name: x.ref.name }))}>
                  {t('panels.tasks.claim')}
                </button>
              ) : null}
            </div>
            {!x.done ? (
              <div className="small muted">
                <Said text={x.desc} segs={x.desc_segs} />
              </div>
            ) : null}
          </div>
        ))}
      </div>
    </Section>
  );
}

export const NOW_ORDER: PendingView['kind'][] = ['alert', 'defend', 'alert_more', 'defend_more', 'claim', 'candidate', 'route', 'policy', 'research', 'equip', 'map'];
const NOW_PER_KIND = 2;

export function NowRow() {
  const { view, run, open, flyToTile, setPlan, goTab } = useCtx();
  const g = useGlossary();
  const [all, setAll] = useState(false);
  const act = (p: PendingView) => {
    if (p.kind === 'candidate' && p.candidate !== undefined) open({ kind: 'candidate', candidate: p.candidate }, true);
    else if (p.kind === 'policy' && p.district !== undefined) open({ kind: 'district', district: p.district }, true);
    else if (p.kind === 'research') goTab('research');
    else if (p.kind === 'alert_more' || p.kind === 'defend_more') open({ kind: 'tide' }, true);
    else if (p.kind === 'route') {
      const s = view.squads.find((sq) => p.text.startsWith(sq.ref.name));
      if (s) startPlan(setPlan, s);
      else if (p.tile !== undefined) flyToTile(p.tile);
    } else if (p.tile !== undefined) flyToTile(p.tile);
  };
  const chips: ReactNode[] = [];
  let folded = 0;
  const pending = [...view.pending].sort((a, b) => NOW_ORDER.indexOf(a.kind) - NOW_ORDER.indexOf(b.kind));
  const seen: Record<string, number> = {};
  for (const [k, p] of pending.entries()) {
    seen[p.kind] = (seen[p.kind] ?? 0) + 1;
    if (!all && seen[p.kind]! > NOW_PER_KIND) {
      folded++;
      continue;
    }
    chips.push(
      <button key={'p' + k} className={'now-chip ' + p.kind} onClick={() => act(p)} title={p.text}>
        <Icon id={PENDING_ICON[p.kind] ?? 'event'} size={16} />
        <span className="ellipsis">
          <Said text={p.text} segs={p.text_segs} />
        </span>
      </button>,
    );
  }
  for (const d of view.departments.filter((d) => !d.founded && d.ready))
    chips.push(
      <button
        key={'d' + d.id}
        className={'now-chip act' + (d.can_found ? ' go' : '')}
        {...softDisabled(!d.can_found, () => run({ cmd: 'found_department', department: d.id }, t('panels.dept.done', { name: d.ref.name })))}
        title={d.desc}
      >
        <Icon id="org" size={16} />
        <span className="ellipsis">{tn('now.found', { name: <RefChip r={d.ref ?? cardRef(g, `department.${d.id}`, view)} /> })}</span>
        <Cost cost={d.cost} have={view.resources} />
      </button>,
    );
  for (const x of view.tasks?.open.filter((x) => x.done) ?? [])
    chips.push(
      <button key={'t' + x.id} className="now-chip act go" onClick={() => run({ cmd: 'claim_task', task: x.id }, t('panels.tasks.claimed', { name: x.ref.name }))}>
        <Icon id="check" size={16} />
        <span className="ellipsis">{tn('now.task', { name: <RefChip r={x.ref ?? cardRef(g, `task.${x.id}`, view)} /> })}</span>
      </button>,
    );
  for (const c of view.candidates ?? [])
    if (!view.pending.some((p) => p.candidate === c.id))
      chips.push(
        <button key={'c' + c.id} className="now-chip candidate" onClick={() => open({ kind: 'candidate', candidate: c.id }, true)}>
          <Icon id={c.op.ref.icon ?? ''} size={16} />
          <span className="ellipsis">{tn('now.candidate', { name: c.ref ? <RefChip r={c.ref} /> : c.op.ref.name })}</span>
        </button>,
      );
  // 家的出门（#259、#260）：在做的任务、信箱里等领取的。
  if (view.missions?.on)
    chips.push(
      <button key="mission" className="now-chip act go" onClick={() => run({ cmd: 'mission_fight' })}>
        <Icon id="route" size={16} />
        <span className="ellipsis">{t('now.mission_fight', { name: view.missions.on.name })}</span>
      </button>,
    );
  for (const p of view.mailbox ?? [])
    chips.push(
      <button key={'m' + p.id} className="now-chip act go" onClick={() => run({ cmd: 'claim_parcel', parcel: p.id }, t('errands.mailbox.claimed'))}>
        <Icon id="skill-parcel" size={16} />
        <span className="ellipsis">{t('now.parcel', { n: p.people.length })}</span>
      </button>,
    );
  if (view.mode === 'paused')
    chips.push(
      <button key="resume" className="now-chip act" onClick={() => run({ cmd: 'resume' }, t('errands.resumed'))}>
        <Icon id="clock" size={16} />
        <span className="ellipsis">{t('now.resume')}</span>
      </button>,
    );
  if (folded)
    chips.push(
      <button key="more" className="now-chip more" onClick={() => setAll(true)}>
        {t('now.more', { n: folded })}
      </button>,
    );
  const goal = view.next?.[0];
  if (goal)
    chips.push(
      <button key="goal" className="now-chip goal" onClick={() => goTab('hq')} title={goal.hint}>
        <Icon id="unlock" size={16} />
        <span className="ellipsis">
          {tn('now.goal', {
            name: <RefChip r={goal.ref ?? cardRef(g, `unlock.${goal.id}`, view)} />,
            cond: <Said text={goal.cond} segs={goal.cond_segs} />,
          })}
        </span>
        <span className="goal-bar">
          <i style={{ width: `${Math.min(100, (goal.have * 100) / Math.max(1, goal.need))}%` }} />
        </span>
        <span className="num">
          {goal.have}/{goal.need}
        </span>
      </button>,
    );
  if (!chips.length) return null;
  return (
    <div className="now-row" role="region" aria-label={t('now.title')}>
      <span className="now-tag">{t('now.title')}</span>
      {chips}
    </div>
  );
}

export function Departments() {
  const { view, run } = useCtx();
  const g = useGlossary();
  if (!view.departments?.length) return null;
  return (
    <Section title={t('panels.dept.title')} icon="org" tone="hazard">
      <div className="next-list">
        {view.departments.map((d) => (
          <div key={d.id} className={'next-item' + (d.can_found ? ' ready' : '')}>
            <div className="row wrap small" style={{ gap: 6 }}>
              <RefChip r={d.ref ?? cardRef(g, `department.${d.id}`, view)} />
              {d.founded ? (
                <span className="chip good">{t('panels.dept.founded')}</span>
              ) : (
                <>
                  <span className="grow muted">
                    {d.ready ? t('panels.dept.ready') : <Said text={d.cond} segs={d.cond_segs} />}
                  </span>
                  {d.ready ? null : (
                    <span className="num">
                      {d.have}/{d.need}
                    </span>
                  )}
                </>
              )}
            </div>
            {d.founded || d.ready ? null : <Bar value={d.have} max={d.need} />}
            <div className="tiny faint">
              <Said text={d.desc} segs={d.desc_segs} />
            </div>
            {d.founded ? null : (
              <div className="row wrap small" style={{ gap: 8, marginTop: 4 }}>
                <span className="muted">{t('panels.dept.cost')}</span>
                <Cost cost={d.cost} have={view.resources} />
                {d.ready ? (
                  <button
                    className={'btn small ' + (d.can_found ? 'primary pulse-ring' : '')}
                    disabled={!d.can_found}
                    onClick={() => run({ cmd: 'found_department', department: d.id }, t('panels.dept.done', { name: d.ref.name }))}
                  >
                    {t('panels.dept.found')}
                  </button>
                ) : null}
              </div>
            )}
          </div>
        ))}
      </div>
    </Section>
  );
}

let endClosed: number | null = null;
const endSubs = new Set<() => void>();
const setEndClosed = (tm: number | null) => {
  endClosed = tm;
  endSubs.forEach((f) => f());
};
function useEndClosed(): number | null {
  return useSyncExternalStore(
    (f) => {
      endSubs.add(f);
      return () => endSubs.delete(f);
    },
    () => endClosed,
  );
}

export function ChapterEndLine() {
  const { view, run } = useCtx();
  const closed = useEndClosed();
  const end = view.chapter_end;
  if (!end || closed !== end.t || view.phase !== 'active') return null;
  return (
    <div className="line ending">
      <span className="hint-tag">{t('panels.chapter_end.title')}</span>
      <button className="link-btn grow" onClick={() => setEndClosed(null)}>
        {t('panels.chapter_end.again')}
      </button>
      <button className="btn primary small" onClick={() => run({ cmd: 'leave_map' }, t('panels.chapter_end.left'))}>
        {t('panels.chapter_end.leave')}
      </button>
    </div>
  );
}

export function ChapterEndDialog() {
  const { view, run } = useCtx();
  const closed = useEndClosed();
  const end = view.chapter_end;
  // 家里不弹章末对话框：章节推进只走通知口和目标键（界面结构 N1 遗留表，#337）。
  const shown = !!end && closed !== end.t && view.phase === 'active' && !view.home;
  const [sure, setSure] = useState(false);
  const picks = useRef<HTMLDivElement>(null);
  useLayer(shown, 'dialog', () => end && setEndClosed(end.t));
  if (!shown) return null;
  // 带走一人、封存一件还没挑：第一下只提醒，第二下才离开。
  const open = keepOpen(view);
  const leave = () => {
    if (open && !sure) {
      setSure(true);
      picks.current?.scrollIntoView({ block: 'center', behavior: 'smooth' });
      return;
    }
    run({ cmd: 'leave_map' }, t('panels.chapter_end.left'));
  };
  return (
    <div className="scrim" data-layer="modal" onClick={() => setEndClosed(end.t)}>
      <div className="dialog stack ending-dialog" role="dialog" aria-modal="true" onClick={(e) => e.stopPropagation()}>
        <h2 style={{ fontSize: 22 }}>{t('panels.chapter_end.title')}</h2>
        <p style={{ margin: 0 }}>
          <Said text={end.text} segs={end.text_segs} />
        </p>
        <ReactionLedger />
        <div ref={picks}>
          <CollapseLines />
        </div>
        <RecordList />
        {open && sure ? <div className="small warn" style={{ textAlign: 'right', margin: 0 }}>{t('panels.chapter_end.unpicked')}</div> : null}
        <div className="row wrap ending-acts" style={{ justifyContent: 'flex-end', gap: 8 }}>
          <button className="btn ghost" onClick={() => setEndClosed(end.t)}>
            {t('panels.chapter_end.later')}
          </button>
          <button className="btn primary" onClick={leave}>
            {open && sure ? t('panels.chapter_end.leave_anyway') : t('panels.chapter_end.leave')}
          </button>
        </div>
      </div>
    </div>
  );
}

/** 这一轮有的、还没封存的装备（仓库里的、队员身上的、随队建筑装着的），每种一件。 */
function sealable(view: View): { id: string; ref?: Ref }[] {
  const sealed = new Set((view.sealed ?? []).map((x) => x.id));
  const out: { id: string; ref?: Ref }[] = [];
  const add = (id: string | undefined, ref: Ref | undefined) => {
    if (!id || sealed.has(id) || out.some((x) => x.id === id)) return;
    out.push({ id, ref });
  };
  for (const it of view.inventory ?? []) add(it.id, it.ref);
  for (const o of view.operatives) add(o.equipment?.id, o.equipment?.ref);
  for (const u of view.units ?? []) add(u.item, u.item_ref);
  return out;
}

/** 章末还有没挑的：没标带走的人，或者封存还有空位、手里有能封存的装备。 */
function keepOpen(view: View): boolean {
  const carry = shows(view, 'collapse') && !view.org.carry && view.operatives.some((o) => o.carry_cap > 0);
  const seal = shows(view, 'retire') && (view.sealed?.length ?? 0) < view.org.sealed_slots && sealable(view).length > 0;
  return carry || seal;
}

function CollapseLines() {
  const { view, run } = useCtx();
  const g = useGlossary();
  const carry = view.org.carry;
  const sealed = view.sealed ?? [];
  const carryRef = carry ? (carry.op_ref ?? opRef(view, carry.op)) : undefined;
  return (
    <div className="stack small" style={{ gap: 2 }}>
      {view.results ? <span>{t('panels.chapter_end.score', { n: view.results.total })}</span> : null}
      <span className={carry ? '' : 'muted'}>
        {carry ? tn('panels.chapter_end.carry', { name: carryRef ? <RefChip r={carryRef} /> : carry.op_ref.name }) : t('panels.chapter_end.carry_pick')}
      </span>
      {!carry && shows(view, 'collapse') ? (
        <div className="row wrap" style={{ gap: 6 }}>
          {view.operatives
            .filter((o) => o.carry_cap > 0)
            .map((o) => (
              <button
                key={o.id}
                className="chip"
                onClick={() => run({ cmd: 'carry', op: o.id, traits: o.traits.slice(0, o.carry_cap).map((x) => x.id) }, t('sheets.carry.done', { name: o.ref.name }))}
              >
                {o.ref.name}
              </button>
            ))}
        </div>
      ) : null}
      <span className={sealed.length ? '' : 'muted'}>
        {sealed.length
          ? tn('panels.chapter_end.sealed', {
              list: sealed.map((x, k) => (
                <span key={k}>
                  {k > 0 ? t('panels.sep.list') : null}
                  <RefChip r={x.ref ?? cardRef(g, `equip.${x.id}`, view)} />
                </span>
              )),
            })
          : t('panels.chapter_end.seal_pick')}
      </span>
      {sealed.length < view.org.sealed_slots && shows(view, 'retire') && sealable(view).length ? (
        <div className="row wrap" style={{ gap: 6 }}>
          {sealable(view).map((x) => (
            <button key={x.id} className="chip" onClick={() => run({ cmd: 'seal', item: x.id, on: true }, t('panels.inventory.sealed', { name: x.ref?.name ?? x.id }))}>
              <Icon id="seal" size={12} /> {x.ref?.name ?? x.id}
            </button>
          ))}
        </div>
      ) : null}
    </div>
  );
}

function RecordList() {
  const { view } = useCtx();
  if (!view.records?.length) return null;
  return (
    <div className="records">
      <div className="tiny muted">{t('panels.records.lead')}</div>
      {view.records.map((r) => (
        <div key={r.id} className={'record' + (r.done ? ' done' : '')}>
          <span className="mark">{r.done ? '✓' : '·'}</span>
          <span>
            {r.done ? null : <span className="faint">{t('panels.records.not_yet')}</span>}
            <b>
              <Said text={r.did} />
            </b>{' '}
            → <Said text={r.got} />
          </span>
        </div>
      ))}
    </div>
  );
}

export function RecordsPanel() {
  const { view } = useCtx();
  if (!view.records?.length) return null;
  return (
    <Section title={t('panels.records.title')} icon="org" tone="hazard">
      <RecordList />
    </Section>
  );
}

export function NextUnlocks() {
  const { view } = useCtx();
  const g = useGlossary();
  if (!view.next?.length) return null;
  return (
    <Section title={t('panels.next.title')} icon="unlock" tone="hazard">
      <div className="next-list">
        {view.next.map((n) => (
          <div key={n.id} className="next-item" title={n.hint}>
            <div className="row wrap small" style={{ gap: 6 }}>
              <RefChip r={n.ref ?? cardRef(g, `unlock.${n.id}`, view)} />
              <span className="grow muted ellipsis">
                <Said text={n.cond} segs={n.cond_segs} />
              </span>
              <span className="num">
                {n.have}/{n.need}
              </span>
            </div>
            <Bar value={n.have} max={n.need} />
            <div className="tiny faint">
              <Said text={n.hint} segs={n.hint_segs} />
            </div>
          </div>
        ))}
      </div>
    </Section>
  );
}

export function TideRows({ rows }: { rows: TideView[] }) {
  const { now, open, setFocusTile } = useCtx();
  return (
    <table className="tide">
      <thead>
        <tr>
          <th>{t('panels.tide.col_time')}</th>
          <th>{t('panels.tide.col_tile')}</th>
          <th>{t('panels.tide.col_result')}</th>
          <th>
            <Term id="word.warden">{t('panels.tide.col_warden')}</Term>
          </th>
        </tr>
      </thead>
      <tbody>
        {rows.map((e, k) => (
          <tr
            key={k}
            className={e.skipped ? 'skipped' : e.held ? '' : 'lost'}
            onClick={() => {
              setFocusTile(e.tile);
              open({ kind: 'tile', tile: e.tile });
            }}
          >
            <td className="num">
              {fmtClock(e.t)} <span className="faint tiny">{fmtIn(e.t - now)}</span>
            </td>
            <td>
              <TileLink r={e.tile_ref} tile={e.tile} />
            </td>
            <td>{e.skipped ? t('panels.tide.skipped') : e.held ? t('panels.tide.held') : t('panels.tide.lost_wave', { wave: String(e.lost_wave), total: e.total_waves })}</td>
            <td className="num">
              {e.warden_before}→{e.warden_after}
            </td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

const EVENT_ICON: Record<string, string> = {
  claimable: 'check',
  claimed: 'garrison',
  alert: 'alert',
  surge_lost: 'wave',
  surge_held: 'wave',
  candidate: 'candidate',
  trait: 'trait',
  trip: 'route',
  contiguous: 'trust',
  core: 'sp-core',
  special: 'star',
  rule: 'rules',
  drop: 'equip',
  info: 'event',
  unlock: 'unlock',
  hint: 'report',
};

export function LogLine() {
  const { view, now, open, game } = useCtx();
  const [expanded, setExpanded] = useState(false);
  const last = view.events.find((e) => e.kind !== 'hint') ?? view.events[0];
  if (!last) return null;
  return (
    <div className={'log-line' + (expanded ? ' open' : '')}>
      {expanded ? (
        <div className="log-list">
          {view.events.slice(0, 40).map((e) => (
            <div key={e.id} className="list-item small" style={{ alignItems: 'flex-start' }}>
              <Icon id={EVENT_ICON[e.kind] ?? 'event'} className={eventTone(e.kind)} />
              <span className="grow">
                <Said text={e.text} segs={e.text_segs} />
              </span>
              {e.report !== undefined ? (
                <button className="btn small ghost" onClick={() => open({ kind: 'report', title: e.text, load: () => game.report(e.report!), diagnosis: () => game.reportDiagnosis(e.report!) })}>
                  {t('panels.events.report')}
                </button>
              ) : null}
              <span className="faint tiny" style={{ whiteSpace: 'nowrap' }}>
                {fmtAgo(now - e.t)}
              </span>
            </div>
          ))}
        </div>
      ) : null}
      <button className="log-head" onClick={() => setExpanded((x) => !x)} aria-expanded={expanded}>
        <span className="log-tag">{t('panels.events.title')}</span>
        <span key={last.id} className="log-last">
          <Icon id={EVENT_ICON[last.kind] ?? 'event'} className={eventTone(last.kind)} />
          <span className="ellipsis">
            <Said text={last.text} segs={last.text_segs} />
          </span>
        </span>
        <span className="faint tiny" style={{ whiteSpace: 'nowrap' }}>
          {fmtAgo(now - last.t)}
        </span>
        <Icon id="chevron-right" className={'faint log-chev' + (expanded ? ' up' : '')} />
      </button>
    </div>
  );
}

function eventTone(kind: string): string {
  return kind === 'alert' || kind === 'surge_lost' ? 'bad' : kind === 'claimed' || kind === 'claimable' || kind === 'unlock' ? 'good' : 'faint';
}

export function HpBar({ o }: { o: OpView }) {
  const { view, now } = useCtx();
  const h = o.health;
  const pct = h.down ? 0 : Math.round((h.hp * 100) / Math.max(1, h.max));
  const tone = h.down || pct < 30 ? 'bad' : pct < 60 ? 'warn' : 'good';
  const upIn = h.up_in !== undefined ? Math.max(0, h.up_in - (now - view.time)) : undefined;
  const label = h.down
    ? upIn !== undefined
      ? t('panels.hp.down_in', { left: fmtIn(upIn) })
      : t('panels.hp.down_away')
    : h.away
      ? t('panels.hp.back', { hp: h.hp, max: h.max })
      : t('panels.hp.now', { hp: h.hp, max: h.max });
  return (
    <div className={'hp ' + tone + (h.down ? ' down' : '')}>
      <span className="hp-bar">
        <i style={{ width: `${pct}%` }} />
        {h.down && upIn !== undefined && view.pace ? <i className="getup" style={{ width: `${Math.round(100 - (upIn * 100) / Math.max(1, view.pace.get_up_secs))}%` }} /> : null}
      </span>
      <span className="hp-label">{label}</span>
    </div>
  );
}

export function HealButton({ o }: { o: OpView }) {
  const { view, run } = useCtx();
  const h = o.health;
  const heal = h.heal;
  if (!heal || h.away || (!h.down && h.hp >= h.max)) return null;
  const med = resWith('healing');
  const have = view.resources[med] ?? 0;
  const full = heal.full <= have;
  const some = heal.reach > h.hp || (h.down && heal.reach > 0);
  return (
    <button
      className={'btn small' + (full ? ' primary' : '')}
      {...softDisabled(!full && !some, () => run({ cmd: 'heal', op: o.id }, t('sheets.heal.done', { name: o.ref.name })))}
      title={full ? undefined : t('sheets.heal.short', { reach: heal.reach })}
    >
      {full
        ? tn('panels.heal.full', { cost: <Cost cost={{ [med]: heal.full }} have={view.resources} /> })
        : some
          ? tn('panels.heal.part', { reach: heal.reach, cost: <Cost cost={{ [med]: Math.max(1, have) }} have={view.resources} /> })
          : tn('panels.heal.none', { cost: <Cost cost={{ [med]: heal.full }} have={view.resources} /> })}
    </button>
  );
}

export function OpRow({ o, term, onClick, right }: { o: OpView; term?: string; onClick?: () => void; right?: React.ReactNode }) {
  const { view } = useCtx();
  const g = useGlossary();
  const r = term
    ? { kind: 'candidate' as const, id: term.slice('candidate.'.length), term, name: o.ref.name, icon: o.ref.icon, open: 'panel' as const }
    : (o.ref ?? opRef(view, o.id));
  return (
    <button className="list-item" onClick={onClick}>
      <div className={'op-avatar' + (o.side === 'otherworld' ? ' otherworld' : '')}>
        <Icon id={o.ref.icon ?? ''} size={32} />
      </div>
      <div className="grow">
        <div className="row wrap" style={{ gap: 6 }}>
          <RefChip r={r} />
          <Rarity r={o.rarity} name={o.rarity_name} />
          <RefChip r={o.class_ref ?? cardRef(g, `class.${o.class}`, view)} />
        </div>
        <div className="row wrap" style={{ gap: 4, marginTop: 2 }}>
          <TagIO reads={o.reads} writes={o.writes} />
        </div>
        <HpBar o={o} />
        <div className="tiny muted">
          <Said text={o.status} segs={o.status_segs} />
        </div>
      </div>
      {right}
    </button>
  );
}

export function DistrictsPanel() {
  const { view, open, run } = useCtx();
  const g = useGlossary();
  const ds = [...view.districts].sort((a, b) => b.owned - a.owned || a.id - b.id);
  return (
    <Section title={t('panels.districts.title')} icon="trust" tone="good" hint={t('panels.districts.hint')}>
      <div className="district-grid">
        {ds.map((d) => (
          <button
            key={d.id}
            className="card district-card"
            onClick={() => open({ kind: 'district', district: d.id })}
            style={d.owned ? undefined : { opacity: 0.6 }}
            data-inactive={d.owned ? undefined : true}
          >
            <div className="row wrap" style={{ gap: 6 }}>
              <span className="grow">
                <RefChip r={d.ref ?? districtRef(view, d.id)} />
              </span>
              {d.policy ? <RefChip r={d.policy_ref ?? cardRef(g, `policy.${d.policy}`, view)} /> : d.policy_unlocked ? <span className="chip warn">{t('panels.districts.policy_open')}</span> : null}
                {d.owned > 0 && shows(view, 'district') ? (
                  <span
                    role="button"
                    tabIndex={0}
                    className="chip"
                    title={t(d.formal ? 'panels.districts.formal_hint' : 'panels.districts.side_hint')}
                    onClick={(ev) => {
                      ev.stopPropagation();
                      run({ cmd: 'set_formal', district: d.id, on: !d.formal }, t(d.formal ? 'panels.districts.made_side' : 'panels.districts.made_formal'));
                    }}
                  >
                    {t(d.formal ? 'panels.districts.to_side' : 'panels.districts.to_formal')}
                  </span>
                ) : null}
                {!d.formal ? <span className="chip">{t('panels.districts.side')}</span> : null}
              </div>
              {d.owned > 0 && shows(view, 'layout') ? (
                <div className="row small" style={{ gap: 6, flexWrap: 'wrap' }}>
                  <span
                    role="button"
                    tabIndex={0}
                    className="chip"
                    title={t('panels.districts.auto_hint')}
                    onClick={(ev) => {
                      ev.stopPropagation();
                      run({ cmd: 'auto_layout', district: d.id }, t('panels.districts.auto_done'));
                    }}
                  >
                    {t('panels.districts.auto')}
                  </span>
                </div>
              ) : null}
              {d.specialty?.length ? (
                <div className="row small" style={{ gap: 6, flexWrap: 'wrap' }}>
                  {d.specialty.map((sp) => (
                    <span key={sp.id} className="row" style={{ gap: 3 }} title={t('panels.districts.specialty_hint')}>
                      <TagChip r={sp.ref} tag={sp.id} />
                      <span className="tiny muted">
                        {sp.tier > 0 ? t('panels.districts.specialty_tier', { count: sp.count, tier: sp.tier }) : t('panels.districts.specialty_count', { count: sp.count, next: sp.next ?? sp.count })}
                      </span>
                    </span>
                  ))}
                </div>
              ) : null}
              <div className="row small" style={{ gap: 10 }}>
                <span>
                  <span className="faint">{t('panels.districts.tiles')}</span> <span className="num">{d.owned}/{d.total}</span>
                </span>
                <span>
                  <span className="faint">{t('panels.districts.population')}</span> <span className="num">{d.population}</span>
                </span>
                {view.threat ? (
                  <span>
                    <span className="faint">{t('panels.districts.militia')}</span> <span className="num">{d.militia}</span>
                  </span>
                ) : null}
                {d.contiguous ? <span className="chip good">{t('panels.districts.contiguous')}</span> : null}
                {d.unhoused ? <span className="chip bad">{t('panels.districts.unhoused', { n: d.unhoused })}</span> : null}
              </div>
              {d.owned ? (
                <div className="row small">
                  <Term id="word.trust">
                    <span className="faint">{t('panels.districts.trust')}</span>
                  </Term>
                  <div className="grow">
                    <Bar value={d.trust} max={100} tone={d.trust >= 60 ? 'good' : d.trust < 35 ? 'bad' : undefined} />
                  </div>
                  <span className="num">{d.trust}</span>
                  <span className={'tiny ' + (d.trust_target > d.trust ? 'good' : d.trust_target < d.trust ? 'bad' : 'faint')}>→{d.trust_target}</span>
                </div>
              ) : (
                <div className="tiny faint">{t('panels.districts.no_land')}</div>
              )}
              <div className="row tiny muted">
                <RefChip r={d.flavor.ref ?? cardRef(g, `trait.${d.flavor.id}`, view)} />
              </div>
            </button>
          ))}
      </div>
    </Section>
  );
}

/** 出门（界面结构 N1，#335）：敌袭预报和任务板；远征解锁后加远征整备。 */
export function OutPanel() {
  const { view } = useCtx();
  return (
    <>
      {view.threat && view.phase === 'active' ? <TideStrip /> : null}
      <HomeErrands />
    </>
  );
}

export function HQPanel() {
  const { view, run } = useCtx();
  const g = useGlossary();
  const org = view.org;
  // 营造·部门：部门、接下来能解锁、组织、规章（界面结构 N1，#335；原来的总部页）。特殊人物在队伍·招募，
  // 封存和军械在队伍·装备，见习任务在挂机下拉，本轮信息、记录、存档在 ⋯ 菜单，任务板在出门。
  // 敌袭预报：有出门页时在出门页最上面（出门的人不守家），没有时在这里。
  const out = view.phase === 'active' && !!view.missions && shows(view, 'missions');
  return (
    <>
      {view.threat && view.phase === 'active' && !out ? <TideStrip /> : null}
      {view.phase === 'active' ? (
        <Departments />
      ) : null}
      <div className="split">
        <div className="col">
          {shows(view, 'org_level') ? (
            <Section title={t('panels.org.title', { level: org.level })} icon="org" tone="hazard" hint={org.next ? `${org.exp}/${org.next}` : `${org.exp}`}>
              {org.next ? <Bar value={org.exp} max={org.next} /> : null}
              <div className="stack" style={{ gap: 2, marginTop: 8 }}>
                {(org.perks ?? []).map((p) => (
                  <div key={p.level + p.text} className={'small ' + (p.unlocked ? '' : 'faint')}>
                    {p.unlocked ? '✓' : '·'} Lv.{p.level} <Said text={p.text} />
                  </div>
                ))}
              </div>
            </Section>
          ) : null}

          {org.rules ? (
            <Section title={t('panels.rules.title')} icon="rules" hint={t('panels.rules.hint')}>
              <div className="stack" style={{ gap: 6 }}>
                {org.rules.map((r) => (
                  <label key={r.id} className="switch" style={{ alignItems: 'flex-start' }}>
                    <input type="checkbox" checked={r.on} onChange={(e) => run({ cmd: 'set_rule', rule: r.id, on: e.target.checked })} />
                    <span>
                      <RefChip r={r.ref ?? cardRef(g, `rule.${r.id}`, view)} />
                      <div className="small muted">
                        <Said text={r.desc} segs={r.desc_segs} />
                      </div>
                    </span>
                  </label>
                ))}
              </div>
            </Section>
          ) : null}
        </div>
      </div>
    </>
  );
}

/** 特殊人物（队伍·招募）。 */
export function SpecialsSection() {
  const { view } = useCtx();
  const g = useGlossary();
  const org = view.org;
  return (
    <>
      {view.pace && view.phase === 'active' ? null : (
        <Section title={t('panels.specials.title')} icon="star" tone="hazard" hint={t('panels.specials.hint')}>
          <div className="stack" style={{ gap: 8 }}>
            {org.specials.map((s) => (
              <div key={s.id} className="card flat">
                <div className="row wrap" style={{ gap: 6 }}>
                  <RefChip r={s.ref ?? cardRef(g, `special.${s.id}`, view)} />
                  <span className="faint tiny">{s.side}</span>
                  <span className="grow" />
                  {s.recruited ? <span className="chip good">{t('panels.specials.recruited')}</span> : s.met ? <span className="chip warn">{t('panels.specials.met')}</span> : null}
                </div>
                <div className="small">
                  <Said text={s.rule} segs={s.rule_segs} />
                </div>
                <div className="small muted">
                  {tn('panels.specials.condition', {
                    hint: <Said text={s.hint} segs={s.hint_segs} />,
                    have: Math.min(s.have, s.need),
                    need: s.need,
                  })}
                </div>
                {!s.met ? <Bar value={s.have} max={s.need} /> : null}
              </div>
            ))}
          </div>
        </Section>
      )}
    </>
  );
}

/** 封存（队伍·装备）。 */
export function SealedSection() {
  const { view, run } = useCtx();
  const g = useGlossary();
  const org = view.org;
  return (
    <>
      {view.sealed ? (
        <Section title={t('panels.sealed.title')} icon="seal" tone="rift" hint={`${view.sealed.length}/${org.sealed_slots}`}>
          {view.sealed.length === 0 ? <div className="empty">{t('panels.sealed.empty')}</div> : null}
          {view.sealed.map((it, k) => (
            <div key={k} className="row small">
              <RefChip r={it.ref ?? cardRef(g, `equip.${it.id}`, view)} />
              <span className="grow" />
              <button className="btn small ghost" onClick={() => run({ cmd: 'seal', item: it.id, on: false })}>
                {t('panels.sealed.unseal')}
              </button>
            </div>
          ))}
        </Section>
      ) : null}
    </>
  );
}

/** 往轮记录（⋯ 菜单）。 */
export function HistorySection() {
  const { view } = useCtx();
  const g = useGlossary();
  const org = view.org;
  return (
    <>
      {org.history.length ? (
        <Section title={t('panels.history.title')} icon="report">
          {org.earlier ? (
            <div className="row small">
              <span className="grow">{t('panels.history.earlier', { n: org.earlier.cycles, best: org.earlier.best_exp })}</span>
              <span className="num">+{org.earlier.exp}</span>
            </div>
          ) : null}
          {org.history.map((h) => (
            <div key={h.number} className="row small">
              <span className="grow">
                {tn('panels.history.cycle', {
                  n: h.number,
                  modifier: <RefChip r={h.modifier_ref ?? cardRef(g, `modifier.${h.modifier}`, view)} />,
                })}
              </span>
              <span className="num">+{h.exp}</span>
            </div>
          ))}
        </Section>
      ) : null}
    </>
  );
}

/** 存档与调试（⋯ 菜单）。 */
export function SaveSection({ onRestart }: { onRestart?: () => void }) {
  const { view, game, toast, restart } = useCtx();
  const [saveText, setSaveText] = useState('');
  return (
    <Section title={t('panels.debug.title')} icon="clock">
      {/* 删档重来：原来是 ⋯ 菜单里的“重新开始”（#337），点了还要确认 */}
      <div className="row" style={{ marginBottom: 6 }}>
        <button
          className="btn small"
          onClick={() => {
            onRestart?.();
            restart();
          }}
          title={t('app.restart.hint')}
        >
          {t('app.restart.button')}
        </button>
      </div>
      <details>
        <summary className="small muted" style={{ cursor: 'pointer' }}>{t('panels.debug.more')}</summary>
        {view.pace ? null : (
          <>
            <div className="row wrap">
              {[
                [3600, t('panels.debug.hours', { n: 1 })],
                [4 * 3600, t('panels.debug.hours', { n: 4 })],
                [12 * 3600, t('panels.debug.hours', { n: 12 })],
                [24 * 3600, t('panels.debug.days', { n: 1 })],
              ].map(([s, l]) => (
                <button
                  key={l as string}
                  className="btn small"
                  onClick={() => {
                    const t0 = performance.now();
                    const n = game.skip(s as number);
                    toast(t('panels.debug.skipped', { label: l as string, n, ms: Math.round(performance.now() - t0) }));
                  }}
                >
                  {l}
                </button>
              ))}
            </div>
            <div className="small faint" style={{ marginTop: 4 }}>
              {t('panels.debug.note', { h: Math.round(game.offset / 3600) })}
            </div>
          </>
        )}
        <div className="row wrap" style={{ marginTop: 8 }}>
          <button className="btn small" onClick={() => setSaveText(game.exportSave())}>
            {t('panels.debug.export')}
          </button>
          <button
            className="btn small"
            onClick={() => {
              const err = game.importSave(saveText);
              toast(err ?? t('panels.debug.loaded'), !!err);
            }}
            disabled={!saveText.trim()}
          >
            {t('panels.debug.import')}
          </button>
        </div>
        <textarea className="save" value={saveText} onChange={(e) => setSaveText(e.target.value)} placeholder={t('panels.debug.save_placeholder')} />
      </details>
    </Section>
  );
}

function armoryTotal(tracks: ArmoryView[], target: ArmoryView['target']): { hp: number; atk: number } {
  let hp = 1;
  let atk = 1;
  for (const a of tracks.filter((a) => a.target === target)) {
    hp *= 1 + a.hp_pct / 100;
    atk *= 1 + a.atk_pct / 100;
  }
  return { hp: Math.round((hp - 1) * 100), atk: Math.round((atk - 1) * 100) };
}

export function ArmoryPanel() {
  const { view } = useCtx();
  const tracks = view.armory ?? [];
  const targets = (['squad', 'militia'] as const).filter((x) => tracks.some((a) => a.target === x));
  return (
    <Section
      id="armory"
      title={t('panels.armory.title')}
      icon="atk"
      tone="rust"
      hint={tn('panels.armory.hint', {
        scrap: <RefChip r={resRef('scrap')} />,
        crystal: <RefChip r={resRef('crystal')} />,
        parts: <RefChip r={resRef('parts')} />,
      })}
    >
      <div className="armory-sum">
        {targets.map((x) => {
          const sum = armoryTotal(tracks, x);
          return (
            <span key={x}>
              <b>{t(`panels.armory.target.${x}`)}</b>
              <span className="faint">{t('sheets.stat.atk')}</span>
              <span className="num">{t('panels.armory.pct', { v: sum.atk })}</span>
              <span className="faint">{t('sheets.stat.hp')}</span>
              <span className="num">{t('panels.armory.pct', { v: sum.hp })}</span>
            </span>
          );
        })}
      </div>
      <div className="armory-grid">
        {tracks.map((a) => (
          <ArmoryCard key={a.id} a={a} />
        ))}
      </div>
    </Section>
  );
}

function ArmoryCard({ a }: { a: ArmoryView }) {
  const { view, run } = useCtx();
  const g = useGlossary();
  const seen = useRef(a.breaks);
  const [flash, setFlash] = useState(false);
  useEffect(() => {
    if (a.breaks > seen.current) {
      setFlash(true);
      const id = window.setTimeout(() => setFlash(false), 1300);
      seen.current = a.breaks;
      return () => window.clearTimeout(id);
    }
    seen.current = a.breaks;
  }, [a.breaks]);
  const gate = a.next === 'breakthrough';
  const maxed = a.next === 'maxed';
  const stage = a.every > 0 ? a.level - a.breaks * a.every : a.level;
  const cells = a.every > 0 ? a.every : a.max;
  const gates = a.every > 0 ? Math.floor((a.max - 1) / a.every) : 0;
  const rows: [string, number, number][] = [];
  if (a.atk_pct || a.next_atk_pct) rows.push([t('sheets.stat.atk'), a.atk_pct, a.next_atk_pct]);
  if (a.hp_pct || a.next_hp_pct) rows.push([t('sheets.stat.hp'), a.hp_pct, a.next_hp_pct]);
  const kind = a.target === 'militia' ? 't-militia' : a.ref.icon === 'def' ? 't-armor' : 't-arms';
  return (
    <div className={'arm ' + kind + (gate ? ' gate' : '') + (maxed ? ' maxed' : '') + (flash ? ' flash' : '')}>
      <div className="arm-head">
        <span className="arm-ico">
          <Icon id={a.ref.icon ?? ''} size={32} />
        </span>
        <div className="grow">
          <div className="arm-name">
            <RefChip r={a.ref ?? cardRef(g, `armory.${a.id}`, view)} />
          </div>
          <span className="chip" style={{ color: 'var(--ink-3)' }}>
            {t(`panels.armory.target.${a.target}`)}
          </span>
        </div>
        <div className="arm-lv" title={t('panels.armory.level')}>
          <span className="num">{a.level}</span>
          <span className="of">/{a.max}</span>
        </div>
      </div>
      <div className="arm-track" aria-hidden>
        <div className="arm-cells">
          {Array.from({ length: cells }, (_, k) => (
            <i key={k} className={k < stage ? 'on' : ''} />
          ))}
        </div>
        {gates > 0 && a.breaks < gates ? <span className={'arm-gate' + (gate ? ' ready' : '')} /> : null}
      </div>
      {gates > 0 ? (
        <div className="arm-pips">
          {t('panels.armory.breaks')}
          {Array.from({ length: gates }, (_, k) => (
            <i key={k} className={k < a.breaks ? 'on' : ''} />
          ))}
        </div>
      ) : null}
      <div className="arm-bonus">
        {rows.map(([k, now, next]) => (
          <BonusRow key={k} k={k} now={now} next={next} maxed={maxed} />
        ))}
      </div>
      {gate ? (
        <div className="arm-gate-note">
          <Icon id="warn" />
          <span>{t('panels.armory.gate_note')}</span>
        </div>
      ) : (
        <div className="arm-desc">
          <Said text={a.desc} segs={a.desc_segs} />
        </div>
      )}
      <div className="arm-act">
        {maxed ? (
          <span className="maxed">{t('panels.armory.maxed')}</span>
        ) : (
          <button
            className={'btn ' + (gate ? 'break' : '')}
            {...softDisabled(!a.affordable, () =>
              run(
                { cmd: 'upgrade', track: a.id },
                gate ? t('panels.armory.broke', { name: a.ref.name }) : t('panels.armory.upgraded', { name: a.ref.name, level: a.level + 1 }),
              ),
            )}
          >
            {gate ? <Icon id="unlock" /> : <Icon id="plus" />}
            {gate ? t('panels.armory.breakthrough') : t('panels.armory.upgrade')}
            <Cost cost={a.cost} have={view.resources} />
          </button>
        )}
      </div>
    </div>
  );
}

function BonusRow({ k, now, next, maxed }: { k: string; now: number; next: number; maxed: boolean }) {
  return (
    <>
      <span className="k">{k}</span>
      <span className="num">{t('panels.armory.pct', { v: now })}</span>
      {maxed || next === now ? (
        <>
          <span />
          <span />
        </>
      ) : (
        <>
          <span className="arrow">→</span>
          <span className="num after">{t('panels.armory.pct', { v: next })}</span>
        </>
      )}
    </>
  );
}

export function CycleBlock() {
  const { view, run, confirm } = useCtx();
  const g = useGlossary();
  return (
    <Section title={t('panels.cycle.title', { n: view.cycle })} icon="collapse" tone="bad" hint={view.modifier_ref ? <RefChip r={view.modifier_ref} /> : undefined}>
      {view.modifier_desc ? (
        <div className="small muted">
          <Said text={view.modifier_desc} />
        </div>
      ) : null}
      <div className="stack" style={{ gap: 2, marginTop: 6 }}>
        {(view.results?.lines ?? []).map(([k, v]) => (
          <div key={k} className="row small">
            <span className="grow">
              <Said text={k} />
            </span>
            <span className="num">{v}</span>
          </div>
        ))}
        <div className="row">
          <b className="grow">{t('panels.cycle.exp')}</b>
          <b className="num">{view.results?.total ?? 0}</b>
        </div>
      </div>
      <div style={{ marginTop: 8 }}>
        <button
          className="btn danger small"
          onClick={() => {
            const carryRef = view.org.carry ? (view.org.carry.op_ref ?? opRef(view, view.org.carry.op)) : undefined;
            const archived = view.research?.archive ?? [];
            confirm({
              title: t('panels.cycle.confirm_title'),
              body: (
                <div className="split" style={{ gap: 12 }}>
                  <div className="col">
                    <b>{t('panels.cycle.cleared')}</b>
                    <div className="small muted">{t('panels.cycle.cleared_list')}</div>
                  </div>
                  <div className="col">
                    <b>{t('panels.cycle.kept')}</b>
                    <div className="small muted">
                      {tn('panels.cycle.kept_list', {
                        exp: view.results?.total ?? 0,
                        carry: carryRef ? <RefChip r={carryRef} /> : (view.org.carry?.op_ref.name ?? t('panels.cycle.none_picked')),
                        sealed: view.sealed?.length ?? 0,
                        doctrines: archived.length
                          ? archived.map((d, k) => (
                              <span key={d.id}>
                                {k > 0 ? t('panels.sep.list') : null}
                                <RefChip r={d.ref ?? cardRef(g, `doctrine.${d.id}`, view)} />
                              </span>
                            ))
                          : t('panels.cycle.none_picked'),
                      })}
                    </div>
                  </div>
                </div>
              ),
              ok: t('panels.cycle.confirm_ok'),
              danger: true,
              onOk: () => run({ cmd: 'collapse' }, t('panels.cycle.collapsed')),
            });
          }}
        >
          {t('panels.cycle.collapse')}
        </button>
      </div>
    </Section>
  );
}
