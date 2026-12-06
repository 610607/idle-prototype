import { useMemo, useRef, useState, type ReactNode } from 'react';
import { createPortal } from 'react-dom';
import { t, tn } from '../i18n';
import { Icon } from '../icons';
import type { Command, HeldRefitView, OpView, RoutineSource, SquadView, Tag, View } from '../types';
import { resIndex, resKeys, resWith } from '../resources';
import { Bar, Cost, DryRunView, fmtIn, OUTCOME_NAMES, Page, Rarity, Section, shows, softDisabled, SQUAD_HEX, TagChip, TagIO, useCtx } from './common';
import { ArmoryPanel, HealButton, HpBar, SealedSection, SpecialsSection } from './Panels';
import { OpDetail } from './Sheets';
import { RoutineMarks, useRoutine } from './Routine';
import { cardRef, DiagnosisLine, opRef, PassedLine, ReactionChip, RefChip, resRef, Said, squadRef, Term, TileLink, useGlossary } from './Term';
import { canRecall, loopRoute, startPlan } from './Plan';
import { Portrait } from './Portrait';

let shownSquad: number | null = null;

export function squadSize(game: { balance: { squad_size: number } }): number {
  return game.balance.squad_size;
}

export function lineupOf(s: SquadView): number[] {
  return s.pending ?? s.members;
}

export function lineupNote(s: SquadView, done: string): string {
  return s.running ? t('team.later.note', { what: done }) : done;
}

export function awayWith(squads: SquadView[], op: number, squad?: number): SquadView | undefined {
  return squads.find((x) => x.id !== squad && x.running && x.members.includes(op));
}

function classIcon(classes: [string, string, string][], id: string): string | undefined {
  return classes.find((c) => c[0] === id)?.[2];
}

export function SquadsPanel() {
  const { view } = useCtx();
  const [sel, setSel] = useState<number | null>(shownSquad);
  const k = Math.max(0, view.squads.findIndex((s) => s.id === sel));
  const s = view.squads[k];
  const pick = (id: number) => {
    shownSquad = id;
    setSel(id);
  };
  return (
    <Section title={t('panels.squads.title')} icon="squad" tone="elec" hint={<MedHead />}>
      {view.squads.length > 1 ? (
        <div className="squad-tabs" role="tablist">
          {view.squads.map((q, i) => (
            <SquadTab key={q.id} s={q} color={SQUAD_HEX[i % SQUAD_HEX.length]!} on={i === k} onClick={() => pick(q.id)} />
          ))}
        </div>
      ) : null}
      {s ? <SquadCard key={s.id} s={s} color={SQUAD_HEX[k % SQUAD_HEX.length]!} /> : null}
      {view.threat ? (
        <div className="small muted" style={{ marginTop: 6 }}>
          <Term id="word.threat">{t('panels.squads.threat', { n: view.threat.value, level: (view.threat.level_bp / 10000).toFixed(1) })}</Term>
          {t('panels.sep.list')}
          {t('panels.squads.threat_note', { x: (view.threat.strength_bp / 10000).toFixed(1), next: view.threat.next })}
        </div>
      ) : null}
    </Section>
  );
}

function SquadTab({ s, color, on, onClick }: { s: SquadView; color: string; on: boolean; onClick: () => void }) {
  const { game } = useCtx();
  return (
    <button className="squad-tab" role="tab" aria-selected={on} onClick={onClick} style={{ ['--squad' as string]: color }}>
      <b className="ellipsis">{s.ref.name}</b>
      <span className="num">
        {s.members.length}/{squadSize(game)}
      </span>
      {s.last?.stopped ? <Icon id="warn" size={16} className="warn" /> : s.running ? <Icon id="route" size={16} /> : null}
    </button>
  );
}

const MED_STEP = 10;

function MedHead() {
  const { view, run } = useCtx();
  const med = resWith('healing');
  const have = view.resources[med] ?? 0;
  const m = view.med_line;
  if (!have && !view.income[resIndex(med)] && !shows(view, 'medicine') && !m) return null;
  const set = (on: boolean, below_pct: number, reserve: number) => run({ cmd: 'set_med_line', on, below_pct, reserve }, t('panels.med_line.saved'));
  return (
    <span className="med-head">
      <RefChip r={resRef(med)} n={have} compact />
      {m ? (
        <span className={'med-line' + (m.on ? ' on' : '')} title={t(m.on ? 'panels.med_line.on' : 'panels.med_line.off', { pct: m.below_pct, reserve: m.reserve })}>
          <label className="switch">
            <input type="checkbox" checked={m.on} onChange={(e) => set(e.target.checked, m.below_pct, m.reserve)} />
            <Term id="word.med_line">
              <b>{t('panels.med_line.title')}</b>
            </Term>
          </label>
          <span className="stepper">
            <button aria-label={t('panels.med_line.lower')} title={t('panels.med_line.lower')} onClick={() => set(m.on, Math.max(MED_STEP, m.below_pct - MED_STEP), m.reserve)}>
              <Icon id="minus" size={16} />
            </button>
            <span>{t('squads.med.below', { pct: m.below_pct })}</span>
            <button aria-label={t('panels.med_line.higher')} title={t('panels.med_line.higher')} onClick={() => set(m.on, Math.min(100, m.below_pct + MED_STEP), m.reserve)}>
              <Icon id="plus" size={16} />
            </button>
          </span>
          <span className="stepper">
            <button aria-label={t('panels.med_line.less')} title={t('panels.med_line.less')} onClick={() => set(m.on, m.below_pct, Math.max(0, m.reserve - MED_STEP))}>
              <Icon id="minus" size={16} />
            </button>
            <span>{tn('squads.med.reserve', { res: <RefChip r={resRef(med)} compact />, n: m.reserve })}</span>
            <button aria-label={t('panels.med_line.more')} title={t('panels.med_line.more')} onClick={() => set(m.on, m.below_pct, m.reserve + MED_STEP)}>
              <Icon id="plus" size={16} />
            </button>
          </span>
          {m.short ? <span className="chip bad">{tn('squads.med.short', { res: <RefChip r={resRef(med)} /> })}</span> : null}
        </span>
      ) : null}
    </span>
  );
}

/** What a squad is doing now, in a line: on the squad's card and in the overview (desktop). */
function squadStatus(view: View, now: number, s: SquadView, members: OpView[]): ReactNode {
  const trip = s.running;
  const routes = shows(view, 'routes');
  const loop = loopRoute(s);
  const after = trip ? (
    <>
      {s.queued?.length ? tn('panels.squad.queued', { tile: <TileLink tile={s.queued[s.queued.length - 1]!} /> }) : null}
      {trip.once && loop.length ? t('panels.squad.then_loop') : null}
    </>
  ) : null;
  return !members.length
    ? t('panels.squad.no_members')
    : s.force
      ? t('panels.squad.force_next')
      : trip
        ? trip.end - now <= 0
          ? t('panels.squad.arriving')
          : (
            <>
              {t(trip.once ? 'panels.squad.on_dispatch' : 'panels.squad.on_route', { left: fmtIn(trip.end - now) })}
              {trip.results.length
                ? tn('panels.squad.heading', {
                    tiles: trip.results.map((r, k) => (
                      <span key={r.tile}>
                        {k > 0 ? t('panels.sep.list') : null}
                        <TileLink r={r.tile_ref} tile={r.tile} />
                      </span>
                    )),
                  })
                : null}
              {trip.deploy_secs ? t('panels.squad.deploying', { time: fmtIn(trip.deploy_secs) }) : null}
              {after}
            </>
          )
        : s.wait
          ? tn('panels.squad.wait', { why: <Said text={s.wait.text} segs={s.wait.text_segs} /> })
          : members.every((m) => m.health.down)
            ? t('panels.squad.all_down')
            : s.route.length
              ? t('panels.squad.ready')
              : s.parked?.length
                ? t('panels.squad.parked')
                : routes
                  ? t('panels.squad.no_route')
                  : t('panels.squad.idle_dispatch');
}

