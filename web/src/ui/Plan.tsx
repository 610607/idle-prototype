// 出击规划 (docs/design-v2-routes.md 第五、七、八节): the one way to send squads out. A tap on a tile
// only selects it; the action bar and the tile panel offer 出击一趟 (straight away) and 规划, which
// enters this mode: taps put anchors down (a second tap takes one off), the engine fills in the way
// between them (`preview_sortie`), the board draws it and the bar at the bottom says how it goes,
// with 出击一趟 and 循环出击 to give the order.
import { useMemo } from 'react';
import type { Game } from '../engine/client';
import { t, tn } from '../i18n';
import { Icon } from '../icons';
import { adjacent } from '../board';
import type { SortiePreview, SquadView, View } from '../types';
import { fmtIn, LapsLine, OUTCOME_NAMES, shows, SQUAD_HEX, useCtx } from './common';
import { PassItem, ReactionChip, Term } from './Term';

/** The plan being drawn: which squad, and the anchors in the order tapped. */
export interface Plan {
  squad: number;
  anchors: number[];
}

/** The engine's previews of the plan as 出击一趟 and as 循环出击. */
export interface PlanView {
  once: SortiePreview | null;
  loop: SortiePreview | null;
  /** Why 循环出击 cannot be ordered at all yet (the engine's refusal: its system is still locked). */
  loopBlocked: string | null;
}

/** The squad's standing route (循环出击): `route` unless that is a one-off. */
export function loopRoute(s: SquadView): number[] {
  return (s.once ? s.loop_route : s.route) ?? [];
}

export function loopAnchors(s: SquadView): number[] {
  return (s.once ? s.loop_anchors : s.anchors) ?? [];
}

/** A one-off is waiting to go (queued behind the trip under way, or about to leave). */
export function hasQueuedOnce(s: SquadView): boolean {
  return !!s.queued?.length || (!!s.once && !s.running);
}

/** Whether `recall` has anything to call off (the engine refuses it otherwise). */
export function canRecall(s: SquadView): boolean {
  return loopRoute(s).length > 0 || hasQueuedOnce(s) || !!s.parked?.length;
}

/** Previews of a plan, recomputed as the game moves on (health, stock, other squads). */
export function planView(game: Game, view: View, plan: Plan | null): PlanView | null {
  if (!plan) return null;
  const loopOpen = shows(view, 'routes');
  return {
    once: plan.anchors.length ? game.previewSortie(plan.squad, plan.anchors, false) : null,
    loop: loopOpen && plan.anchors.length ? game.previewSortie(plan.squad, plan.anchors, true) : null,
    loopBlocked: loopOpen ? null : (game.dryRun({ cmd: 'sortie', squad: plan.squad, anchors: plan.anchors, repeat: true }).error ?? t('app.cannot')),
  };
}

/** The preview the board draws: the one-off's when it would be accepted, else the standing route's. */
export function planFocus(pv: PlanView | null): SortiePreview | null {
  if (!pv) return null;
  if (pv.once?.ok) return pv.once;
  if (pv.loop?.ok) return pv.loop;
  return null;
}

/** Tiles other squads hold against the plan (either kind of order), each with who holds it. */
export function planLocks(pv: PlanView | null): Map<number, { name: string; squad: number }> {
  const m = new Map<number, { name: string; squad: number }>();
  for (const p of [pv?.once, pv?.loop]) for (const l of p?.locks ?? []) if (!m.has(l.tile)) m.set(l.tile, { name: l.name, squad: l.squad });
  return m;
}

/** Whether a tile is one to send a squad at: known, not ours, enemies on it (a fixed map's beaten
 *  ground is claimed, not fought again). */
export function sortieTarget(view: View, i: number): boolean {
  const tile = view.tiles[i];
  return !!tile && !tile.owned && tile.revealed && tile.enemies.length > 0 && shows(view, 'dispatch') && !(tile.claimable && view.pace);
}

/** One line on how a sortie goes: the engine's refusal, the wait at home, where it turns back, or
 *  the outcome, how long and the health it comes back with. */
