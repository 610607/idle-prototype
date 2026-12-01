// The play screen's shell, phone first: the map fills the screen; floating pills on top carry the
// stocks, the current goal (a ring) and a menu; at the bottom sit one line for what the squads are
// doing, one line for what to do next, the action bar (the selected tile's one main action) and a
// small tab pill that shows a peek on a long press. Everything shows one line and opens in place.
import { useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { t } from '../i18n';
import { Icon } from '../icons';
import type { PendingView, View } from '../types';
import { adjacent } from '../board';
import { resKeys, resName, resIcon, resWith } from '../resources';
import { Cost, fmtClock, fmtElapsed, fmtIn, fmtIncome, fmtRate, OUTCOME_NAMES, shows, SQUAD_HEX, useCtx, type WorkTab } from './common';
import { Gauge } from './Fx';
import { setFloatsOn, useFloatsOn } from './Floats';
import { HpBar, LogLine, NOW_ORDER, PENDING_ICON } from './Panels';
import { TilePanel, TileTagsBrief } from './TileSheet';

export type NavId = 'map' | WorkTab;

/** Stocks, the goal ring and the menu, floating over the top of the map. */
export function Pills({ onGoal }: { onGoal: () => void }) {
  const { view, now, game, restart } = useCtx();
  const [menu, setMenu] = useState(false);
  const floats = useFloatsOn();
  const sparse = !!view.locked?.length;
  const land = view.tiles.filter((x) => x.owned).length;
  const goal = view.next?.[0];
  const pct = goal ? Math.min(1, goal.have / Math.max(1, goal.need)) : 0;
  const R = 15;
  const C = 2 * Math.PI * R;
  return (
    <div className="pills">
      <div className="pill res-pill">
        <Gauge value={land} res="land" className="res-item land" title={t('app.res.land')}>
          <Icon id="garrison" />
          <span className="num">{land}</span>
        </Gauge>
        {resKeys().map((k, i) => {
          const cap = game.balance.storage_cap[k] ?? 0;
          const have = view.resources[k] ?? 0;
          if (sparse && k !== resWith('currency') && !have && !view.income[i]) return null;
          const full = have >= cap;
          return (
            <Gauge key={k} value={have} res={k} className={'res-item' + (full ? ' bad' : '')} title={full ? t('app.res.full', { name: resName(k), cap }) : resName(k)}>
              <Icon id={resIcon(k)} />
              <span className="num">{have}</span>
              {view.income[i] ? <span className="rate">{fmtIncome(view, view.income[i]!)}</span> : null}
            </Gauge>
          );
        })}
        {view.power ? (
          <span className={'res-item ' + (view.power[0] < view.power[1] ? 'bad' : '')} title={t('app.res.power')}>
            <Icon id="power" />
            <span className="num">
              {view.power[0]}/{view.power[1]}
            </span>
          </span>
        ) : null}
      </div>
      <IdlePill />
      {goal ? (
        <button className="pill round goal-ring" onClick={onGoal} title={t('now.goal', { name: goal.name, cond: goal.cond })} aria-label={t('now.goal', { name: goal.name, cond: goal.cond })}>
          <svg viewBox="0 0 40 40" width="40" height="40" aria-hidden>
            <circle cx="20" cy="20" r={R} className="ring-bg" />
            <circle cx="20" cy="20" r={R} className="ring-fg" strokeDasharray={`${C * pct} ${C}`} transform="rotate(-90 20 20)" />
          </svg>
          <span className="num">
            {goal.have}/{goal.need}
          </span>
        </button>
      ) : null}
      <button className="pill round" onClick={() => setMenu((m) => !m)} aria-expanded={menu} aria-label={t('shell.menu')} title={t('shell.menu')}>
        <span className="dots" aria-hidden>
          <i />
          <i />
          <i />
        </span>
      </button>
      {menu ? (
        <>
          <div className="scrim clear" onClick={() => setMenu(false)} />
          <div className="menu-pop">
            <div className="row" style={{ gap: 8 }}>
              <span className="muted small grow">
                {view.pace ? t('app.map_tutorial') : t('app.cycle', { n: view.cycle })}
                {view.modifier ? ` · ${view.modifier[1]}` : ''}
              </span>
              <span className="row num" title={view.pace ? t('app.elapsed') : undefined} style={{ gap: 4 }}>
                <Icon id="clock" />
                {view.pace ? fmtElapsed(now - view.started_at) : fmtClock(now)}
              </span>
            </div>
            {game.offset ? <span className="chip warn">{t('app.fast_forward', { h: Math.round(game.offset / 3600) })}</span> : null}
            {view.pace ? <LogLine /> : null}
            <label className="switch small">
              <input type="checkbox" checked={floats} onChange={(e) => setFloatsOn(e.target.checked)} />
              {t('shell.menu.rx_floats')}
            </label>
            <button
              className="btn small"
              onClick={() => {
                setMenu(false);
                restart();
              }}
              title={t('app.restart.hint')}
            >
              {t('app.restart.button')}
            </button>
          </div>
        </>
      ) : null}
    </div>
  );
}

/** 挂机信息 (docs/design-v2-ui.md §2): a pill that drops a panel under the top bar with what happened
 *  while away, what each squad is doing, the gains taken with one tap right there, and the log. It
 *  lights up while something waits to be taken. A formal run only (the tutorial is played seated). */
function IdlePill() {
  const { view, now, away, clearAway, run, open: openSheet, goTab, game } = useCtx();
  const [open, setOpen] = useState(false);
  // Hire previews, once per view: the button is off when the roster is full or scrap is short.
  const hire = useMemo(
    () => new Map((view.candidates ?? []).map((c) => [c.id, game.dryRun({ cmd: 'hire', candidate: c.id }).ok])),
    [game, view.candidates, view.revision], // eslint-disable-line react-hooks/exhaustive-deps
  );
  if (view.pace) return null;
  const close = () => {
    setOpen(false);
    clearAway();
  };
  const r = view.research;
  const offers = r?.offers ?? [];
  // Ready to draw: the engine lists it only while the pool still has something to give.
  const draw = !!r && !offers.length && view.pending.some((p) => p.kind === 'research');
  const cands = view.candidates ?? [];
  const tasks = view.tasks?.open.filter((x) => x.done) ?? [];
  const depts = view.departments.filter((d) => !d.founded && d.ready);
  // What the badge counts: everything here that one tap takes, and the summary of an absence until
  // the panel has shown it.
  const n = (offers.length || draw ? 1 : 0) + cands.filter((c) => hire.get(c.id)).length + tasks.length + depts.filter((d) => d.can_found).length + (away && !open ? 1 : 0);
  const any = offers.length || draw || cands.length || tasks.length || depts.length;
  const squads = view.squads.filter((s) => s.members.length);
  const label = n ? t('shell.idle.pill_has', { n }) : t('shell.idle.title');
  return (
    <>
      <button className={'pill idle-pill' + (n ? ' has' : '')} onClick={() => (open ? close() : setOpen(true))} aria-expanded={open} aria-label={label} title={label}>
        {n ? <Icon id="clock" size={16} /> : <span className="idle-dot" aria-hidden />}
        <span className="idle-word">{t('shell.idle.pill')}</span>
        {n ? <span className="num">{t('shell.idle.pill_n', { n })}</span> : null}
        <Icon id="chevron-right" size={12} className={'idle-caret' + (open ? ' open' : '')} />
      </button>
      {open ? (
        <>
          <div className="scrim clear" onClick={close} />
          <div className="menu-pop idle-pop" role="dialog" aria-label={t('shell.idle.title')}>
            {away ? (
              <div className="away-card stack" style={{ gap: 4 }}>
                <b className="small">{t('shell.idle.away', { t: fmtIn(away.secs) })}</b>
                <div className="row wrap small" style={{ gap: 8 }}>
                  {away.res.map((x) => (
                    <span key={x.key} className={'row num ' + (x.n > 0 ? 'good' : 'bad')} style={{ gap: 2 }} title={resName(x.key)}>
                      <Icon id={resIcon(x.key)} size={14} />
                      {t(x.n > 0 ? 'shell.idle.gain' : 'shell.idle.loss', { n: Math.abs(x.n) })}
                    </span>
                  ))}
                  {away.tiles ? <span className={away.tiles > 0 ? 'good' : 'bad'}>{t(away.tiles > 0 ? 'shell.idle.tiles_up' : 'shell.idle.tiles_down', { n: Math.abs(away.tiles) })}</span> : null}
                  {away.events ? <span className="muted">{t('shell.idle.events', { n: away.events })}</span> : null}
                  {!away.res.length && !away.tiles && !away.events ? <span className="muted">{t('shell.idle.away_quiet')}</span> : null}
                </div>
              </div>
            ) : null}
            {squads.length ? (
              <div className="stack small" style={{ gap: 6 }}>
                <span className="faint tiny">{t('shell.idle.squads')}</span>
                {squads.map((s) => {
                  const i = view.squads.indexOf(s);
                  const trip = s.running;
                  const mode = s.wait
                    ? t('shell.idle.wait', { why: s.wait.text })
                    : s.once && !trip
                      ? t('shell.idle.once', { tile: view.tiles[s.route[s.route.length - 1]!]!.label })
                      : s.parked?.length
                        ? t('shell.idle.parked')
                        : s.route.length
                          ? t('shell.idle.route', { n: s.route.length })
                          : t('shell.idle.standby');
                  // 每小时净产出 of the standing route, from the engine's laps run ahead (x100).
                  const net = s.net_per_hour;
                  const rates = net ? resKeys().map((k, j) => ({ k, v: net[j] ?? 0 })).filter((x) => x.v !== 0) : [];
                  return (
                    <div key={s.id} className="stack" style={{ gap: 0 }}>
                      <div className="row" style={{ gap: 6 }}>
                        <b style={{ color: SQUAD_HEX[i % SQUAD_HEX.length] }}>{s.name}</b>
                        <span className="grow ellipsis">{mode}</span>
                        <span className="muted num">{trip ? (trip.end - now <= 0 ? t('shell.act.back') : fmtIn(trip.end - now)) : ''}</span>
                      </div>
                      {rates.length ? (
                        <div className="row wrap tiny muted" style={{ gap: 8 }} title={t('shell.idle.rate_hint')}>
                          <span>{t('shell.idle.rate')}</span>
                          {rates.map((x) => (
                            <span key={x.k} className="row num" style={{ gap: 2 }} title={resName(x.k)}>
                              <Icon id={resIcon(x.k)} size={12} />
                              {fmtRate(x.v)}
                            </span>
                          ))}
                          {s.med_laps_left !== undefined ? <span className="warn">{t('shell.idle.med_short', { n: s.med_laps_left })}</span> : null}
                        </div>
                      ) : s.med_laps_left !== undefined ? (
                        <div className="tiny warn">{t('shell.idle.med_short', { n: s.med_laps_left })}</div>
                      ) : null}
                    </div>
                  );
                })}
              </div>
            ) : null}
            {any ? (
              <div className="stack" style={{ gap: 6 }}>
                <span className="faint tiny">{t('shell.idle.collect')}</span>
                {offers.length ? (
                  <div className="collect-group">
                    <div className="row small" style={{ gap: 6 }}>
                      <Icon id="trait-book" size={16} />
                      <span className="grow">{t('shell.idle.research_pick')}</span>
                      <button className="link-btn" onClick={() => goTab('research')}>
                        {t('shell.idle.details')}
                      </button>
                    </div>
                    {offers.map((d) => (
                      <button key={d.id} className="todo offer" title={d.desc} onClick={() => run({ cmd: 'pick_doctrine', doctrine: d.id }, t('research.draw.picked', { name: d.name }))}>
                        <Icon id={d.icon} size={16} />
                        <span className="grow stack" style={{ gap: 0, minWidth: 0 }}>
                          <span className="ellipsis">{d.name}</span>
                          <span className="offer-desc">{d.desc}</span>
                        </span>
                        <span className="chip tiny">{RARITY[d.rarity] ?? ''}</span>
                      </button>
                    ))}
                  </div>
                ) : draw && r ? (
                  <button className="todo go" disabled={!r.affordable} onClick={() => run({ cmd: 'research' })}>
                    <Icon id="trait-book" size={16} />
                    <span className="ellipsis grow">{t('shell.idle.research_draw')}</span>
                    <Cost cost={{ [resWith('research')]: r.cost }} have={view.resources} />
                  </button>
                ) : null}
                {cands.map((c) => (
                  <div key={'c' + c.id} className="collect-row">
                    <button className="todo" onClick={() => openSheet({ kind: 'candidate', candidate: c.id }, true)} title={t('shell.idle.candidate_open')}>
                      <Icon id={c.op.icon} size={16} />
                      <span className="ellipsis grow">{t('shell.idle.candidate', { name: c.op.name, class: c.op.class_name })}</span>
                    </button>
                    <button className="todo go flex-none" disabled={!hire.get(c.id)} onClick={() => run({ cmd: 'hire', candidate: c.id }, t('sheets.candidate.hired', { name: c.op.name }))}>
                      {c.cost ? t('shell.idle.hire_cost', { cost: c.cost }) : t('shell.idle.hire_free')}
                    </button>
                  </div>
                ))}
                {tasks.map((x) => (
                  <button key={'t' + x.id} className="todo go" onClick={() => run({ cmd: 'claim_task', task: x.id }, t('panels.tasks.claimed', { name: x.name }))} title={x.desc}>
                    <Icon id="check" size={16} />
                    <span className="ellipsis grow">{t('now.task', { name: x.name })}</span>
                    <Cost cost={x.reward} />
                  </button>
                ))}
                {depts.map((d) => (
                  <button key={'d' + d.id} className={'todo ' + (d.can_found ? 'go' : '')} disabled={!d.can_found} title={d.desc} onClick={() => run({ cmd: 'found_department', department: d.id }, t('panels.dept.done', { name: d.name }))}>
                    <Icon id="org" size={16} />
                    <span className="ellipsis grow">{t('now.found', { name: d.name })}</span>
                    <Cost cost={d.cost} have={view.resources} />
                  </button>
                ))}
              </div>
            ) : (
              <span className="faint small">{t('shell.idle.nothing')}</span>
            )}
            <LogLine />
          </div>
        </>
      ) : null}
    </>
  );
}

const RARITY = ['', t('research.rarity.common'), t('research.rarity.uncommon'), t('research.rarity.rare')];

interface Todo {
  key: string;
  icon: string;
  text: string;
  tone: string;
  /** How loud a blocker is: red for what is lost if left, amber for a squad that stopped. */
  level?: 'red' | 'amber';
  cost?: ReactNode;
  disabled?: boolean;
  go: () => void;
}

/** What a tap on one of the engine's pending entries does. */
function usePendingAct(): (p: PendingView) => void {
  const { view, open, run, setFocusTile, setRouteEdit, goTab, selectTile } = useCtx();
  return (p: PendingView) => {
    if (p.tile !== undefined) setFocusTile(p.tile);
    if (p.kind === 'candidate' && p.candidate !== undefined) open({ kind: 'candidate', candidate: p.candidate }, true);
    else if (p.kind === 'policy' && p.district !== undefined) open({ kind: 'district', district: p.district }, true);
    else if (p.kind === 'research') goTab('research');
    else if (p.kind === 'equip' && p.op !== undefined) {
      // The staged game's nudge: one tap puts the stash's first item on the operative it names.
      const it = view.inventory?.[0];
      if (it) run({ cmd: 'equip', op: p.op, item: it.id }, t('sheets.equip.equipped', { item: it.name }));
      else open({ kind: 'op', op: p.op }, true);
    }
    else if (p.kind === 'alert_more' || p.kind === 'defend_more') open({ kind: 'tide' }, true);
    else if (p.kind === 'route') {
      const s = view.squads.find((s) => p.text.startsWith(s.name));
      if (s) setRouteEdit({ squad: s.id, route: s.route.filter((i) => !view.tiles[i]!.owned) });
    } else if (p.tile !== undefined) selectTile(p.tile);
  };
}

/** Everything waiting on the player, most urgent first: the engine's pending list, departments ready
 *  to found, finished tasks, candidates. The tutorial's line and the map's peek. */
function useTodos(): Todo[] {
  const { view, run, open } = useCtx();
  const act = usePendingAct();
  const out: Todo[] = [];
  const pending = [...view.pending].sort((a, b) => NOW_ORDER.indexOf(a.kind) - NOW_ORDER.indexOf(b.kind));
  pending.forEach((p, k) => out.push({ key: 'p' + k, icon: PENDING_ICON[p.kind] ?? 'event', text: p.text, tone: p.kind, go: () => act(p) }));
  for (const d of view.departments.filter((d) => !d.founded && d.ready))
    out.push({
      key: 'd' + d.id,
      icon: 'org',
      text: t('now.found', { name: d.name }),
      tone: d.can_found ? 'go' : 'wait',
      cost: <Cost cost={d.cost} have={view.resources} />,
      disabled: !d.can_found,
      go: () => run({ cmd: 'found_department', department: d.id }, t('panels.dept.done', { name: d.name })),
    });
  for (const x of view.tasks?.open.filter((x) => x.done) ?? [])
    out.push({ key: 't' + x.id, icon: 'check', text: t('now.task', { name: x.name }), tone: 'go', go: () => run({ cmd: 'claim_task', task: x.id }, t('panels.tasks.claimed', { name: x.name })) });
  for (const c of view.candidates ?? [])
    if (!view.pending.some((p) => p.candidate === c.id))
      out.push({ key: 'c' + c.id, icon: c.op.icon, text: t('now.candidate', { name: c.op.name }), tone: 'candidate', go: () => open({ kind: 'candidate', candidate: c.id }, true) });
  // What can be done right now comes before what is still waiting on a stock.
  return out.sort((a, b) => Number(!!a.disabled) - Number(!!b.disabled));
}

/** Where a blocker ranks (docs/design-v2-ui.md §3.2): 0 the surge breaks through, 1 a route's ground
 *  is lost and its squad stands by, 2 a squad stopped at a wall or has nothing to do; then the
 *  decisions that block nothing but still need a thought (a policy, land to claim). Gains are not
 *  here: they wait under the idle pill. */
function blockRank(p: PendingView): number | null {
  switch (p.kind) {
    case 'alert':
    case 'defend':
    case 'alert_more':
    case 'defend_more':
      return 0;
    case 'route':
      return p.tile !== undefined ? 1 : 2;
    case 'policy':
      return 3;
    case 'claim':
      return 4;
    case 'map':
      return 5;
    default:
      return null;
  }
}

/** The blockers of a formal run, most urgent first. */
function useBlocks(): Todo[] {
  const { view, setFocusTile, selectTile, setRouteEdit, open } = useCtx();
  const act = usePendingAct();
  const out: (Todo & { rank: number; sub: number })[] = [];
  const showRoute = (squad: number, route: number[]) => {
    if (route.length) setFocusTile(route[0]!);
    setRouteEdit({ squad, route });
  };
  view.pending.forEach((p, k) => {
    const rank = blockRank(p);
    if (rank === null) return;
    out.push({ key: 'p' + k, icon: PENDING_ICON[p.kind] ?? 'event', text: p.text, tone: p.kind, level: rank < 2 ? 'red' : rank === 2 ? 'amber' : undefined, rank, sub: NOW_ORDER.indexOf(p.kind), go: () => act(p) });
  });
  const look = (tile: number) => {
    setFocusTile(tile);
    selectTile(tile);
  };
  for (const s of view.squads) {
    if (!s.members.length) continue;
    if (s.wait) {
      out.push({ key: 'a' + s.id, icon: 'alert', text: t('shell.block.wait', { squad: s.name, why: s.wait.text }), tone: 'wall', level: 'amber', rank: 2, sub: 0, go: () => open({ kind: 'squad', squad: s.id }) });
    } else if (!s.once && s.route.length && !s.parked?.length && s.last?.stopped) {
      const at = s.last.stopped;
      out.push({ key: 'w' + s.id, icon: 'route', text: t('shell.block.wall', { squad: s.name, tile: at.label }), tone: 'wall', level: 'amber', rank: 2, sub: 0, go: () => look(at.tile) });
    } else if (!s.once && s.route.length && s.med_laps_left !== undefined) {
      // 整圈耗药超标: the route's laps use medicine faster than the stock lasts; a tap shows the route.
      const route = s.route;
      out.push({ key: 'm' + s.id, icon: 'route', text: t('shell.block.med_short', { squad: s.name, n: s.med_laps_left }), tone: 'wall', level: 'amber', rank: 2, sub: 1, go: () => showRoute(s.id, route) });
    }
  }
  return out.sort((a, b) => a.rank - b.rank || a.sub - b.sub);
}

/** How long a new hint stays marked as new, in seconds of game time. */
const HINT_FRESH_SECS = 12;

/** One line for what the squads are doing; a tap opens the squads. */
function ActivityLine() {
  const { view, now, goTab } = useCtx();
  // Only while there is something to watch: a squad out, down, or badly hurt. An idle, healthy squad takes no room.
  const busy = view.squads.some((s) => {
    const ms = s.members.map((id) => view.operatives.find((o) => o.id === id)).filter(Boolean) as View['operatives'];
    if (!ms.length) return false;
    const hp = ms.reduce((x, m) => x + m.health.hp, 0);
    const max = ms.reduce((x, m) => x + m.health.max, 0);
    return !!s.running || ms.every((m) => m.health.down) || hp * 2 < max;
  });
  if (!busy) return null;
  return (
    <button className="line activity" onClick={() => goTab('squads')}>
      <Icon id="chevron-right" className="faint" />
      {view.squads.map((s, i) => {
        const members = s.members.map((id) => view.operatives.find((o) => o.id === id)).filter(Boolean) as View['operatives'];
        if (!members.length) return null;
        const trip = s.running;
        const hp = members.reduce((a, m) => a + m.health.hp, 0);
        const max = members.reduce((a, m) => a + m.health.max, 0);
        const say = trip
          ? trip.end - now <= 0
            ? t('shell.act.back')
            : t('shell.act.out', { tiles: trip.results.map((r) => r.label).join(t('panels.sep.list')) || t('shell.act.patrol'), left: fmtIn(trip.end - now) })
          : members.every((m) => m.health.down)
            ? t('shell.act.down')
            : t('shell.act.idle');
        const low = hp * 2 < max;
        return (
          <span key={s.id} className="act-seg">
            <b style={{ color: SQUAD_HEX[i % SQUAD_HEX.length] }}>{s.name}</b>
            <span className={trip ? '' : 'muted'}>{say}</span>
            <span className={'mini-hp' + (low ? ' low' : '')} title={t('shell.act.hp', { hp, max })}>
              <i style={{ width: `${Math.round((hp * 100) / Math.max(1, max))}%` }} />
            </span>
          </span>
        );
      })}
    </button>
  );
}

/** One line for what to do next: the most urgent thing, with the rest one tap away. Without anything
 *  to do it carries the latest hint, so the two never stack up. */
function TodoLine() {
  const { view, now } = useCtx();
  const every = useTodos();
  const blocks = useBlocks();
  // A formal run keeps this line for what blocks play, the most urgent one up front (§3.2); the
  // gains sit under the idle pill. The tutorial is played seated and shows everything here.
  const todos = view.pace ? every : blocks;
  const [all, setAll] = useState(false);
  const [last, setLast] = useState(view.hint ?? null);
  useEffect(() => {
    if (view.hint) setLast(view.hint);
  }, [view.hint?.t, view.hint?.text]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => {
    if (todos.length < 2) setAll(false);
  }, [todos.length]);
  const hint = view.chapter_end ? null : (view.hint ?? last);
  const fresh = !!hint && now - hint.t < HINT_FRESH_SECS;
  const row = (x: Todo) => (
    <button key={x.key} className={'todo ' + x.tone + (x.level ? ' lv-' + x.level : '')} disabled={x.disabled} onClick={x.go} title={x.text}>
      <Icon id={x.icon} size={16} />
      <span className="ellipsis grow">{x.text}</span>
      {x.cost}
    </button>
  );
  const first = todos[0];
  return (
    <>
      {hint && (fresh || !first || view.pace) ? (
        <div key={`${hint.t}:${hint.text}`} className={'line hint' + (fresh ? ' fresh' : '')} role="status">
          <span className="hint-tag">{fresh ? t('panels.hint.new') : t('panels.hint.tag')}</span>
          <span className="hint-text">{hint.text}</span>
        </div>
      ) : null}
      {first ? (
        <div className={'line todos' + (all ? ' open' : '')}>
          {all ? <div className="todo-list">{todos.slice(1).map(row)}</div> : null}
          <div className={'todo-first' + (first.level ? ' lv-' + first.level : '')}>
            <span className="dot" aria-hidden />
            {row(first)}
            {todos.length > 1 ? (
              <button className="todo-more" onClick={() => setAll((a) => !a)} aria-expanded={all}>
                {all ? t('shell.todo.less') : t('now.more', { n: todos.length - 1 })}
              </button>
            ) : null}
          </div>
        </div>
      ) : null}
    </>
  );
}

function adjacentToLand(view: View, i: number): boolean {
  return view.tiles.some((o) => o.owned && adjacent(o.i, i));
}

/** The action bar: the selected tile's one main action with its preview and one button to do it.
 *  The plus opens everything else that tile can do. Nothing selected: it says to pick a tile. */
function ActionBar({ onMore, more }: { onMore: () => void; more: boolean }) {
  const { view, game, run, selectedTile, selectTile } = useCtx();
  const squads = view.squads.filter((s) => s.members.length);
  const [pick, setPick] = useState<number | null>(null);
  const squad = squads.find((s) => s.id === pick) ?? squads.find((s) => !s.running) ?? squads[0];
  const tile = selectedTile !== null ? view.tiles[selectedTile] : undefined;
  const canFight = !!tile && !tile.owned && tile.revealed && tile.enemies.length > 0 && shows(view, 'dispatch') && (tile.border || adjacentToLand(view, tile.i)) && !(tile.claimable && view.pace);
  const preview = useMemo(
    () => (canFight && squad && tile ? game.previewSortie(squad.id, [tile.i], false) : null),
    [game, canFight, squad?.id, tile?.i, view.revision, view.time], // eslint-disable-line react-hooks/exhaustive-deps
  );
  // Further out: 出击一趟 to that tile, the way there filled in by the engine.
  const canPush = !!tile && !canFight && !tile.owned && tile.revealed && tile.enemies.length > 0 && !tile.claimable && shows(view, 'dispatch');
  const push = useMemo(
    () => (canPush && squad && tile ? game.previewSortie(squad.id, [tile.i], false) : null),
    [game, canPush, squad?.id, tile?.i, view.revision, view.time], // eslint-disable-line react-hooks/exhaustive-deps
  );
  // Nothing selected, nothing to do here: the bar appears with a tile.
  if (!tile) return null;
  let text: ReactNode;
  let sub: ReactNode = null;
  let tone = '';
  let button: ReactNode = null;
  if (tile.claimable && shows(view, 'claim')) {
    const dry = game.dryRun({ cmd: 'claim', tile: tile.i });
    text = t('shell.bar.claim', { tile: tile.label });
    const price = tile.enclave_price ?? view.claim_price;
    sub = price ? (
      <>
        {tile.enclave_price ? t('shell.bar.enclave') + ' ' : null}
        <Cost cost={price} have={view.resources} />
      </>
    ) : null;
    tone = dry.ok ? 'good' : 'wait';
    button = (
      <button className="bar-go" disabled={!dry.ok} onClick={() => run({ cmd: 'claim', tile: tile.i }, t('tile.claim.done')) && !view.facilities && selectTile(null)}>
        {t('shell.bar.claim_go')}
      </button>
    );
  } else if (canFight && squad && preview) {
    const busy = !!squad.running;
    const wall = preview.ok && preview.stopped !== undefined;
    const secs = preview.seconds ?? preview.minutes * 60;
    const good = preview.ok && !wall && preview.outcome === 'victory';
    text = t('shell.bar.dispatch', { squad: squad.name, tile: tile.label });
    sub = !preview.ok
      ? preview.error
      : busy
        ? t('tile.dispatch.busy', { name: squad.name })
        : wall
          ? t(preview.low_hp ? 'shell.bar.wall_hp' : 'shell.bar.wall', { outcome: OUTCOME_NAMES[preview.outcome ?? 'emergency'] })
          : t('tile.dispatch.preview', { outcome: OUTCOME_NAMES[preview.outcome ?? 'victory'], time: fmtIn(secs) });
    tone = busy ? 'wait' : good ? 'good' : 'warn';
    button = (
      <button className="bar-go" disabled={!preview.ok || busy} onClick={() => run({ cmd: 'sortie', squad: squad.id, anchors: [tile.i], repeat: false }, t('tile.enemy.dispatched', { name: squad.name }))}>
        {t('shell.bar.go')}
      </button>
    );
  } else if (canPush && squad && push) {
    // The squad already on its way there (a one-off to this tile): it can be called home.
    const going = !!squad.once && squad.route[squad.route.length - 1] === tile.i;
    const wall = push.ok && push.stopped !== undefined;
    text = t('shell.bar.advance', { squad: squad.name, tile: tile.label });
    sub = going
      ? t('shell.bar.advance_on')
      : !push.ok
        ? push.error
        : push.wait
          ? push.wait.text
          : wall
            ? t(push.low_hp ? 'shell.bar.wall_hp' : 'shell.bar.wall', { outcome: OUTCOME_NAMES[push.outcome ?? 'emergency'] })
            : t('shell.bar.advance_way', { n: push.route.length });
    tone = going ? 'wait' : push.ok && !push.wait && !wall ? 'good' : 'warn';
    button = going ? (
      <button className="bar-go" onClick={() => run({ cmd: 'recall', squad: squad.id }, t('shell.bar.advance_stopped'))}>
        {t('shell.bar.advance_stop')}
      </button>
    ) : (
      <button className="bar-go" disabled={!push.ok} onClick={() => run({ cmd: 'sortie', squad: squad.id, anchors: [tile.i], repeat: false }, t('shell.bar.advance_done', { squad: squad.name }))}>
        {t('shell.bar.advance_go')}
      </button>
    );
  } else if (tile.owned && tile.terrain === 'city' && view.facilities) {
    text = t('shell.bar.build', { tile: tile.label });
    sub = <TileTagsBrief tile={tile.i} />
    button = (
      <button className="bar-go" onClick={onMore}>
        {t('shell.bar.open')}
      </button>
    );
  } else {
    text = t('shell.bar.tile', { tile: tile.label });
    sub = !tile.revealed ? t('tile.overview.fog') : tile.terrain === 'barrier' ? t('tile.overview.barrier') : tile.claimable && view.pace ? t('tile.dispatch.claim_first') : <TileTagsBrief tile={tile.i} />;
  }
  return (
    <div className={'actionbar ' + tone}>
      <button className={'bar-plus' + (more ? ' on' : '')} onClick={onMore} aria-expanded={more} aria-label={t('shell.bar.more')} title={t('shell.bar.more')}>
        <Icon id={more ? 'close' : 'plus'} size={16} />
      </button>
      <div className="bar-text">
        <div className="bar-main">
          <span className="ellipsis">{text}</span>
          {canFight && squads.length > 1 && squad ? (
            <button
              className="bar-squad"
              onClick={() => setPick(squads[(squads.findIndex((s) => s.id === squad.id) + 1) % squads.length]!.id)}
              title={t('shell.bar.switch')}
            >
              {t('shell.bar.switch')}
            </button>
          ) : null}
        </div>
        {sub ? <div className="bar-sub">{sub}</div> : null}
      </div>
      {button}
    </div>
  );
}

const LONG_PRESS_MS = 420;

/** The tab pill: a tap goes there, a long press opens a peek of that tab above the pill without
 *  leaving the map. */
function NavPill({ items, current, onGo, badge }: { items: { id: NavId; name: string; icon: string }[]; current: NavId; onGo: (id: NavId) => void; badge: (id: NavId) => ReactNode }) {
  const [peek, setPeek] = useState<NavId | null>(null);
  const timer = useRef<number | undefined>(undefined);
  const held = useRef(false);
  const down = (id: NavId) => {
    held.current = false;
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => {
      held.current = true;
      setPeek(id);
    }, LONG_PRESS_MS);
  };
  const up = () => window.clearTimeout(timer.current);
  useEffect(() => () => window.clearTimeout(timer.current), []);
  return (
    <>
      {peek ? (
        <>
          <div className="scrim clear" onClick={() => setPeek(null)} />
          <div className="peek" role="dialog" aria-label={items.find((x) => x.id === peek)?.name}>
            <Peek id={peek} />
            <button
              className="btn small primary"
              onClick={() => {
                const id = peek;
                setPeek(null);
                onGo(id);
              }}
            >
              {t('shell.peek.open', { name: items.find((x) => x.id === peek)?.name ?? '' })}
            </button>
          </div>
        </>
      ) : null}
      <nav className="navpill" aria-label={t('shell.nav')}>
        {items.map((x) => (
          <button
            key={x.id}
            aria-selected={current === x.id}
            onPointerDown={() => down(x.id)}
            onPointerUp={up}
            onPointerLeave={up}
            onPointerCancel={up}
            onContextMenu={(e) => e.preventDefault()}
            onClick={() => {
              if (held.current) {
                held.current = false;
                return;
              }
              setPeek(null);
              onGo(x.id);
            }}
          >
            <Icon id={x.icon} />
            <span>{x.name}</span>
            {badge(x.id)}
          </button>
        ))}
      </nav>
    </>
  );
}