function SquadCard({ s, color }: { s: SquadView; color: string }) {
  const { game, view, now, open, run, setPlan } = useCtx();
  const stop = s.last?.stopped ?? null;
  const members = s.members.map((id) => view.operatives.find((o) => o.id === id)).filter(Boolean) as OpView[];
  const trip = s.running;
  const routes = shows(view, 'routes');
  const sortie = shows(view, 'dispatch');
  const edit = shows(view, 'squad');
  const size = squadSize(game);
  const loop = loopRoute(s);
  const tileNodes = (r: number[], sep: string) =>
    r.map((i, k) => (
      <span key={`${i}:${k}`}>
        {k > 0 ? sep : null}
        <TileLink tile={i} />
      </span>
    ));
  const status = squadStatus(view, now, s, members);
  const hurt = members.filter((m) => m.health.heal && !m.health.away && (m.health.down || m.health.hp < m.health.max));
  return (
    <div className="squad-card" style={{ ['--squad' as string]: color }}>
      <div className="squad-head">
        <h3>
          <RefChip r={s.ref ?? squadRef(view, s.id)} />
        </h3>
        <div className="squad-acts">
          {sortie ? (
            <button className="btn small" onClick={() => startPlan(setPlan, s)} disabled={!members.length}>
              <Icon id="route" size={16} /> {t('panels.squad.plan')}
            </button>
          ) : null}
          {sortie && canRecall(s) ? (
            <button className="btn small" onClick={() => run({ cmd: 'recall', squad: s.id }, t('panels.squad.recalled', { squad: s.ref.name }))}>
              {t('panels.squad.recall')}
            </button>
          ) : null}
          {edit ? (
            <button className="btn small" onClick={() => open({ kind: 'pick', squad: s.id })}>
              <Icon id="roster" size={16} /> {t('team.squad.pick')}
            </button>
          ) : null}
          <button className="btn small ghost" onClick={() => open({ kind: 'squad', squad: s.id })}>
            {t('panels.squad.details')}
          </button>
        </div>
        <div className="small muted squad-status">{status}</div>
      </div>
      {!members.length && !s.pending && edit ? (
        <div className="row squad-empty">
          <span className="small muted grow">{t('team.empty.hint')}</span>
          <button className="btn small primary" onClick={() => open({ kind: 'pick', squad: s.id })}>
            <Icon id="plus" size={16} /> {t('team.empty.go')}
          </button>
        </div>
      ) : null}
      <PendingLine s={s} />
      <div className="formation">
        <Formation s={s} canAdd={edit && lineupOf(s).length < size} canMove={edit} />
        <div className="squad-info">
          <SquadTags s={s} members={members} />
          {hurt.length ? (
            <div className="squad-heal">
              <HealAllButton ops={members} squad={s.id} min={1} />
            </div>
          ) : null}
        </div>
      </div>
      {loop.length || trip || s.last ? (
        <details className="squad-trip">
          <summary>
            <Icon id="route" size={16} />
            {t('panels.squad.trip')}
          </summary>
          <div className="stack" style={{ gap: 6 }}>
            {trip ? <Bar value={now - trip.start} max={trip.end - trip.start} /> : null}
            {loop.length ? <div className="row wrap small faint" style={{ gap: 4 }}>{tn('panels.squad.route_list', { tiles: tileNodes(loop, ' → ') })}</div> : null}
            {trip ? <PassedLine passed={trip.passed} label={t('panels.squad.passed_now')} /> : <PassedLine passed={s.last?.passed} label={t('panels.squad.passed_last')} />}
            {s.last ? (
              <div className={'row wrap small ' + (s.last.outcome === 'victory' ? 'good' : 'bad')} style={{ gap: 4 }}>
                {s.last.results.length
                  ? tn('panels.squad.last_results', {
                      outcome: OUTCOME_NAMES[s.last.outcome],
                      results: s.last.results.map((r, k) => (
                        <span key={r.tile}>
                          {k > 0 ? t('panels.sep.list') : null}
                          <TileLink r={r.tile_ref} tile={r.tile} />
                        </span>
                      )),
                    })
                  : t('panels.squad.last_patrol', { outcome: OUTCOME_NAMES[s.last.outcome] })}
                {s.last.forced ? t('panels.squad.forced') : null}
                {s.last.healed_at?.length
                  ? tn('panels.squad.healed_at', {
                      tiles: tileNodes(s.last.healed_at, t('panels.sep.list')),
                      medical: <TagChip tag="medical" />,
                    })
                  : null}
                {resKeys()
                  .filter((k) => (s.last!.loot[k] ?? 0) > 0)
                  .map((k) => (
                    <RefChip key={k} r={resRef(k)} n={`+${s.last!.loot[k]}`} compact />
                  ))}
              </div>
            ) : null}
          </div>
        </details>
      ) : null}
      <DiagnosisLine d={s.last?.diagnosis} />
      {stop ? (
        <div className="row wrap small warn stop-line" style={{ gap: 6 }}>
          <span className="grow">
            {tn(stop.low_hp ? 'panels.squad.stopped_hp' : 'panels.squad.stopped', {
              tile: <TileLink r={stop.tile_ref} tile={stop.tile} />,
              outcome: stop.outcome ? OUTCOME_NAMES[stop.outcome] : '',
            })}
          </span>
          {stop.report !== null ? (
            <button className="btn small ghost" onClick={() => open({ kind: 'report', title: `${s.ref.name} · ${stop.tile_ref.name}`, load: () => game.report(stop.report!), diagnosis: () => game.reportDiagnosis(stop.report!) })}>
              {t('panels.squad.why')}
            </button>
          ) : null}
          {s.assault && routes ? (
            <button className="btn small" onClick={() => run({ cmd: 'assault', squad: s.id }, t('panels.squad.assault_done', { squad: s.ref.name, tile: stop.tile_ref.name }))}>
              {t('panels.squad.assault')}
            </button>
          ) : null}
        </div>
      ) : null}
    </div>
  );
}

