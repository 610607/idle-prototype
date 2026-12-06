import { useMemo, type ReactNode } from 'react';
import type { Game } from '../engine/client';
import { t, tn } from '../i18n';
import { Icon } from '../icons';
import { adjacent } from '../board';
import type { RouteStep, SortiePreview, SquadView, Tag, View } from '../types';
import { fmtIn, LapsLine, OUTCOME_NAMES, shows, SQUAD_HEX, useCtx } from './common';
import { DiagnosisLine, ReactionChip, RefChip, Said, squadRef, TagChip, Term, TileLink, useGlossary } from './Term';

export interface Plan {
  squad: number;
  anchors: number[];
  sel?: number;
}

export interface PlanView {
  once: SortiePreview | null;
  loop: SortiePreview | null;
  loopBlocked: string | null;
}

export function loopRoute(s: SquadView): number[] {
  return (s.once ? s.loop_route : s.route) ?? [];
}

export function loopAnchors(s: SquadView): number[] {
  return (s.once ? s.loop_anchors : s.anchors) ?? [];
}

export function hasQueuedOnce(s: SquadView): boolean {
  return !!s.queued?.length || (!!s.once && !s.running);
}

export function canRecall(s: SquadView): boolean {
  return loopRoute(s).length > 0 || hasQueuedOnce(s) || !!s.parked?.length;
}

export function planView(game: Game, view: View, plan: Plan | null): PlanView | null {
  if (!plan) return null;
  const loopOpen = shows(view, 'routes');
  return {
    once: plan.anchors.length ? game.previewSortie(plan.squad, plan.anchors, false) : null,
    loop: loopOpen && plan.anchors.length ? game.previewSortie(plan.squad, plan.anchors, true) : null,
    loopBlocked: loopOpen ? null : (game.dryRun({ cmd: 'sortie', squad: plan.squad, anchors: plan.anchors, repeat: true }).error ?? t('app.cannot')),
  };
}

export function planFocus(pv: PlanView | null): SortiePreview | null {
  if (!pv) return null;
  if (pv.once?.ok) return pv.once;
  if (pv.loop?.ok) return pv.loop;
  return null;
}

export function planLocks(pv: PlanView | null): Map<number, { name: string; squad: number }> {
  const m = new Map<number, { name: string; squad: number }>();
  for (const p of [pv?.once, pv?.loop]) for (const l of p?.locks ?? []) if (!m.has(l.tile)) m.set(l.tile, { name: l.squad_ref.name, squad: l.squad });
  return m;
}

export function sortieTarget(view: View, i: number): boolean {
  const tile = view.tiles[i];
  return !!tile && !tile.owned && tile.revealed && tile.enemies.length > 0 && shows(view, 'dispatch') && !(tile.claimable && view.pace);
}

