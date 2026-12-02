// 队伍: the formation (编队), the pick page (选人) and the roster outside the squads.
// The operative's own page (队员详情) is OpSheet in Sheets.tsx.
import { useMemo, useState, type ReactNode } from 'react';
import { t } from '../i18n';
import { Icon } from '../icons';
import type { OpView, RoutineSource, SquadView, Tag } from '../types';
import { resIcon, resIndex, resKeys, resName, resWith } from '../resources';
import { Bar, Cost, fmtIn, OUTCOME_NAMES, Page, Section, shows, SQUAD_HEX, TagChip, TagIO, useCtx } from './common';
import { HealButton, HpBar, OpRow } from './Panels';
import { RoutineMarks, useRoutine } from './Routine';
import { DiagnosisLine, PassedLine, ReactionChip, Term, useGlossary } from './Term';
import { canRecall, loopRoute, startPlan } from './Plan';

/** The squad shown on the formation page; kept across page visits (the panel unmounts under a page). */
let shownSquad: number | null = null;

/** Members per squad (`balance.json` squad_size). */
export function squadSize(game: { balance: { squad_size: number } }): number {
  return game.balance.squad_size;
}

/** The lineup a change starts from: the one held for when the squad is back (回来后生效), else
 *  the one it has. A squad out on a trip takes `set_squad` as held until it is back. */
export function lineupOf(s: SquadView): number[] {
  return s.pending ?? s.members;
}

/** The toast after a lineup change: a squad out says it waits until it is back. */
export function lineupNote(s: SquadView, done: string): string {
  return s.running ? t('team.later.note', { what: done }) : done;
}

/** The squad (other than `squad`) that `op` is out with: they cannot be moved until it is back. */
export function awayWith(squads: SquadView[], op: number, squad?: number): SquadView | undefined {
  return squads.find((x) => x.id !== squad && x.running && x.members.includes(op));
}

/** The class icon from the content table (classes are [id, name, icon]). */
function classIcon(classes: [string, string, string][], id: string): string | undefined {
  return classes.find((c) => c[0] === id)?.[2];
}

// ---------------------------------------------------------------------------
// 编队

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

/** One squad's tab: its colour, name, head count, and a mark when it is out or stopped. */
function SquadTab({ s, color, on, onClick }: { s: SquadView; color: string; on: boolean; onClick: () => void }) {
  const { game } = useCtx();
  return (
    <button className="squad-tab" role="tab" aria-selected={on} onClick={onClick} style={{ ['--squad' as string]: color }}>
      <b className="ellipsis">{s.name}</b>
      <span className="num">
        {s.members.length}/{squadSize(game)}
      </span>
      {s.last?.stopped ? <Icon id="warn" size={16} className="warn" /> : s.running ? <Icon id="route" size={16} /> : null}
    </button>
  );
}

/** Steps of the 用药线 controls: a tenth of max HP, and that many units of medicine. */
const MED_STEP = 10;