export function PendingLine({ s }: { s: SquadView }) {
  const { view, run } = useCtx();
  if (!s.pending && !s.refits?.length) return null;
  const joins = s.pending?.filter((m) => !s.members.includes(m)) ?? [];
  const leaves = s.pending ? s.members.filter((m) => !s.pending!.includes(m)) : [];
  return (
    <>
      {s.pending ? (
        <div className="row wrap squad-pending" style={{ gap: 4 }}>
          <span className="chip warn">{t('team.later.title')}</span>
          {joins.map((m) => (
            <span key={'in' + m} className="chip good">
              {tn('team.later.in', { name: <RefChip r={opRef(view, m)} /> })}
            </span>
          ))}
          {leaves.map((m) => (
            <span key={'out' + m} className="chip bad">
              {tn('team.later.out', { name: <RefChip r={opRef(view, m)} /> })}
            </span>
          ))}
          <button className="btn small ghost" onClick={() => run({ cmd: 'set_squad', squad: s.id, members: s.members }, t('team.later.undone', { squad: s.ref.name }))}>
            {t('team.later.undo')}
          </button>
        </div>
      ) : null}
      {s.refits?.map((h) => (
        <div key={'refit' + h.host} className="row wrap squad-pending" style={{ gap: 4 }}>
          <span className="chip warn">{t('team.later.title')}</span>
          <span className="chip">{refitSaid(h)}</span>
          <RefitUndo host={h.host} />
        </div>
      ))}
    </>
  );
}

/** One held change to what someone carries, as a sentence with its mentions. */
export function refitSaid(h: HeldRefitView): ReactNode {
  const name = <RefChip r={h.host_ref} />;
  if (h.kind === 'equip' && h.item_ref) return tn('team.later.refit_equip', { name, item: <RefChip r={h.item_ref} /> });
  if (h.kind === 'fit' && h.op_ref) return tn('team.later.refit_fit', { name, op: <RefChip r={h.op_ref} /> });
  return tn('team.later.refit_off', { name });
}

/** 撤销 a held change: ask for what the host carries now (the engine drops what was held). */
export function RefitUndo({ host }: { host: number }) {
  const { view, run } = useCtx();
  const o = view.operatives.find((x) => x.id === host);
  if (!o) return null;
  const cmd: Command = o.riders?.length
    ? { cmd: 'fit', host: o.id, op: Number(o.riders[0].id) }
    : o.equipment
      ? { cmd: 'equip', op: o.id, item: o.equipment.id }
      : { cmd: 'equip', op: o.id, item: null };
  return (
    <button className="btn small ghost" onClick={() => run(cmd, t('team.later.refit_undone', { name: o.ref.name }))}>
      {t('team.later.undo')}
    </button>
  );
}

/** 阵盘: the six real places, two rows by three columns (slot = column × 2 + row). Tap someone,
 *  then another place: they move there, or change places with whoever stands there. Tap them
 *  again for their sheet. An empty place with nobody picked adds a member. Out on a trip, the
 *  places shown and changed are the ones held for when the squad is back. */
/** A drag in the formation: who, from which slot, where the pointer is and over which slot. */
type Drag = { id: number; from: number; x: number; y: number; over: number | null; moved: boolean };
/** Pixels a press travels before it is a drag (less is a tap: the sheet opens). */
const DRAG_START_PX = 6;