export function sortieLine(p: SortiePreview, view: View): { node: ReactNode; text: string; tone: 'good' | 'warn' | 'bad' } {
  if (!p.ok) {
    const text = p.error ?? t('app.cannot');
    return { node: <Said text={text} />, text, tone: 'bad' };
  }
  if (p.wait) {
    const text = t('plan.wait', { why: p.wait.text });
    return { node: tn('plan.wait', { why: <Said text={p.wait.text} segs={p.wait.text_segs} /> }), text, tone: 'warn' };
  }
  if (p.stopped !== undefined) {
    const outcome = OUTCOME_NAMES[p.outcome ?? 'emergency']!;
    if (p.low_hp) {
      const text = t('shell.bar.wall_hp', { outcome });
      return { node: text, text, tone: 'warn' };
    }
    const text = t('plan.stops', { tile: view.tiles[p.stopped]!.ref.name, outcome });
    return { node: tn('plan.stops', { tile: <TileLink tile={p.stopped} />, outcome }), text, tone: 'warn' };
  }
  const time = fmtIn(p.seconds ?? p.minutes * 60);
  const text = t('plan.verdict', { outcome: OUTCOME_NAMES[p.outcome ?? 'victory']!, time, hp: p.hp_pct }) + (p.route.length ? t(p.closed ? 'plan.closed' : 'plan.back_same') : '');
  return { node: text, text, tone: p.outcome === 'victory' ? 'good' : 'warn' };
}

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
    const text = out ? t('plan.done_queued', { squad: squad.ref.name }) : t('plan.done_once', { squad: squad.ref.name });
    if (run({ cmd: 'sortie', squad: squad.id, anchors: p.anchors, repeat: false }, text)) done();
  };
  const goLoop = () => {
    const text = out ? t('plan.done_loop_later', { squad: squad.ref.name }) : t('plan.done_loop', { squad: squad.ref.name });
    if (run({ cmd: 'sortie', squad: squad.id, anchors: p.anchors, repeat: true }, text)) done();
  };
  const clearLoop = () => {
    if (run({ cmd: 'sortie', squad: squad.id, anchors: [], repeat: true }, t('plan.cleared', { squad: squad.ref.name }))) setPlan({ ...p });
  };
  const same = own.length === p.anchors.length && own.every((x, k) => p.anchors[k] === x);
  const focus = planFocus(pv);
  const near = [...(focus?.route ?? []), ...p.anchors];
  const lockList = [...locks].filter(([tile]) => near.some((x) => x === tile || adjacent(x, tile)));
  const lost = !!focus && (focus.stopped !== undefined || (!!focus.outcome && focus.outcome !== 'victory'));
  return (
    <div className="plan-bar" data-layer="bar" style={{ ['--route-color' as string]: color }} role="region" aria-label={t('plan.region')}>
      <div className="plan-head">
        <Icon id="route" />
        <b className="grow ellipsis">{tn('plan.title', { squad: <RefChip r={squad.ref ?? squadRef(view, squad.id)} /> })}</b>
        {crews.length > 1 ? (
          <button className="bar-squad" onClick={() => setPlan({ ...p, squad: crews[(crews.findIndex((s) => s.id === squad.id) + 1) % crews.length]!.id })}>
            {t('shell.bar.switch')}
          </button>
        ) : null}
        <button className="btn small ghost plan-cancel" onClick={done}>
          {t('plan.cancel')}
        </button>
      </div>
      <div className="plan-body">
        {p.anchors.length ? <RouteStrip focus={focus} /> : <span className="small muted">{t('plan.empty')}</span>}
        {p.anchors.length ? (
          <div className="plan-lines">
            <div className={'small ' + (onceLine?.tone ?? 'muted')}>
              {lost ? <span className="route-seal">{t('plan.strip.lost')}</span> : null}
              <span className="plan-tag">{t('plan.once')}</span>
              {onceLine?.node}
            </div>
            <DiagnosisLine d={once?.diagnosis} />
            {once?.away?.map((a) => (
              <div key={'away' + a.id} className={'small ' + (a.surges ? 'warn' : 'muted')}>
                {tn(a.surges ? 'plan.away' : 'plan.away_none', { name: a.ref ? <RefChip r={a.ref} /> : a.name, tile: <TileLink r={a.tile_ref} tile={a.tile} />, n: a.surges })}
              </div>
            ))}
            {lp?.ok && lp.laps?.laps.length && !lp.wait ? (
              <div className="plan-loopline">
                <span className="plan-tag small">{t('plan.loop')}</span>
                <LapsLine laps={lp.laps} view={view} />
              </div>
            ) : (
              <div className={'small ' + (pv?.loopBlocked ? 'muted' : lp ? sortieLine(lp, view).tone : 'muted')}>
                <span className="plan-tag">{t('plan.loop')}</span>
                {pv?.loopBlocked ? <Said text={pv.loopBlocked} /> : lp ? sortieLine(lp, view).node : null}
              </div>
            )}
            {lockList.length ? (
              <div className="small warn">
                {tn('plan.locks', {
                  tiles: lockList.map(([tile, l], k) => (
                    <span key={tile}>
                      {k > 0 ? t('panels.sep.list') : null}
                      {tn('plan.lock_item', { tile: <TileLink tile={tile} />, name: <RefChip r={squadRef(view, l.squad)} /> })}
                    </span>
                  )),
                })}
              </div>
            ) : null}
          </div>
        ) : (
          <div className="small muted">{t('plan.hint')}</div>
        )}
        {out ? <div className="small warn">{tn('plan.busy', { squad: <RefChip r={squad.ref ?? squadRef(view, squad.id)} /> })}</div> : null}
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

interface Gift {
  tag: Tag;
  n: number;
  to: 'squad' | 'foe';
}

interface Station {
  tile: number;
  label: string;
  pin?: number;
  step?: RouteStep;
  gifts: Gift[];
}

function stations(p: SortiePreview | null, anchors: number[], view: View): { stops: Station[]; gaps: RouteStep[][] } {
  const pin = (tile: number) => (anchors.includes(tile) ? anchors.indexOf(tile) + 1 : undefined);
  if (!p?.ok || !p.steps.length) {
    return { stops: anchors.map((tile) => ({ tile, label: view.tiles[tile]?.ref.name ?? '', pin: pin(tile), gifts: [] })), gaps: [] };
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
      stops.push({ tile: s.tile, label: s.tile_ref.name, pin: pin(s.tile), step: s, gifts });
      gaps.push(gap);
      gap = [];
      foe = new Map();
    } else if (s.passed?.length || s.healed) {
      gap.push(s);
    }
  }
  return { stops, gaps };
}

function RouteStrip({ focus }: { focus: SortiePreview | null }) {
  const { view, plan, setPlan } = useCtx();
  const g = useGlossary();
  const p = plan!;
  const { stops, gaps } = useMemo(() => stations(focus, p.anchors, view), [focus, p.anchors, view]);
  const sel = stops.find((s) => s.tile === p.sel) ?? null;
  const pick = (tile: number) => setPlan({ ...p, sel: p.sel === tile ? undefined : tile });
  const remove = (tile: number) => setPlan({ ...p, anchors: p.anchors.filter((x) => x !== tile), sel: undefined });
  const foeTags = (tile: number): Tag[] => [...new Set((g.tiles.find((x) => x.tile === tile)?.tags ?? []).filter((x) => x.from === 'foe' || x.from === 'weather').map((x) => x.tag))];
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
                <TileLink r={x.tile_ref} tile={x.tile} />
                {x.passed?.map((r) => (
                  <ReactionChip key={r.id} r={r.ref} term={r.ref.term} name={r.ref.name} />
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
                <ReactionChip key={j} r={r.ref} n={r.n} known={r.known} second={r.second} plain={r.plain} />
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
          <TileLink tile={sel.tile} />
          {foeTags(sel.tile).map((x) => (
            <TagChip key={x} tag={x} />
          ))}
          {sel.step?.reactions?.map((r, j) => (
            <ReactionChip key={j} r={r.ref} n={r.n} known={r.known} second={r.second} plain={r.plain} />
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

export function startPlan(setPlan: (p: Plan | null) => void, s: SquadView, tile?: number) {
  setPlan({ squad: s.id, anchors: tile !== undefined ? [tile] : loopAnchors(s) });
}