export function sortieLine(p: SortiePreview, view: View): { text: string; tone: 'good' | 'warn' | 'bad' } {
  if (!p.ok) return { text: p.error ?? t('app.cannot'), tone: 'bad' };
  if (p.wait) return { text: t('plan.wait', { why: p.wait.text }), tone: 'warn' };
  if (p.stopped !== undefined) {
    const outcome = OUTCOME_NAMES[p.outcome ?? 'emergency']!;
    return p.low_hp
      ? { text: t('shell.bar.wall_hp', { outcome }), tone: 'warn' }
      : { text: t('plan.stops', { tile: view.tiles[p.stopped]!.label, outcome }), tone: 'warn' };
  }
  const time = fmtIn(p.seconds ?? p.minutes * 60);
  const text = t('plan.verdict', { outcome: OUTCOME_NAMES[p.outcome ?? 'victory']!, time, hp: p.hp_pct }) + (p.route.length ? t(p.closed ? 'plan.closed' : 'plan.back_same') : '');
  return { text, tone: p.outcome === 'victory' ? 'good' : 'warn' };
}

/** The bar at the bottom while planning: the anchors, both previews, and the orders. */
export function PlanBar() {
  const { view, plan, setPlan, planPreview, run } = useCtx();
  const p = plan!;
  const pv = planPreview;
  const si = view.squads.findIndex((s) => s.id === p.squad);
  const squad = view.squads[si];
  const crews = view.squads.filter((s) => s.members.length);
  const locks = useMemo(() => planLocks(pv), [pv]);
  if (!squad) return null;
  const color = SQUAD_HEX[si % SQUAD_HEX.length];
  const loop = loopRoute(squad);
  const own = loopAnchors(squad);
  const out = !!squad.running;
  const once = pv?.once ?? null;
  const lp = pv?.loop ?? null;
  const onceLine = once ? sortieLine(once, view) : null;
  const done = () => setPlan(null);
  const goOnce = () => {
    const text = out ? t('plan.done_queued', { squad: squad.name }) : t('plan.done_once', { squad: squad.name });
    if (run({ cmd: 'sortie', squad: squad.id, anchors: p.anchors, repeat: false }, text)) done();
  };
  const goLoop = () => {
    const text = out ? t('plan.done_loop_later', { squad: squad.name }) : t('plan.done_loop', { squad: squad.name });
    if (run({ cmd: 'sortie', squad: squad.id, anchors: p.anchors, repeat: true }, text)) done();
  };
  const clearLoop = () => {
    if (run({ cmd: 'sortie', squad: squad.id, anchors: [], repeat: true }, t('plan.cleared', { squad: squad.name }))) setPlan({ ...p });
  };
  const same = own.length === p.anchors.length && own.every((x, k) => p.anchors[k] === x);
  // Locks that bear on what is drawn: on the way or right beside an anchor.
  const near = [...(planFocus(pv)?.route ?? []), ...p.anchors];
  const lockList = [...locks].filter(([tile]) => near.some((x) => x === tile || adjacent(x, tile)));
  return (
    <div className="plan-bar" style={{ ['--route-color' as string]: color }} role="region" aria-label={t('plan.region')}>
      <div className="plan-head">
        <Icon id="route" />
        <b className="grow ellipsis">{tn('plan.title', { squad: <span style={{ color }}>{squad.name}</span> })}</b>
        {crews.length > 1 ? (
          <button className="bar-squad" onClick={() => setPlan({ ...p, squad: crews[(crews.findIndex((s) => s.id === squad.id) + 1) % crews.length]!.id })}>
            {t('shell.bar.switch')}
          </button>
        ) : null}
      </div>
      <div className="plan-anchors">
        {p.anchors.length ? (
          p.anchors.map((a, k) => (
            <button key={a} className="plan-chip" onClick={() => setPlan({ ...p, anchors: p.anchors.filter((x) => x !== a) })} aria-label={t('plan.anchor_remove', { tile: view.tiles[a]!.label })} title={t('plan.anchor_remove', { tile: view.tiles[a]!.label })}>
              <span className="plan-pin">{k + 1}</span>
              {view.tiles[a]!.label}
              <Icon id="close" size={16} />
            </button>
          ))
        ) : (
          <span className="small muted">{t('plan.empty')}</span>
        )}
      </div>
      {p.anchors.length ? (
        <div className="plan-lines">
          <div className={'small ' + (onceLine?.tone ?? 'muted')}>
            <span className="plan-tag">{t('plan.once')}</span>
            {onceLine?.text}
          </div>
          {once?.ok && once.steps.filter((s) => (s.fought || s.healed) && s.hp_pct !== undefined).length > 1 ? (
            <div className="tiny muted plan-chain">
              {t('app.route.chain')}
              {once.steps
                .filter((s) => (s.fought || s.healed) && s.hp_pct !== undefined)
                .map((s) => t(s.healed ? 'app.route.chain_heal' : 'app.route.chain_step', { tile: s.label, hp: s.hp_pct! }))
                .join(' → ')}
            </div>
          ) : null}
          <Stations p={planFocus(pv)} />
          {lp?.ok && lp.laps?.laps.length && !lp.wait ? (
            <div className="plan-loopline">
              <span className="plan-tag small">{t('plan.loop')}</span>
              <LapsLine laps={lp.laps} view={view} />
            </div>
          ) : (
            <div className={'small ' + (pv?.loopBlocked ? 'muted' : lp ? sortieLine(lp, view).tone : 'muted')}>
              <span className="plan-tag">{t('plan.loop')}</span>
              {pv?.loopBlocked ?? (lp ? sortieLine(lp, view).text : null)}
            </div>
          )}
          {lockList.length ? <div className="small warn">{t('plan.locks', { tiles: lockList.map(([tile, l]) => t('plan.lock_item', { tile: view.tiles[tile]!.label, name: l.name })).join(t('panels.sep.list')) })}</div> : null}
        </div>
      ) : (
        <div className="small muted">{t('plan.hint')}</div>
      )}
      {out ? <div className="small warn">{t('plan.busy', { squad: squad.name })}</div> : null}
      <div className="plan-acts">
        <button className="bar-go" disabled={!once?.ok} onClick={goOnce}>
          {t('plan.go_once')}
        </button>
        <button className="bar-go alt" disabled={!lp?.ok || !p.anchors.length} onClick={goLoop} title={pv?.loopBlocked ?? undefined}>
          {t('plan.go_loop')}
        </button>
        {own.length && !same ? (
          <button className="btn small" onClick={() => setPlan({ ...p, anchors: own })}>
            {t('plan.resume')}
          </button>
        ) : null}
        {loop.length ? (
          <button className="btn small" onClick={clearLoop}>
            {t('plan.clear_loop')}
          </button>
        ) : null}
        <button className="btn small ghost" onClick={done}>
          {t('plan.cancel')}
        </button>
      </div>
    </div>
  );
}