function Formation({ s, canAdd, canMove }: { s: SquadView; canAdd: boolean; canMove: boolean }) {
  const { view, open, run } = useCtx();
  const [drag, setDrag] = useState<Drag | null>(null);
  const dragRef = useRef<Drag | null>(null);
  const startRef = useRef<{ x: number; y: number } | null>(null);
  // A press that turned into a drag: its click does not open the sheet.
  const dragged = useRef(false);
  const boardRef = useRef<HTMLDivElement>(null);
  const cells = s.pending_cells ?? s.cells;
  const who = (id: number | null) => (id == null ? undefined : view.operatives.find((o) => o.id === id));
  // 随队的建筑: what stands in the lineup without being a person (`View.units`).
  const unit = (id: number | null) => (id == null ? undefined : view.units?.find((u) => u.id === id));
  const nameOf = (id: number) => {
    const m = who(id) ?? unit(id);
    return m ? ('name' in m ? (m.ref?.name ?? m.name) : m.ref.name) : '';
  };
  const moveTo = (id: number, slot: number) => {
    const other = cells[slot] ?? null;
    const done = other != null && other !== id ? t('team.arrange.swapped', { op: nameOf(id), other: nameOf(other) }) : t('team.arrange.moved', { op: nameOf(id) });
    run({ cmd: 'arrange', squad: s.id, op: id, slot }, lineupNote(s, done));
  };
  const slotAt = (x: number, y: number): number | null => {
    const el = document.elementFromPoint(x, y)?.closest('[data-slot]');
    if (!el || !boardRef.current?.contains(el)) return null;
    const n = Number(el.getAttribute('data-slot'));
    return Number.isFinite(n) ? n : null;
  };
  const set = (d: Drag | null) => {
    dragRef.current = d;
    setDrag(d);
  };
  // The portrait: a tap opens the sheet (a person's) ; with `canMove`, pressing and dragging
  // carries them to another slot (onto someone: the two change places).
  const grab = (id: number, slot: number) =>
    canMove
      ? {
          onPointerDown: (e: React.PointerEvent) => {
            if (e.button !== 0) return;
            dragged.current = false;
            startRef.current = { x: e.clientX, y: e.clientY };
            dragRef.current = { id, from: slot, x: e.clientX, y: e.clientY, over: slot, moved: false };
            (e.currentTarget as HTMLElement).setPointerCapture?.(e.pointerId);
          },
          onPointerMove: (e: React.PointerEvent) => {
            const d = dragRef.current;
            const st = startRef.current;
            if (!d || !st || d.id !== id) return;
            if (!d.moved && Math.hypot(e.clientX - st.x, e.clientY - st.y) < DRAG_START_PX) return;
            set({ ...d, moved: true, x: e.clientX, y: e.clientY, over: slotAt(e.clientX, e.clientY) });
          },
          onPointerUp: () => {
            const d = dragRef.current;
            startRef.current = null;
            if (d?.moved) {
              dragged.current = true;
              if (d.over != null && d.over !== d.from) moveTo(d.id, d.over);
            }
            set(null);
          },
          onPointerCancel: () => {
            startRef.current = null;
            set(null);
          },
          // The portrait is an image: the browser's own image drag would cancel the pointer.
          onDragStart: (e: React.DragEvent) => e.preventDefault(),
        }
      : {};
  const tap = (id: number, person: boolean) => () => {
    if (dragged.current) {
      dragged.current = false;
      return;
    }
    if (person) open({ kind: 'op', op: id });
  };
  const ghost = drag?.moved ? (who(drag.id) ?? unit(drag.id)) : undefined;
  const rows = [0, 1];
  const cols = [0, 1, 2];
  const over = (slot: number) => (drag?.moved && drag.over === slot && drag.from !== slot ? ' target' : '');
  return (
    <div ref={boardRef} className={'formation-board' + (drag?.moved ? ' dragging' : '')} role="group" aria-label={t('team.formation.title')}>
      <div className="foe-side">{t('team.formation.foe')}</div>
      {rows.map((r) => (
        <div key={r} className="niche-row" style={{ gridTemplateColumns: `auto repeat(${cols.length}, minmax(0, 1fr))` }}>
          <span className="niche-row-name">{t(r ? 'row.back' : 'row.front')}</span>
          {cols.map((c) => {
            const slot = c * 2 + r;
            const m = who(cells[slot] ?? null);
            const u = m ? undefined : unit(cells[slot] ?? null);
            if (u) {
              const h = u.health;
              const pct = h.down ? 0 : Math.round((h.hp * 100) / Math.max(1, h.max));
              const on = drag?.moved && drag.id === u.id;
              return (
                <div key={u.id} data-slot={slot} className={'niche filled building' + (h.down ? ' down' : '') + (on ? ' picked' : over(slot))}>
                  <button className={'niche-pick' + (canMove ? ' grab' : '')} disabled={!canMove} aria-label={u.ref?.name ?? u.name} {...grab(u.id, slot)} onClick={tap(u.id, false)}>
                    <span className="niche-art building">
                      <Icon id={u.ref?.icon ?? u.icon} size={32} />
                    </span>
                  </button>
                  <span className="niche-name ellipsis">{u.ref ? <RefChip r={u.ref} /> : u.name}</span>
                  <span className={'niche-hp ' + (h.down || pct < 30 ? 'bad' : pct < 60 ? 'warn' : 'good')} aria-hidden>
                    <i style={{ width: `${pct}%` }} />
                  </span>
                  <span className="niche-rider tiny ellipsis">{u.tile != null ? t('team.unit.kept', { tile: view.tiles[u.tile]?.ref.name ?? '' }) : t('team.unit.no_home')}</span>
                </div>
              );
            }
            if (!m) {
              return (
                <button
                  key={'e' + slot}
                  data-slot={slot}
                  className={'niche empty' + over(slot)}
                  disabled={!canAdd}
                  onClick={() => open({ kind: 'pick', squad: s.id })}
                  aria-label={t('team.slot.add')}
                  title={canAdd ? t('team.slot.add') : undefined}
                >
                  <span className="niche-art">{canAdd ? <Icon id="plus" size={16} /> : null}</span>
                </button>
              );
            }
            const h = m.health;
            const pct = h.down ? 0 : Math.round((h.hp * 100) / Math.max(1, h.max));
            const on = drag?.moved && drag.id === m.id;
            const term = m.ref?.term ?? `op.${m.id}`;
            return (
              <div key={m.id} data-slot={slot} className={`niche filled rar-${m.rarity}` + (h.down ? ' down' : '') + (on ? ' picked' : over(slot))}>
                <button className={'niche-pick' + (canMove ? ' grab' : '')} aria-label={t('team.arrange.open', { op: m.ref.name })} title={m.status} {...grab(m.id, slot)} onClick={tap(m.id, true)}>
                  <span className={'niche-art' + (m.side === 'otherworld' ? ' otherworld' : '')}>
                    <Portrait op={m} size={48} />
                  </span>
                </button>
                <button className="niche-name ellipsis" data-term={term} data-open="panel" onClick={() => open({ kind: 'op', op: m.id })}>
                  {m.ref.name}
                </button>
                <span className={'niche-hp ' + (h.down || pct < 30 ? 'bad' : pct < 60 ? 'warn' : 'good')} aria-hidden>
                  <i style={{ width: `${pct}%` }} />
                </span>
                {m.riders?.length ? (
                  <span className="niche-rider tiny">
                    {tn('team.slot.rider', {
                      names: m.riders.map((r, k) => (
                        <span key={r.id}>
                          {k ? t('panels.sep.list') : null}
                          <RefChip r={r} compact />
                        </span>
                      )),
                    })}
                  </span>
                ) : null}
              </div>
            );
          })}
        </div>
      ))}
      {canMove && s.members.length ? <div className="tiny faint formation-hint">{s.pending_cells ? t('team.arrange.tip_later') : t('team.arrange.tip')}</div> : null}
      {/* 虚影挂到 body 上：页面里有带 transform 的祖先时，position: fixed 会改按那个祖先定位，虚影就跑偏了 */}
      {ghost
        ? createPortal(
            <span className="drag-ghost" style={{ left: drag!.x, top: drag!.y }} aria-hidden>
              {'name' in ghost ? <Icon id={ghost.ref?.icon ?? ghost.icon} size={32} /> : <Portrait op={ghost} size={48} />}
            </span>,
            document.body,
          )
        : null}
    </div>
  );
}

function SquadTags({ s, members }: { s: SquadView; members: OpView[] }) {
  const { game, view } = useCtx();
  const g = useGlossary();
  const routine = useMemo(() => game.routine(), [game, view.revision]); // eslint-disable-line react-hooks/exhaustive-deps
  const order = (a: Tag, b: Tag) => game.content.tags.findIndex((d) => d.id === a) - game.content.tags.findIndex((d) => d.id === b);
  const givers = routine.formed.flatMap((e) => [e.a, e.b].flatMap((side) => side.givers.map((src) => ({ src, tag: side.tag.id as Tag }))));
  const linked = g.terms.flatMap((x) => (x.kind === 'reaction' && x.links ? x.links.sides : [])).flatMap((side) => (side.tag ? side.who.filter((c) => c.kind === 'squad').map((c) => ({ line: c.name, tag: side.tag! })) : []));
  const onFoe = (pred: (src: RoutineSource) => boolean, line: (l: string) => boolean) => new Set([...givers.filter((x) => pred(x.src)).map((x) => x.tag), ...linked.filter((x) => line(x.line)).map((x) => x.tag)]);
  const trigger = new Set<Tag>();
  const carry = new Map<Tag, number | undefined>();
  const take = (writes: Tag[], foe: Set<Tag>) => {
    foe.forEach((x) => trigger.add(x));
    for (const w of writes) if (!foe.has(w) && !carry.has(w)) carry.set(w, undefined);
  };
  const heldLine = t('view.routine.src.held', { thing: '' });
  for (const m of members) {
    const mine = t('view.routine.src.squad', { who: m.ref.name, thing: '' });
    take(m.writes, onFoe((src) => src.at === 'squad' && src.who === m.ref.name, (l) => l.startsWith(mine)));
  }
  for (const d of view.research?.held ?? []) {
    take(g.carries[`doctrine.${d.id}`]?.writes ?? [], onFoe((src) => src.at === 'held' && src.id === d.id, (l) => l.startsWith(heldLine) && l.includes(d.ref.name)));
  }
  for (const m of members) for (const c of m.health.carried ?? []) carry.set(c.id, (carry.get(c.id) ?? 0) + c.n);
  const reactions = routine.formed.filter((e) => e.squads.includes(s.ref.name));
  const cards = new Set<string>(reactions.map((e) => e.id));
  const seconds = g.terms
    .filter((x) => x.kind === 'at')
    .flatMap((x) => x.groups ?? [])
    .filter((gr) => gr.research)
    .flatMap((gr) => gr.rows)
    .filter((r) => r.by?.held && r.tags.filter((c) => cards.has(c)).length >= Math.min(2, r.tags.length));
  const none = <span className="tiny faint">{t('team.tags.none')}</span>;
  return (
    <div className="squad-tags">
      <div className="tag-group">
        <span className="tag-group-name">{t('team.tags.carry')}</span>
        <span className="tag-group-chips">{carry.size ? [...carry.keys()].sort(order).map((tag) => <TagChip key={tag} tag={tag} n={carry.get(tag)} />) : none}</span>
      </div>
      <div className="tag-group">
        <span className="tag-group-name">{t('team.tags.trigger')}</span>
        <span className="tag-group-chips">
          {[...trigger].sort(order).map((tag) => (
            <TagChip key={tag} tag={tag} />
          ))}
          {reactions.filter((e) => !view.hidden?.[`reaction:${e.id}`]).map((e) => {
            const term = g.terms.find((x) => x.id === `reaction.${e.id}`);
            const known = e.seen || !!term?.row?.known;
            return <ReactionChip key={e.id} term={term?.id} name={known ? (term?.name ?? e.name) : e.name} known={known} />;
          })}
          {seconds.filter((r) => !view.hidden?.[`reaction:${r.id}`]).map((r) => (
            <ReactionChip key={r.id} term={r.term} name={r.name} known={r.known} second />
          ))}
          {!trigger.size && !reactions.length ? none : null}
        </span>
      </div>
    </div>
  );
}

