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
import type { RouteStep, SortiePreview, SquadView, Tag, View } from '../types';
import { fmtIn, LapsLine, OUTCOME_NAMES, shows, SQUAD_HEX, useCtx } from './common';
import { DiagnosisLine, ReactionChip, TagChip, tagDef, Term, useGlossary } from './Term';

/** The plan being drawn: which squad, the anchors in the order tapped, and the station selected
 *  on the route strip (the board rings it). */
export interface Plan {
  squad: number;
  anchors: number[];
  sel?: number;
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

/** The bar at the bottom while planning: the route strip, both previews, and the orders. */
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
  const focus = planFocus(pv);
  // Locks that bear on what is drawn: on the way or right beside an anchor.
  const near = [...(focus?.route ?? []), ...p.anchors];
  const lockList = [...locks].filter(([tile]) => near.some((x) => x === tile || adjacent(x, tile)));
  // 败退: the trip as drawn does not win (it turns back, or loses a fight).
  const lost = !!focus && (focus.stopped !== undefined || (!!focus.outcome && focus.outcome !== 'victory'));
  return (
    <div className="plan-bar" data-layer="bar" style={{ ['--route-color' as string]: color }} role="region" aria-label={t('plan.region')}>
      <div className="plan-head">
        <Icon id="route" />
        <b className="grow ellipsis">{tn('plan.title', { squad: <span style={{ color }}>{squad.name}</span> })}</b>
        {crews.length > 1 ? (
          <button className="bar-squad" onClick={() => setPlan({ ...p, squad: crews[(crews.findIndex((s) => s.id === squad.id) + 1) % crews.length]!.id })}>
            {t('shell.bar.switch')}
          </button>
        ) : null}
        <button className="btn small ghost plan-cancel" onClick={done}>
          {t('plan.cancel')}
        </button>
      </div>
      {/* The head and the orders stay put; what is between scrolls when the bar runs out of room. */}
      <div className="plan-body">
        {p.anchors.length ? <RouteStrip focus={focus} /> : <span className="small muted">{t('plan.empty')}</span>}
        {p.anchors.length ? (
          <div className="plan-lines">
            <div className={'small ' + (onceLine?.tone ?? 'muted')}>
              {lost ? <span className="route-seal">{t('plan.strip.lost')}</span> : null}
              <span className="plan-tag">{t('plan.once')}</span>
              {onceLine?.text}
            </div>
            <DiagnosisLine d={once?.diagnosis} />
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
      </div>
      <div className="plan-acts">
        <button className="bar-go" data-primary disabled={!once?.ok} onClick={goOnce}>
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
      </div>
    </div>
  );
}

/** A tag given by passing one of our buildings, and to whom. */
interface Gift {
  tag: Tag;
  n: number;
  to: 'squad' | 'foe';
}

/** One station of the strip: an anchor, or a fight on the way between anchors. */
interface Station {
  tile: number;
  label: string;
  /** Its number among the anchors (from one), when it is one. */
  pin?: number;
  step?: RouteStep;
  /** What passing gave that the fight here is fought with (only when the preview says `boosted`). */
  gifts: Gift[];
}

/** The plan as the strip reads it: the stations, and before each the tiles on the way to it that
 *  something happens on (a building passed, a heal). All from the preview (`RouteStep`); the one
 *  thing put together here is which of the tags passing gave a boosted fight has with it — the
 *  squad's so far, and the foe's since the last fight (a pass row gives the foe's to the next
 *  fight only). Without a preview the anchors stand alone. */
function stations(p: SortiePreview | null, anchors: number[], view: View): { stops: Station[]; gaps: RouteStep[][] } {
  const pin = (tile: number) => (anchors.includes(tile) ? anchors.indexOf(tile) + 1 : undefined);
  if (!p?.ok || !p.steps.length) {
    return { stops: anchors.map((tile) => ({ tile, label: view.tiles[tile]?.label ?? '', pin: pin(tile), gifts: [] })), gaps: [] };
  }
  const stops: Station[] = [];
  const gaps: RouteStep[][] = [];
  let gap: RouteStep[] = [];
  const squad = new Map<Tag, number>();
  let foe = new Map<Tag, number>();
  for (const s of p.steps) {
    for (const x of s.passed ?? []) {
      if (!x.gives) continue;
      const m = x.gives.to === 'foe' ? foe : squad;
      m.set(x.gives.tag, (m.get(x.gives.tag) ?? 0) + x.gives.n);
    }
    if (s.fought || anchors.includes(s.tile) || s.tile === p.stopped) {
      const gifts: Gift[] = s.boosted
        ? [...[...squad].map(([tag, n]) => ({ tag, n, to: 'squad' as const })), ...[...foe].map(([tag, n]) => ({ tag, n, to: 'foe' as const }))]
        : [];
      stops.push({ tile: s.tile, label: s.label, pin: pin(s.tile), step: s, gifts });
      gaps.push(gap);
      gap = [];
      foe = new Map();
    } else if (s.passed?.length || s.healed) {
      gap.push(s);
    }
  }
  return { stops, gaps };
}

/**
 * 路线条 (docs/design-v2-ui.md §八“后来定的”5): the plan's stations in a row that slides sideways,
 * each the same width — its name, the health left after it, the reactions expected, what passing
 * gave it — with the buildings passed on the way between them, smaller. Past a fall the stations
 * read 到不了. A tap selects a station (the board rings it); the row under the strip then shows
 * its tags and reactions and takes it out of the route. Names only: what each does is on the
 * card its chip opens.
 */
function RouteStrip({ focus }: { focus: SortiePreview | null }) {
  const { game, view, plan, setPlan } = useCtx();
  const g = useGlossary();
  const p = plan!;
  const { stops, gaps } = useMemo(() => stations(focus, p.anchors, view), [focus, p.anchors, view]);
  const sel = stops.find((s) => s.tile === p.sel) ?? null;
  const pick = (tile: number) => setPlan({ ...p, sel: p.sel === tile ? undefined : tile });
  const remove = (tile: number) => setPlan({ ...p, anchors: p.anchors.filter((x) => x !== tile), sel: undefined });
  const foeTags = (tile: number): Tag[] => [...new Set((g.tiles.find((x) => x.tile === tile)?.tags ?? []).filter((x) => x.from === 'foe' || x.from === 'weather').map((x) => x.tag))];
  // Once the squad falls (or turns back) nothing after is reached.
  let gone = false;
  const cells = stops.map((st, k) => {
    const s = st.step;
    const past = gone;
    const unreach = gone || (!!s && s.hp_pct === undefined);
    const fell = !unreach && !!s?.fought && !!s.outcome && s.outcome !== 'victory';
    if (fell || unreach) gone = true;
    const gap = gaps[k] ?? [];
    return (
      <div key={st.tile} className="route-cell" role="listitem">
        {k || gap.length ? (
          <div className="route-gap">
            {gap.map((x) => (
              <div key={x.tile} className={'route-pass' + (past || x.hp_pct === undefined ? ' unreach' : '')} data-inactive={past || x.hp_pct === undefined || undefined}>
                <span className="tiny faint">{x.label}</span>
                {x.passed?.map((r) => (
                  <ReactionChip key={r.id} term={r.term} name={r.name} icon={tagDef(game, r.tag)?.icon} />
                ))}
                {x.healed && x.hp_pct !== undefined ? <span className="tiny good num">{t('plan.strip.healed', { hp: x.hp_pct })}</span> : null}
              </div>
            ))}
          </div>
        ) : null}
        <button className={'route-station' + (unreach ? ' unreach' : '') + (fell ? ' fell' : '') + (sel?.tile === st.tile ? ' on' : '')} aria-pressed={sel?.tile === st.tile} data-inactive={unreach || undefined} onClick={() => pick(st.tile)}>
          <span className="route-st-head">
            {st.pin ? <span className="plan-pin">{st.pin}</span> : <span className="route-dot" aria-hidden />}
            <b className="ellipsis">{st.label}</b>
          </span>
          {unreach ? (
            <span className="small route-hp faint">{t('plan.strip.unreach')}</span>
          ) : fell ? (
            <span className="small route-hp bad">{OUTCOME_NAMES[s!.outcome!]}</span>
          ) : s?.hp_pct !== undefined ? (
            <span className={'small route-hp num ' + (s.hp_pct < 30 ? 'bad' : s.hp_pct < 60 ? 'warn' : 'good')}>{t('plan.strip.hp', { hp: s.hp_pct })}</span>
          ) : null}
          {unreach ? null : (
            <span className="route-chips">
              {s?.reactions?.map((r, j) => (
                <ReactionChip key={j} term={r.term} name={r.name} n={r.n} known={r.known} second={r.second} />
              ))}
              {s?.boosted && !st.gifts.length ? (
                <Term id="at.pass" plain>
                  <span className="chip plan-boost">{t('plan.strip.boost')}</span>
                </Term>
              ) : null}
              {st.gifts.map((x) => (
                <TagChip key={x.to + x.tag} tag={x.tag} n={x.n} />
              ))}
            </span>
          )}
        </button>
      </div>
    );
  });
  return (
    <>
      <div className="route-strip" role="list">
        {cells}
      </div>
      {sel ? (
        <div className="route-sel">
          <b className="route-sel-name">{sel.label}</b>
          {foeTags(sel.tile).map((x) => (
            <TagChip key={x} tag={x} />
          ))}
          {sel.step?.reactions?.map((r, j) => (
            <ReactionChip key={j} term={r.term} name={r.name} n={r.n} known={r.known} second={r.second} />
          ))}
          {sel.gifts.map((x) => (
            <span key={x.to + x.tag} className="row" style={{ gap: 3 }}>
              {x.to === 'foe' ? <span className="tiny muted">{t('pass.to_foe')}</span> : null}
              <TagChip tag={x.tag} n={x.n} />
            </span>
          ))}
          <span className="grow" />
          <button className="btn small" disabled={sel.pin === undefined} title={sel.pin === undefined ? t('plan.strip.via') : undefined} onClick={() => remove(sel.tile)}>
            {t('plan.strip.remove')}
          </button>
        </div>
      ) : null}
    </>
  );
}

/** Start planning for a squad: from this tile, or from where its standing route goes now. */
export function startPlan(setPlan: (p: Plan | null) => void, s: SquadView, tile?: number) {
  setPlan({ squad: s.id, anchors: tile !== undefined ? [tile] : loopAnchors(s) });
}