/** What a long press on a tab shows: the few lines of that tab worth a glance. */
function Peek({ id }: { id: NavId }) {
  const { view } = useCtx();
  const todos = useTodos();
  if (id === 'squads')
    return (
      <div className="stack" style={{ gap: 6 }}>
        {view.squads.map((s, i) => (
          <div key={s.id} className="stack" style={{ gap: 3 }}>
            <b style={{ color: SQUAD_HEX[i % SQUAD_HEX.length] }}>{s.name}</b>
            {s.members.map((m) => {
              const o = view.operatives.find((x) => x.id === m);
              return o ? (
                <div key={m} className="member-row">
                  <span className="row small" style={{ gap: 3 }}>
                    <Icon id={o.icon} />
                    {o.name}
                  </span>
                  <HpBar o={o} />
                </div>
              ) : null;
            })}
          </div>
        ))}
      </div>
    );
  if (id === 'map')
    return todos.length ? (
      <div className="stack small" style={{ gap: 4 }}>
        {todos.slice(0, 5).map((x) => (
          <div key={x.key} className="row" style={{ gap: 6 }}>
            <Icon id={x.icon} size={16} />
            <span className="ellipsis">{x.text}</span>
          </div>
        ))}
      </div>
    ) : (
      <div className="small muted">{t('shell.peek.nothing')}</div>
    );
  if (id === 'roster')
    return (
      <div className="stack small" style={{ gap: 4 }}>
        <div>{t('shell.peek.roster', { n: view.operatives.length })}</div>
        {view.candidates?.length ? <div className="warn">{t('shell.peek.candidates', { n: view.candidates.length })}</div> : null}
      </div>
    );
  if (id === 'hq')
    return (
      <div className="stack small" style={{ gap: 4 }}>
        {(view.next ?? []).slice(0, 3).map((n) => (
          <div key={n.name} className="row" style={{ gap: 6 }}>
            <Icon id="unlock" size={16} />
            <span className="grow ellipsis">
              {n.name} · {n.cond}
            </span>
            <span className="num">
              {n.have}/{n.need}
            </span>
          </div>
        ))}
        {view.departments.map((d) => (
          <div key={d.id} className="row" style={{ gap: 6 }}>
            <Icon id="org" size={16} />
            <span className="grow ellipsis">{d.name}</span>
            <span className={d.founded ? 'good' : 'muted'}>{d.founded ? t('panels.dept.founded') : d.ready ? t('panels.dept.ready') : `${d.have}/${d.need}`}</span>
          </div>
        ))}
      </div>
    );
  if (id === 'districts') return <div className="small">{t('shell.peek.districts', { n: view.districts.filter((d) => d.owned).length })}</div>;
  return <div className="small muted">{t('shell.peek.research')}</div>;
}

/** Everything under the map. While a page is open over the map (phones) only the tab pill stays. */
export function Dock({
  items,
  current,
  onGo,
  badge,
  routeEditor,
}: {
  items: { id: NavId; name: string; icon: string }[];
  current: NavId;
  onGo: (id: NavId) => void;
  badge: (id: NavId) => ReactNode;
  routeEditor: ReactNode;
}) {
  const { selectedTile, selectTile, view } = useCtx();
  const [more, setMore] = useState(false);
  useEffect(() => setMore(false), [selectedTile]);
  const tile = selectedTile !== null && view.tiles[selectedTile] ? selectedTile : null;
  return (
    <div className="dock">
      <div className="dock-play">
        {more && tile !== null ? (
          <div className="more-sheet">
            <TilePanel key={tile} tile={tile} onClose={() => setMore(false)} />
          </div>
        ) : null}
        <ActivityLine />
        <TodoLine />
        {routeEditor ?? <ActionBar more={more} onMore={() => (tile === null ? selectTile(null) : setMore((m) => !m))} />}
      </div>
      <NavPill items={items} current={current} onGo={onGo} badge={badge} />
    </div>
  );
}