export function OpCard({
  o,
  onClick,
  mark,
  selected,
  disabled,
}: {
  o: OpView;
  onClick: () => void;
  mark?: ReactNode;
  selected?: boolean;
  disabled?: boolean;
  inPick?: boolean;
}) {
  const { game, view } = useCtx();
  const g = useGlossary();
  const ci = classIcon(game.content.classes, o.class);
  return (
    <div className={`op-card rar-${o.rarity}` + (selected ? ' selected' : '') + (o.health.down ? ' down' : '')}>
      <button
        className="op-card-main"
        {...softDisabled(disabled, onClick)}
        aria-pressed={selected}
        title={o.status}
      >
        <span className={'op-card-art' + (o.side === 'otherworld' ? ' otherworld' : '')}>
          <Portrait op={o} size={48} />
          {ci && ci !== o.ref.icon ? (
            <span className="op-card-class" title={o.class_ref.name}>
              <Icon id={ci} size={16} />
            </span>
          ) : null}
          <span className="op-card-rar">{o.rarity_name}</span>
          {o.locked ? (
            <span className="op-card-lock">
              <Icon id="lock" size={16} />
            </span>
          ) : null}
        </span>
        {mark ? <span className="op-card-mark">{mark}</span> : null}
        <RefChip r={o.ref ?? opRef(view, o.id)} />
        <RefChip r={o.class_ref ?? cardRef(g, `class.${o.class}`, view)} />
        <HpBar o={o} />
        {o.writes.length || o.health.carried?.length ? (
          <span className="op-card-tags">
            {o.writes.map((w) => (
              <TagChip key={'w' + w} tag={w} />
            ))}
            {o.health.carried?.map((c) => (
              <TagChip key={'c' + c.id} r={c.ref} tag={c.id} n={c.n} />
            ))}
          </span>
        ) : null}
      </button>
    </div>
  );
}

/** 随队的建筑 in the pick sheet: each building of ours that can fight and has a gear slot. One
 *  that can march comes in (or, in the squad, stands down back to its tile); one that cannot yet
 *  says what it lacks. Out on a trip the change waits like any other. */
function UnitPicks({ squad, base, full }: { squad: number; base: number[]; full: boolean }) {
  const { view, run } = useCtx();
  const s = view.squads.find((x) => x.id === squad);
  const units = view.units ?? [];
  if (!s || !units.length) return null;
  return (
    <Section title={t('team.unit.title')}>
      <div className="col" style={{ gap: 6 }}>
        {units.map((u) => {
          const name = u.ref?.name ?? u.name;
          const inIt = base.includes(u.id);
          const elsewhere = u.squad != null && u.squad !== squad;
          const can = inIt || (u.marches && !full && !elsewhere && !u.health.down);
          const tap = () =>
            inIt
              ? run({ cmd: 'set_squad', squad, members: base.filter((m) => m !== u.id) }, lineupNote(s, t('team.unit.out_done', { name })))
              : run({ cmd: 'set_squad', squad, members: [...base, u.id] }, lineupNote(s, t('team.unit.in_done', { name, squad: s.ref.name })));
          const why = inIt ? t('team.unit.in') : elsewhere ? t('team.unit.elsewhere') : !u.marches ? t('team.unit.cannot') : full ? t('team.pick.full_hint', { squad: s.ref.name }) : u.health.down ? t('team.unit.down') : t('team.unit.can');
          return (
            <div key={u.id} className={'unit-pick row' + (inIt ? ' selected' : '')}>
              <Icon id={u.ref?.icon ?? u.icon} size={32} />
              <span className="col grow" style={{ alignItems: 'flex-start' }}>
                {u.ref ? <RefChip r={u.ref} /> : <span>{u.name}</span>}
                <span className="tiny faint">{why}</span>
              </span>
              <button className="btn small" {...softDisabled(!can, tap)} aria-pressed={inIt}>
                {t(inIt ? 'team.unit.out' : 'team.unit.in_btn')}
              </button>
            </div>
          );
        })}
      </div>
    </Section>
  );
}

type SortKey = 'default' | 'rarity' | 'hp' | 'atk';
let lastSort: SortKey = 'default';
let lastClass: string | null = null;