/** 沿路, station by station (only the stations with something on them): what the building of ours
 *  there puts on (路过), whether the fight there is fought with what passing gave, and the
 *  reactions the fight is expected to set off — all as chips that open their cards. From the
 *  preview (`RouteStep`); nothing worked out here. */
function Stations({ p }: { p: SortiePreview | null }) {
  const steps = (p?.ok ? p.steps : []).filter((s) => s.passed?.length || s.reactions?.length || s.boosted);
  if (!steps.length) return null;
  return (
    <div className="plan-stations">
      <div className="tiny muted">{t('plan.station.title')}</div>
      {steps.map((s, k) => (
        <div key={k} className="plan-station">
          <b className="plan-st-tile">{s.label}</b>
          {s.passed?.map((x) => (
            <PassItem key={x.id} term={x.term} name={x.name} origin={x.tag} gives={x.gives ? [x.gives] : undefined} />
          ))}
          {s.boosted ? (
            <Term id="at.pass" plain>
              <span className="chip good plan-boost">
                <Icon id="route" size={16} />
                {t('plan.station.boosted')}
              </span>
            </Term>
          ) : null}
          {s.reactions?.length ? <span className="tiny muted">{t('plan.station.rx')}</span> : null}
          {s.reactions?.map((r, j) => (
            <ReactionChip key={j} term={r.term} name={r.name} n={r.n} known={r.known} />
          ))}
        </div>
      ))}
    </div>
  );
}

/** Start planning for a squad: from this tile, or from where its standing route goes now. */
export function startPlan(setPlan: (p: Plan | null) => void, s: SquadView, tile?: number) {
  setPlan({ squad: s.id, anchors: tile !== undefined ? [tile] : loopAnchors(s) });
}