/** The squads' medicine: the stock, and the one global 用药线 (on/off, the line, the reserve). */
function MedHead() {
  const { view, run } = useCtx();
  const med = resWith('healing');
  const have = view.resources[med] ?? 0;
  const m = view.med_line;
  if (!have && !view.income[resIndex(med)] && !shows(view, 'medicine') && !m) return null;
  const set = (on: boolean, below_pct: number, reserve: number) => run({ cmd: 'set_med_line', on, below_pct, reserve }, t('panels.med_line.saved'));
  return (
    <span className="med-head">
      <span className="res-item med-stock" title={resName(med)}>
        <Icon id={resIcon(med)} size={16} />
        <span className="num">{have}</span>
      </span>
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
            <span>{t('squads.med.reserve', { n: m.reserve })}</span>
            <button aria-label={t('panels.med_line.more')} title={t('panels.med_line.more')} onClick={() => set(m.on, m.below_pct, m.reserve + MED_STEP)}>
              <Icon id="plus" size={16} />
            </button>
          </span>
          {m.short ? <span className="chip bad">{t('squads.med.short')}</span> : null}
        </span>
      ) : null}
    </span>
  );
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
  const label = (r: number[]) => r.map((i) => view.tiles[i]!.label).join(' → ');
  // What comes after the trip under way: a one-off queued behind it, and the standing route.
  const after = trip
    ? (s.queued?.length ? t('panels.squad.queued', { tile: view.tiles[s.queued[s.queued.length - 1]!]!.label }) : '') + (trip.once && loop.length ? t('panels.squad.then_loop') : '')
    : '';
  const status = !members.length
    ? t('panels.squad.no_members')
    : s.force
      ? t('panels.squad.force_next')
      : trip
      ? trip.end - now <= 0
        ? t('panels.squad.arriving')
        : t(trip.once ? 'panels.squad.on_dispatch' : 'panels.squad.on_route', { left: fmtIn(trip.end - now) }) +
          (trip.results.length ? t('panels.squad.heading', { tiles: trip.results.map((r) => r.label).join(t('panels.sep.list')) }) : '') +
          (trip.deploy_secs ? t('panels.squad.deploying', { time: fmtIn(trip.deploy_secs) }) : '') +
          after
      : s.wait
        ? t('panels.squad.wait', { why: s.wait.text })
        : members.every((m) => m.health.down)
        ? t('panels.squad.all_down')
        : s.route.length
          ? t('panels.squad.ready')
          : s.parked?.length
            ? t('panels.squad.parked')
            : routes
            ? t('panels.squad.no_route')
            : t('panels.squad.idle_dispatch');
  const hurt = members.filter((m) => m.health.heal && !m.health.away && (m.health.down || m.health.hp < m.health.max));
  return (
    <div className="squad-card" style={{ ['--squad' as string]: color }}>
      <div className="squad-head">
        <h3>{s.name}</h3>
        <div className="squad-acts">
          {sortie ? (
            <button className="btn small" onClick={() => startPlan(setPlan, s)} disabled={!members.length}>
              <Icon id="route" size={16} /> {t('panels.squad.plan')}
            </button>
          ) : null}
          {sortie && canRecall(s) ? (
            <button className="btn small" onClick={() => run({ cmd: 'recall', squad: s.id }, t('panels.squad.recalled', { squad: s.name }))}>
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
        <Formation s={s} members={members} canAdd={edit && lineupOf(s).length < size} />
        <div className="squad-info">
          <SquadTags s={s} members={members} />
          {hurt.length ? (
            <div className="squad-heal">
              {hurt.map((m) => (
                <span key={m.id} className="row" style={{ gap: 6 }}>
                  <b className="small ellipsis">{m.name}</b>
                  <HealButton o={m} />
                </span>
              ))}
            </div>
          ) : null}
        </div>
      </div>
      {/* 行程: the standing route, what this trip (or the last) passed and how the last one went;
          folded, so the card shows the board and its plates first */}
      {loop.length || trip || s.last ? (
        <details className="squad-trip">
          <summary>
            <Icon id="route" size={16} />
            {t('panels.squad.trip')}
          </summary>
          <div className="stack" style={{ gap: 6 }}>
            {trip ? <Bar value={now - trip.start} max={trip.end - trip.start} /> : null}
            {loop.length ? <div className="small faint">{t('panels.squad.route_list', { tiles: label(loop) })}</div> : null}
            {trip ? <PassedLine passed={trip.passed} label={t('panels.squad.passed_now')} /> : <PassedLine passed={s.last?.passed} label={t('panels.squad.passed_last')} />}
            {s.last ? (
              <div className={'small ' + (s.last.outcome === 'victory' ? 'good' : 'bad')}>
                {s.last.results.length
                  ? t('panels.squad.last_results', { outcome: OUTCOME_NAMES[s.last.outcome], results: s.last.results.map((r) => r.label).join(t('panels.sep.list')) })
                  : t('panels.squad.last_patrol', { outcome: OUTCOME_NAMES[s.last.outcome] })}
                {s.last.forced ? t('panels.squad.forced') : null}
                {s.last.healed_at?.length ? t('panels.squad.healed_at', { tiles: s.last.healed_at.map((i) => view.tiles[i]!.label).join(t('panels.sep.list')) }) : null}
                {resKeys().filter((k) => (s.last!.loot[k] ?? 0) > 0).map((k) => (
                  <span key={k} className="res-item loot">
                    <Icon id={resIcon(k)} size={16} />
                    <span className="num">+{s.last!.loot[k]}</span>
                  </span>
                ))}
              </div>
            ) : null}
          </div>
        </details>
      ) : null}
      <DiagnosisLine d={s.last?.diagnosis} />
      {stop ? (
        <div className="row wrap small warn stop-line" style={{ gap: 6 }}>
          <span className="grow">{t(stop.low_hp ? 'panels.squad.stopped_hp' : 'panels.squad.stopped', { tile: stop.label, outcome: stop.outcome ? OUTCOME_NAMES[stop.outcome] : '' })}</span>
          {stop.report !== null ? (
            <button className="btn small ghost" onClick={() => open({ kind: 'report', title: `${s.name} · ${stop.label}`, load: () => game.report(stop.report!) })}>
              {t('panels.squad.why')}
            </button>
          ) : null}
          {!s.force && routes && s.route.length ? (
            <button className="btn small" onClick={() => run({ cmd: 'assault', squad: s.id }, t('panels.squad.assault_done', { squad: s.name, tile: stop.label }))}>
              {t('panels.squad.assault')}
            </button>
          ) : null}
        </div>
      ) : null}
    </div>
  );
}

/**
 * 回来后生效 (a squad out on a trip): one small line, who steps in (+) and who steps out (−) when
 * it is back, and 撤销 (the lineup it has now, set again).
 */
export function PendingLine({ s }: { s: SquadView }) {
  const { view, run } = useCtx();
  if (!s.pending) return null;
  const name = (id: number) => view.operatives.find((o) => o.id === id)?.name ?? '';
  const joins = s.pending.filter((m) => !s.members.includes(m));
  const leaves = s.members.filter((m) => !s.pending!.includes(m));
  return (
    <div className="row wrap squad-pending" style={{ gap: 4 }}>
      <span className="chip warn">{t('team.later.title')}</span>
      {joins.map((m) => (
        <span key={'in' + m} className="chip good">
          {t('team.later.in', { name: name(m) })}
        </span>
      ))}
      {leaves.map((m) => (
        <span key={'out' + m} className="chip bad">
          {t('team.later.out', { name: name(m) })}
        </span>
      ))}
      <button className="btn small ghost" onClick={() => run({ cmd: 'set_squad', squad: s.id, members: s.members }, t('team.later.undone', { squad: s.name }))}>
        {t('team.later.undo')}
      </button>
    </div>
  );
}

/**
 * 阵盘 (docs/design-v2-ui.md §七 7): two rows of three stone niches, the front row nearest the
 * dashed line that says where the enemy stands. Who stands in which row is their class's (the
 * engine's `front`); a niche holds the 48px bust at one pixel per pixel, the name under it and a
 * thin health line. A tap on someone opens their page (换人 is there); a tap on an empty niche
 * opens 选人 while the squad has room, otherwise the niche is only a faded one.
 */
function Formation({ s, members, canAdd }: { s: SquadView; members: OpView[]; canAdd: boolean }) {
  const { open } = useCtx();
  const rows = [members.filter((m) => m.front), members.filter((m) => !m.front)];
  const cols = Math.max(3, ...rows.map((r) => r.length));
  return (
    <div className="formation-board" role="group" aria-label={t('team.formation.title')}>
      <div className="foe-side">{t('team.formation.foe')}</div>
      {rows.map((row, r) => (
        <div key={r} className="niche-row" style={{ gridTemplateColumns: `auto repeat(${cols}, minmax(0, 1fr))` }}>
          <span className="niche-row-name">{t(r ? 'row.back' : 'row.front')}</span>
          {Array.from({ length: cols }, (_, k) => {
            const m = row[k];
            if (!m)
              return (
                <button key={'e' + k} className="niche empty" disabled={!canAdd} onClick={() => open({ kind: 'pick', squad: s.id })} aria-label={t('team.slot.add')} title={canAdd ? t('team.slot.add') : undefined}>
                  <span className="niche-art">{canAdd ? <Icon id="plus" size={16} /> : null}</span>
                </button>
              );
            const h = m.health;
            const pct = h.down ? 0 : Math.round((h.hp * 100) / Math.max(1, h.max));
            return (
              <button key={m.id} className={`niche filled rar-${m.rarity}` + (h.down ? ' down' : '')} onClick={() => open({ kind: 'op', op: m.id })} title={m.status}>
                <span className={'niche-art' + (m.side === 'otherworld' ? ' otherworld' : '')}>
                  <Icon id={m.icon} size={48} />
                </span>
                <span className="niche-name ellipsis">{m.name}</span>
                <span className={'niche-hp ' + (h.down || pct < 30 ? 'bad' : pct < 60 ? 'warn' : 'good')} aria-hidden>
                  <i style={{ width: `${pct}%` }} />
                </span>
              </button>
            );
          })}
        </div>
      ))}
    </div>
  );
}

/**
 * 小队的携带 / 触发 (docs/design-v2-ui.md §八“后来定的”4): two sets of plates and nothing else.
 * 携带: the tags the squad has on itself — what its members, their gear and the doctrines held put
 * on our side, and what they carry into the next fight. 触发: the tags it can put on an enemy, then
 * the reactions it can set off (both halves there: the engine's 本局套路 `formed` for this squad).
 * Which of a source's tags go on the enemy is the engine's call (`routine` givers are the ones
 * that land on a foe); the rest of what a member or doctrine puts on is taken as carried.
 */
function SquadTags({ s, members }: { s: SquadView; members: OpView[] }) {
  const { game, view } = useCtx();
  const g = useGlossary();
  const routine = useMemo(() => game.routine(), [game, view.revision]); // eslint-disable-line react-hooks/exhaustive-deps
  const order = (a: Tag, b: Tag) => game.content.tags.findIndex((d) => d.id === a) - game.content.tags.findIndex((d) => d.id === b);
  // Who puts which tag on a foe, as the engine works it out (mech/routine `foe_tags`): the
  // routines formed now carry it per source; every reaction card's 现有已知联动 lists it per
  // person or doctrine (one line each, in the engine's own words) for the rows not formed.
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
    const mine = t('view.routine.src.squad', { who: m.name, thing: '' });
    take(m.writes, onFoe((src) => src.at === 'squad' && src.who === m.name, (l) => l.startsWith(mine)));
  }
  for (const d of view.research?.held ?? []) {
    take(g.carries[`doctrine.${d.id}`]?.writes ?? [], onFoe((src) => src.at === 'held' && src.id === d.id, (l) => l.startsWith(heldLine) && l.includes(d.name)));
  }
  for (const m of members) for (const c of m.health.carried ?? []) carry.set(c.id, (carry.get(c.id) ?? 0) + c.n);
  const reactions = routine.formed.filter((e) => e.squads.includes(s.name));
  // 第二段反应: a row research added, its doctrine held, reading the cards this squad's own
  // reactions leave. One that reads one card wants that card; one that reads several (叠浪: a card
  // already there, then another reaction) wants two different ones.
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
          {reactions.map((e) => {
            const term = g.terms.find((x) => x.id === `reaction.${e.id}`);
            const known = e.seen || !!term?.row?.known;
            return <ReactionChip key={e.id} term={term?.id} name={known ? (term?.name ?? e.name) : e.name} known={known} />;
          })}
          {seconds.map((r) => (
            <ReactionChip key={r.id} term={r.term} name={r.name} known={r.known} second />
          ))}
          {!trigger.size && !reactions.length ? none : null}
        </span>
      </div>
    </div>
  );
}