export function PickSheet({ squad, replace, onClose }: { squad: number; replace?: number; onClose: () => void }) {
  const { game, view, run, popTo } = useCtx();
  const [sort, setSort] = useState<SortKey>(lastSort);
  const [cls, setCls] = useState<string | null>(lastClass);
  const si = view.squads.findIndex((x) => x.id === squad);
  const s = view.squads[si];
  if (!s)
    return (
      <Page title={t('common.crumb.pick')} onClose={onClose}>
        <p className="muted">{t('team.pick.missing')}</p>
      </Page>
    );
  const size = squadSize(game);
  const base = lineupOf(s);
  const out = replace !== undefined && base.includes(replace) ? view.operatives.find((o) => o.id === replace) : undefined;
  const full = base.length >= size;
  const classes = [...new Map(view.operatives.map((o) => [o.class, o.class_ref.name])).entries()];
  const shown = view.operatives
    .filter((o) => cls === null || o.class === cls)
    .map((o, k) => ({ o, k }))
    .sort((a, b) => {
      const d = sort === 'rarity' ? b.o.rarity - a.o.rarity : sort === 'hp' ? b.o.derived.hp - a.o.derived.hp : sort === 'atk' ? b.o.derived.atk - a.o.derived.atk : 0;
      return d || a.k - b.k;
    })
    .map((x) => x.o);
  const setSortKeep = (k: SortKey) => {
    lastSort = k;
    setSort(k);
  };
  const setClsKeep = (c: string | null) => {
    lastClass = c;
    setCls(c);
  };
  const tap = (o: OpView) => {
    const inIt = base.includes(o.id);
    if (out) {
      if (o.id === out.id) return onClose();
      if (run({ cmd: 'set_squad', squad, members: base.map((m) => (m === out.id ? o.id : m)) }, lineupNote(s, t('team.pick.replaced', { op: o.ref.name, out: out.ref.name, squad: s.ref.name }))))
        popTo(0);
      return;
    }
    if (inIt) run({ cmd: 'set_squad', squad, members: base.filter((m) => m !== o.id) }, lineupNote(s, t('sheets.assign.left', { op: o.ref.name, squad: s.ref.name })));
    else run({ cmd: 'set_squad', squad, members: [...base, o.id] }, lineupNote(s, t('sheets.assign.joined', { op: o.ref.name, squad: s.ref.name })));
  };
  const color = SQUAD_HEX[si % SQUAD_HEX.length]!;
  return (
    <Page
      title={tn('team.pick.title', { squad: <RefChip r={s.ref ?? squadRef(view, s.id)} /> })}
      icon="roster"
      onClose={onClose}
      extra={
        <button className="btn small primary" onClick={onClose}>
          {t('team.pick.done')}
        </button>
      }
    >
      <div className="pick-tools">
        <div className="pick-row" role="group" aria-label={t('team.pick.class')}>
          <span className="pick-label">{t('team.pick.class')}</span>
          <button className="chip" aria-pressed={cls === null} onClick={() => setClsKeep(null)}>
            {t('team.pick.all')}
          </button>
          {classes.map(([id, name]) => {
            const ci = classIcon(game.content.classes, id);
            return (
              <button key={id} className="chip" aria-pressed={cls === id} onClick={() => setClsKeep(cls === id ? null : id)}>
                {ci ? <Icon id={ci} size={16} /> : null}
                {name}
              </button>
            );
          })}
        </div>
        <div className="pick-row" role="group" aria-label={t('team.pick.sort')}>
          <span className="pick-label">{t('team.pick.sort')}</span>
          <span className="seg">
            {(
              [
                ['default', t('team.sort.default')],
                ['rarity', t('team.sort.rarity')],
                ['hp', t('sheets.stat.hp')],
                ['atk', t('sheets.stat.atk')],
              ] as const
            ).map(([k, name]) => (
              <button key={k} aria-pressed={sort === k} onClick={() => setSortKeep(k)}>
                {name}
              </button>
            ))}
          </span>
        </div>
      </div>
      <div className="callout" style={{ ['--tone' as string]: color }}>
        <span className="grow">
          {out
            ? tn('team.pick.hint_replace', { name: <RefChip r={opRef(view, out.id)} />, squad: <RefChip r={s.ref ?? squadRef(view, s.id)} /> })
            : tn('team.pick.hint_add', { squad: <RefChip r={s.ref ?? squadRef(view, s.id)} />, n: base.length, size })}
          {s.running ? t('team.pick.hint_later') : ''}
        </span>
      </div>
      {shown.length === 0 ? <div className="empty">{t('team.pick.none')}</div> : null}
      <div className="op-grid">
        {shown.map((o) => {
          const inIt = base.includes(o.id);
          const a = o.assignment;
          const other = a.t === 'squad' && a.squad !== squad ? view.squads.findIndex((x) => x.id === a.squad) : -1;
          const away = awayWith(view.squads, o.id, squad);
          const mark = away ? (
            <span className="chip warn">{t('team.pick.away', { squad: away.ref.name })}</span>
          ) : inIt ? (
            <span className="chip solid" style={{ background: color }}>
              {out && o.id === out.id ? t('team.pick.out') : t('team.pick.in')}
            </span>
          ) : other >= 0 ? (
            <span className="chip" style={{ color: SQUAD_HEX[other % SQUAD_HEX.length] }}>
              {view.squads[other]!.ref.name}
            </span>
          ) : a.t === 'garrison' ? (
            <span className="chip">
              <Icon id="garrison" size={16} />
              {t('team.pick.garrison')}
            </span>
          ) : null;
          const blocked = !!away || (out ? inIt && o.id !== out.id : !inIt && full);
          return <OpCard key={o.id} o={o} inPick onClick={() => tap(o)} mark={mark} selected={inIt} disabled={blocked} />;
        })}
      </div>
      {!out && full ? <div className="small faint">{t('team.pick.full_hint', { squad: s.ref.name })}</div> : null}
      <UnitPicks squad={squad} base={base} full={full} />
    </Page>
  );
}

/** The team page's tabs (B1, docs/design-v2-ui.md): the squads, everyone, recruiting, gear. */
export type TeamTab = 'squads' | 'all' | 'recruit' | 'gear';
let shownTeamTab: TeamTab = 'squads';
/** Candidates waiting the last time the team page opened: new ones open it on 招募 (the key's
 *  badge counts them). */
let candidatesSeen = 0;

/** Who 一键治疗 heals, in the engine's order (`medic::heal_all_order`): hurt and at home, the
 *  downed first, then the most hurt. */
export function healOrder(ops: OpView[]): OpView[] {
  const missing = (o: OpView) => (o.health.max - o.health.hp) / Math.max(1, o.health.max);
  return ops
    .filter((o) => o.health.heal && !o.health.away && (o.health.down || o.health.hp < o.health.max))
    .sort((a, b) => Number(b.health.down) - Number(a.health.down) || missing(b) - missing(a) || a.id - b.id);
}

/** 一键治疗 for `ops` (a squad's when `squad` is given): what healing them all to full costs; short
 *  of it, the engine heals as far as the medicine goes. */
export function HealAllButton({ ops, squad, min = 2 }: { ops: OpView[]; squad?: number; min?: number }) {
  const { view, run } = useCtx();
  const order = healOrder(ops);
  if (order.length < min) return null;
  const med = resWith('healing');
  const have = view.resources[med] ?? 0;
  const full = order.reduce((n, o) => n + (o.health.heal?.full ?? 0), 0);
  return (
    <button
      className={'btn small' + (full <= have ? ' primary' : '')}
      {...softDisabled(have <= 0, () => run(squad === undefined ? { cmd: 'heal_all' } : { cmd: 'heal_all', squad }, t('team.heal_all.done', { n: order.length })))}
      title={full <= have ? undefined : t('team.heal_all.short', { have })}
    >
      {tn(squad === undefined ? 'team.heal_all.go' : 'team.heal_all.squad', { n: order.length, cost: <Cost cost={{ [med]: full }} have={view.resources} /> })}
    </button>
  );
}

export function TeamPage({ roster, under }: { roster: boolean; under?: ReactNode }) {
  const { view } = useCtx();
  const [tab, setTab] = useState<TeamTab>(() => {
    const n = view.candidates?.length ?? 0;
    if (n > candidatesSeen) shownTeamTab = 'recruit';
    candidatesSeen = n;
    return shownTeamTab;
  });
  const hurt = healOrder(view.operatives).length;
  const tabs: { id: TeamTab; name: string; icon: string; badge?: number }[] = [
    { id: 'squads', name: t('team.tab.squads'), icon: 'squad' },
    ...(roster ? [{ id: 'all' as const, name: t('team.tab.all'), icon: 'roster', badge: hurt || undefined }] : []),
    ...(view.candidates || hasSpecials(view) ? [{ id: 'recruit' as const, name: t('team.tab.recruit'), icon: 'candidate', badge: view.candidates?.length || undefined }] : []),
    ...(view.inventory || view.crafts?.recipes.length || view.sealed || hasArmory(view) ? [{ id: 'gear' as const, name: t('team.tab.gear'), icon: 'equip' }] : []),
  ];
  const cur = tabs.some((x) => x.id === tab) ? tab : 'squads';
  const go = (x: TeamTab) => {
    shownTeamTab = x;
    setTab(x);
  };
  return (
    <>
      {tabs.length > 1 ? (
        <div className="work-tabs team-tabs" role="tablist">
          {tabs.map((x) => (
            <button key={x.id} className="tab" role="tab" aria-selected={cur === x.id} onClick={() => go(x.id)}>
              <Icon id={x.icon} /> {x.name}
              {x.badge ? <span className="badge ink">{x.badge}</span> : null}
            </button>
          ))}
        </div>
      ) : null}
      {cur === 'squads' ? (
        <>
          <SquadsPanel />
          {under}
        </>
      ) : cur === 'all' ? (
        <AllPanel />
      ) : cur === 'recruit' ? (
        <RecruitPanel />
      ) : (
        <GearPanel />
      )}
    </>
  );
}

type AllFilter = 'all' | 'hurt' | 'idle' | 'garrison';
let shownFilter: AllFilter = 'all';

/** 全员: everyone, grouped by where they are (each squad, on guard, free), with 一键治疗 on top. */
export function AllPanel() {
  const { view, open } = useCtx();
  const gl = useGlossary();
  const [filter, setFilterState] = useState<AllFilter>(shownFilter);
  const setFilter = (f: AllFilter) => {
    shownFilter = f;
    setFilterState(f);
  };
  const hurtIds = new Set(healOrder(view.operatives).map((o) => o.id));
  const keep = (o: OpView) =>
    filter === 'all' ||
    (filter === 'hurt' && (o.health.down || o.health.hp < o.health.max)) ||
    (filter === 'idle' && o.assignment.t === 'idle') ||
    (filter === 'garrison' && o.assignment.t === 'garrison');
  const inSquad = new Set(view.squads.flatMap((q) => q.members));
  const groups: { key: string; title: ReactNode; ops: OpView[] }[] = [
    ...view.squads.map((q, i) => ({
      key: 's' + q.id,
      title: (
        <span className="row" style={{ gap: 6, ['--squad' as string]: SQUAD_HEX[i % SQUAD_HEX.length] }}>
          <RefChip r={q.ref ?? squadRef(view, q.id)} />
          <span className="tiny muted">{q.running ? t('team.all.away') : t('team.all.home')}</span>
        </span>
      ),
      ops: q.members.map((id) => view.operatives.find((o) => o.id === id)).filter((o): o is OpView => !!o),
    })),
    { key: 'g', title: t('team.all.garrison'), ops: view.operatives.filter((o) => !inSquad.has(o.id) && o.assignment.t === 'garrison') },
    { key: 'f', title: t('team.all.fitted'), ops: view.operatives.filter((o) => !inSquad.has(o.id) && o.assignment.t === 'fitted') },
    { key: 'i', title: t('panels.roster.loose'), ops: view.operatives.filter((o) => !inSquad.has(o.id) && o.assignment.t === 'idle') },
  ];
  const counts: Record<AllFilter, number> = {
    all: view.operatives.length,
    hurt: view.operatives.filter((o) => o.health.down || o.health.hp < o.health.max).length,
    idle: view.operatives.filter((o) => o.assignment.t === 'idle').length,
    garrison: view.operatives.filter((o) => o.assignment.t === 'garrison').length,
  };
  return (
    <Section title={t('team.tab.all')} icon="roster" hint={shows(view, 'hire') ? `${view.operatives.length}/${view.roster_cap}` : undefined}>
      <div className="row wrap all-head" style={{ gap: 8 }}>
        <div className="seg" role="group" aria-label={t('team.all.filter')}>
          {(['all', 'hurt', 'idle', 'garrison'] as AllFilter[]).map((f) => (
            <button key={f} aria-pressed={filter === f} onClick={() => setFilter(f)}>
              {t(`team.all.f_${f}`, { n: counts[f] })}
            </button>
          ))}
        </div>
        <span className="grow" />
        <HealAllButton ops={view.operatives} />
      </div>
      {groups.map((g) => {
        const ops = g.ops.filter(keep);
        if (!ops.length) return null;
        return (
          <div key={g.key} className="all-group">
            <div className="all-group-head small">{g.title}</div>
            <div className="list">
              {ops.map((o) => (
                <div key={o.id} className={'list-item all-row' + (o.health.down ? ' down' : '')}>
                  <button className="all-row-art" onClick={() => open({ kind: 'op', op: o.id })} aria-label={t('team.arrange.open', { op: o.ref.name })}>
                    <span className={'op-avatar' + (o.side === 'otherworld' ? ' otherworld' : '')}>
                      <Portrait op={o} size={48} />
                    </span>
                  </button>
                  <span className="grow all-row-main">
                    <span className="row wrap" style={{ gap: 6 }}>
                      <RefChip r={o.ref ?? opRef(view, o.id)} />
                      <RefChip r={o.class_ref ?? cardRef(gl, `class.${o.class}`, view)} />
                    </span>
                    <HpBar o={o} />
                    <span className="tiny muted">
                      <Said text={o.status} segs={o.status_segs} />
                    </span>
                  </span>
                  {hurtIds.has(o.id) ? <HealButton o={o} /> : null}
                </div>
              ))}
            </div>
          </div>
        );
      })}
    </Section>
  );
}

/** 招募: the candidates, the queue, the custom-made ones. 每名候选一行，招募键一直在行右边，
 *  点这一行在原地展开详情（不用进详情页拉到底再招）。 */
export function RecruitPanel() {
  const { view } = useCtx();
  return (
    <>
        {view.candidates ? (
          <Section title={t('panels.candidates.title')} icon="candidate" tone="good" hint={view.queue ? t('panels.candidates.queue', { n: view.queue }) : t('panels.candidates.count', { n: view.candidates.length })}>
            {view.candidates.length === 0 ? (
              <div className="empty">{t('panels.candidates.empty')}</div>
            ) : (
              <div className="list">
                {view.candidates.map((c) => (
                  <CandidateRow key={c.id} c={c} />
                ))}
              </div>
            )}
            {view.districts.some((d) => d.customize?.unlocked) ? (
              <div className="tiny faint" style={{ marginTop: 6 }}>
                {t('panels.candidates.custom_open')}
              </div>
            ) : null}
          </Section>
        ) : null}
        {hasSpecials(view) ? <SpecialsSection /> : null}
    </>
  );
}

type Candidate = NonNullable<View['candidates']>[number];

/** 招募键：候选行和候选页的页头共用。 */
export function HireButton({ c, onHired, small }: { c: Candidate; onHired?: () => void; small?: boolean }) {
  const { view, run, game } = useCtx();
  const dry = useMemo(() => game.dryRun({ cmd: 'hire', candidate: c.id }), [view, game, c.id]);
  return (
    <button
      className={'btn primary' + (small ? ' small' : '')}
      {...softDisabled(!dry?.ok, () => {
        if (run({ cmd: 'hire', candidate: c.id }, t('sheets.candidate.hired', { name: c.op.ref.name }))) onHired?.();
      })}
    >
      {c.cost ? tn('sheets.candidate.hire_cost', { cost: <Cost cost={{ [resWith('currency')]: c.cost }} have={view.resources} /> }) : t('sheets.candidate.hire_free')}
    </button>
  );
}