// ---------------------------------------------------------------------------
// Operative card: the pick grid and the roster use it.

export function OpCard({
  o,
  onClick,
  mark,
  selected,
  disabled,
}: {
  o: OpView;
  onClick: () => void;
  /** A corner label: which squad they are in, guarding, … */
  mark?: ReactNode;
  selected?: boolean;
  disabled?: boolean;
}) {
  const { game } = useCtx();
  const ci = classIcon(game.content.classes, o.class);
  return (
    <div className={`op-card rar-${o.rarity}` + (selected ? ' selected' : '') + (o.health.down ? ' down' : '')}>
      <button className="op-card-main" onClick={onClick} disabled={disabled} aria-pressed={selected} title={o.status}>
        <span className={'op-card-art' + (o.side === 'otherworld' ? ' otherworld' : '')}>
          <Icon id={o.icon} size={48} />
          {ci && ci !== o.icon ? (
            <span className="op-card-class" title={o.class_name}>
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
        <b className="op-card-name ellipsis">{o.name}</b>
        <span className="op-card-class-name ellipsis">{o.class_name}</span>
        <HpBar o={o} />
        {o.writes.length || o.health.carried?.length ? (
          <span className="op-card-tags">
            {o.writes.map((w) => (
              <TagChip key={'w' + w} tag={w} />
            ))}
            {o.health.carried?.map((c) => (
              <TagChip key={'c' + c.id} tag={c.id} n={c.n} />
            ))}
          </span>
        ) : null}
      </button>
    </div>
  );
}

// ---------------------------------------------------------------------------
// 选人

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
  const classes = [...new Map(view.operatives.map((o) => [o.class, o.class_name])).entries()];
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
      if (run({ cmd: 'set_squad', squad, members: base.map((m) => (m === out.id ? o.id : m)) }, lineupNote(s, t('team.pick.replaced', { op: o.name, out: out.name, squad: s.name }))))
        popTo(0);
      return;
    }
    if (inIt) run({ cmd: 'set_squad', squad, members: base.filter((m) => m !== o.id) }, lineupNote(s, t('sheets.assign.left', { op: o.name, squad: s.name })));
    else run({ cmd: 'set_squad', squad, members: [...base, o.id] }, lineupNote(s, t('sheets.assign.joined', { op: o.name, squad: s.name })));
  };
  const color = SQUAD_HEX[si % SQUAD_HEX.length]!;
  return (
    <Page
      title={t('team.pick.title', { squad: s.name })}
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
          {out ? t('team.pick.hint_replace', { name: out.name, squad: s.name }) : t('team.pick.hint_add', { squad: s.name, n: base.length, size })}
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
            <span className="chip warn">{t('team.pick.away', { squad: away.name })}</span>
          ) : inIt ? (
            <span className="chip solid" style={{ background: color }}>
              {out && o.id === out.id ? t('team.pick.out') : t('team.pick.in')}
            </span>
          ) : other >= 0 ? (
            <span className="chip" style={{ color: SQUAD_HEX[other % SQUAD_HEX.length] }}>
              {view.squads[other]!.name}
            </span>
          ) : a.t === 'garrison' ? (
            <span className="chip">
              <Icon id="garrison" size={16} />
              {t('team.pick.garrison')}
            </span>
          ) : null;
          const blocked = !!away || (out ? inIt && o.id !== out.id : !inIt && full);
          return <OpCard key={o.id} o={o} onClick={() => tap(o)} mark={mark} selected={inIt} disabled={blocked} />;
        })}
      </div>
      {!out && full ? <div className="small faint">{t('team.pick.full_hint', { squad: s.name })}</div> : null}
    </Page>
  );
}

// ---------------------------------------------------------------------------
// Outside the squads: who is left over, the candidates, the item store.

export function RosterPanel() {
  const { view, open, run } = useCtx();
  const routine = useRoutine();
  // Squad members are already on their squad's cards just above (tap one for the detail page):
  // this grid is only who is left without a squad.
  const inSquad = new Set(view.squads.flatMap((s) => s.members));
  const loose = view.operatives.filter((o) => !inSquad.has(o.id));
  const roster = !loose.length && !shows(view, 'hire') ? null : (
    <Section title={t('panels.roster.loose')} icon="roster" hint={shows(view, 'hire') ? `${view.operatives.length}/${view.roster_cap}` : undefined}>
      {loose.length === 0 ? <div className="empty">{t('panels.roster.loose_none')}</div> : null}
      <div className="op-grid">
        {loose.map((o) => (
          <OpCard
            key={o.id}
            o={o}
            onClick={() => open({ kind: 'op', op: o.id })}
            mark={
              o.assignment.t === 'garrison' ? (
                <span className="chip">
                  <Icon id="garrison" size={16} />
                  {t('team.pick.garrison')}
                </span>
              ) : null
            }
          />
        ))}
      </div>
    </Section>
  );
  return (
    <div className="split">
      <div className="col">{roster}</div>
      <div className="col">
        {view.candidates ? (
          <Section title={t('panels.candidates.title')} icon="candidate" tone="good" hint={view.queue ? t('panels.candidates.queue', { n: view.queue }) : t('panels.candidates.count', { n: view.candidates.length })}>
            {view.candidates.length === 0 ? (
              <div className="empty">{t('panels.candidates.empty')}</div>
            ) : (
              <div className="list">
                {view.candidates.map((c) => (
                  <OpRow
                    key={c.id}
                    o={c.op}
                    onClick={() => open({ kind: 'candidate', candidate: c.id })}
                    right={
                      <span className="tiny faint">
                        {c.familiar ? <span className="chip tiny warn">{t('panels.candidates.familiar')}</span> : null} {c.source}
                        <RoutineMarks marks={routine?.candidates.find((x) => x.id === c.id)?.marks} />
                      </span>
                    }
                  />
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
        {view.inventory ? (
          <Section title={t('panels.inventory.title')} icon="equip" tone="rust" hint={t('panels.inventory.count', { n: view.inventory.length })}>
            {view.inventory.length === 0 ? (
              <div className="empty">{t('panels.inventory.empty')}</div>
            ) : (
              <div className="list">
                {view.inventory.map((it, k) => (
                  <div key={k} className="list-item">
                    <span className="op-avatar">
                      <Icon id={it.icon} size={32} />
                    </span>
                    <div className="grow">
                      <b>{it.name}</b>
                      <div className="small muted">{it.desc}</div>
                      <TagIO reads={it.reads} writes={it.writes} />
                    </div>
                    <span className="stack" style={{ gap: 4, alignItems: 'flex-end' }}>
                      {view.sealed?.some((x) => x.id === it.id) ? (
                        <span className="small muted">{t('panels.sealed.title')}</span>
                      ) : (
                        <button className="btn small ghost" title={t('panels.inventory.seal_title')} onClick={() => run({ cmd: 'seal', item: it.id, on: true }, t('panels.inventory.sealed', { name: it.name }))}>
                          <Icon id="seal" size={14} /> {t('panels.inventory.seal')}
                        </button>
                      )}
                      {view.crafts?.salvage ? (
                        <button className="btn small ghost" title={t('panels.crafts.dismantle_title')} onClick={() => run({ cmd: 'dismantle', item: it.id }, t('panels.crafts.dismantled', { name: it.name }))}>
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
          <Section title={t('panels.crafts.title')} icon="fac-workshop" tone="rust">
            <div className="list">
              {view.crafts.recipes.map((r) => (
                <div key={r.item.id} className="list-item">
                  <span className="op-avatar">
                    <Icon id={r.item.icon} size={32} />
                  </span>
                  <div className="grow">
                    <b>{r.item.name}</b>
                    <div className="small muted">{r.item.desc}</div>
                    <TagIO reads={r.item.reads} writes={r.item.writes} />
                  </div>
                  <button className="btn small" disabled={!r.affordable} onClick={() => run({ cmd: 'craft', item: r.item.id }, t('panels.crafts.made', { name: r.item.name }))}>
                    {t('panels.crafts.make')} <Cost cost={r.cost} have={view.resources} />
                  </button>
                </div>
              ))}
            </div>
          </Section>
        ) : null}
      </div>
    </div>
  );
}