function CandidateRow({ c }: { c: Candidate }) {
  const { view, run, game } = useCtx();
  const g = useGlossary();
  const routine = useRoutine();
  const [open, setOpen] = useState(false);
  const dry = useMemo(() => (open ? game.dryRun({ cmd: 'hire', candidate: c.id }) : null), [open, view, game, c.id]);
  const o = c.op;
  return (
    <div className={'cand-row' + (open ? ' open' : '')}>
      <div className="list-item">
        <button className="cand-toggle grow" aria-expanded={open} onClick={() => setOpen((x) => !x)}>
          <span className={'op-avatar' + (o.side === 'otherworld' ? ' otherworld' : '')}>
            <Icon id={o.ref.icon ?? ''} size={32} />
          </span>
          <span className="grow stack" style={{ gap: 2, minWidth: 0 }}>
            <span className="row wrap" style={{ gap: 6 }}>
              <b>{o.ref.name}</b>
              <Rarity r={o.rarity} name={o.rarity_name} />
              <RefChip r={o.class_ref ?? cardRef(g, `class.${o.class}`, view)} />
            </span>
            <span className="tiny faint">
              {c.familiar ? <span className="chip tiny warn">{t('panels.candidates.familiar')}</span> : null} <Said text={c.source} />
              <RoutineMarks marks={routine?.candidates.find((x) => x.id === c.id)?.marks} />
            </span>
          </span>
          <Icon id="chevron-right" className="cand-caret" />
        </button>
        <HireButton c={c} small />
      </div>
      {open ? (
        <div className="cand-body stack">
          <OpDetail o={o} />
          <DryRunView dry={dry} />
          <div className="row wrap">
            <HireButton c={c} />
            <button className="btn ghost" onClick={() => run({ cmd: 'dismiss', candidate: c.id }, t('sheets.candidate.dismissed'))}>
              {t('sheets.candidate.dismiss')}
            </button>
          </div>
        </div>
      ) : null}
    </div>
  );
}

// 特殊人物在正式局一直有这一块（教学关里不显示），封存和军械有了才有（docs/design-v2-ui.md 十四）
const hasSpecials = (view: View) => !(view.pace && view.phase === 'active') && view.org.specials.length > 0;
const hasArmory = (view: View) => view.phase === 'active' && !!view.armory?.length;

/** 装备: the storeroom and the workshop, the sealed items and the armory. */
export function GearPanel() {
  const { view, run } = useCtx();
  const g = useGlossary();
  return (
    <>
        {view.inventory ? (
          <Section title={t('panels.inventory.title')} icon="equip" tone="rust" hint={t('panels.inventory.count', { n: view.inventory.length })}>
            {view.inventory.length === 0 ? (
              <div className="empty">{t('panels.inventory.empty')}</div>
            ) : (
              <div className="list">
                {view.inventory.map((it, k) => (
                  <div key={k} className="list-item">
                    <span className="op-avatar">
                      <Icon id={it.ref.icon ?? ''} size={32} />
                    </span>
                    <div className="grow">
                      <RefChip r={it.ref ?? cardRef(g, `equip.${it.id}`, view)} />
                      <div className="small muted">
                        <Said text={it.desc} segs={it.desc_segs} />
                      </div>
                      <TagIO reads={it.reads} writes={it.writes} />
                    </div>
                    <span className="stack" style={{ gap: 4, alignItems: 'flex-end' }}>
                      {view.sealed?.some((x) => x.id === it.id) ? (
                        <span className="small muted">{t('panels.sealed.title')}</span>
                      ) : (
                        <button className="btn small ghost" title={t('panels.inventory.seal_title')} onClick={() => run({ cmd: 'seal', item: it.id, on: true }, t('panels.inventory.sealed', { name: it.ref.name }))}>
                          <Icon id="seal" size={14} /> {t('panels.inventory.seal')}
                        </button>
                      )}
                      {view.crafts?.salvage ? (
                        <button className="btn small ghost" title={t('panels.crafts.dismantle_title')} onClick={() => run({ cmd: 'dismantle', item: it.id }, t('panels.crafts.dismantled', { name: it.ref.name }))}>
                          {t('panels.crafts.dismantle')} <Cost cost={view.crafts.salvage} />
                        </button>
                      ) : null}
                    </span>
                  </div>
                ))}
              </div>
            )}
          </Section>
        ) : null}
        {view.crafts?.recipes.length ? (
          <Section title={<Term id="facility.workshop">{t('panels.crafts.title')}</Term>} icon="fac-workshop" tone="rust">
            <div className="list">
              {view.crafts.recipes.map((r) => (
                <div key={r.item.id} className="list-item">
                  <span className="op-avatar">
                    <Icon id={r.item.ref.icon ?? ''} size={32} />
                  </span>
                  <div className="grow">
                    <RefChip r={r.item.ref ?? cardRef(g, `equip.${r.item.id}`, view)} />
                    <div className="small muted">
                      <Said text={r.item.desc} segs={r.item.desc_segs} />
                    </div>
                    <TagIO reads={r.item.reads} writes={r.item.writes} />
                  </div>
                  <button className="btn small" {...softDisabled(!r.affordable, () => run({ cmd: 'craft', item: r.item.id }, t('panels.crafts.made', { name: r.item.ref.name })))}>
                    {t('panels.crafts.make')} <Cost cost={r.cost} have={view.resources} />
                  </button>
                </div>
              ))}
            </div>
          </Section>
        ) : null}
        {view.sealed ? <SealedSection /> : null}
        {hasArmory(view) ? <ArmoryPanel /> : null}
    </>
  );
}

/** 概况页（桌面右栏，docs/design-v2-ui.md 十四）：每队一行，名字、在做什么、全队血量。 */
export function SquadBriefs() {
  const { view, now } = useCtx();
  const rows = view.squads
    .map((s, i) => {
      const members = s.members.map((id) => view.operatives.find((o) => o.id === id)).filter(Boolean) as OpView[];
      if (!members.length) return null;
      const hp = members.reduce((x, m) => x + (m.health.down ? 0 : m.health.hp), 0);
      const max = members.reduce((x, m) => x + m.health.max, 0);
      const pct = (hp * 100) / Math.max(1, max);
      return (
        <div key={s.id} className="list-item squad-brief" style={{ ['--squad' as string]: SQUAD_HEX[i % SQUAD_HEX.length] }}>
          <RefChip r={s.ref ?? squadRef(view, s.id)} />
          <span className="grow small muted squad-brief-status">{squadStatus(view, now, s, members)}</span>
          <span className="squad-brief-hp">
            <Bar value={hp} max={max} tone={pct < 30 ? 'bad' : pct < 60 ? 'warn' : 'good'} />
          </span>
        </div>
      );
    })
    .filter(Boolean);
  return rows.length ? <div className="list squad-briefs">{rows}</div> : null;
}
