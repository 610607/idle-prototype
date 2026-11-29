import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import type { Game } from '../engine/client';
import { t, tn } from '../i18n';
import { Icon } from '../icons';
import type { Bounds, Command, View } from '../types';
import { ReportSheet } from './BattleReport';
import { Board, WASH } from './Board';
import { ConfirmDialog, fmtClock, fmtElapsed, fmtIncome, GameCtx, OUTCOME_NAMES, RES_KEYS, RES_NAMES, shows, SQUAD_HEX, useCtx, type ConfirmAsk, type Ctx, type RouteEdit, type Sheet, type WorkTab } from './common';
import { fx, FxLayer, Gauge } from './Fx';
import { ChapterEndDialog, DistrictsPanel, HintLine, HQPanel, LogLine, NowRow, RecordsPanel, RosterPanel, SquadsPanel, TideStrip } from './Panels';
import { Archive, ResearchPanel } from './Research';
import { CandidateSheet, DistrictSheet, OpSheet, SquadSheet, TideSheet } from './Sheets';
import { TilePanel } from './TileSheet';

/** The tabs under the squads. Each shows only once it has something unlocked to show. */
type Lower = Exclude<WorkTab, 'squads'>;
const LOWER: { id: Lower; name: string; icon: string; shown: (v: View) => boolean }[] = [
  // One operative is already on the squad card; the roster earns its tab with a second, or hiring.
  { id: 'roster', name: t('app.tab.roster'), icon: 'roster', shown: (v) => v.operatives.length > 1 || !!v.candidates || !!v.inventory },
  { id: 'districts', name: t('app.tab.districts'), icon: 'trust', shown: (v) => v.districts.some((d) => d.owned) && (shows(v, 'policy') || shows(v, 'customize') || !v.pace) },
  { id: 'research', name: t('app.tab.research'), icon: 'trait-book', shown: (v) => !!v.research },
  { id: 'hq', name: t('app.tab.hq'), icon: 'org', shown: () => true },
];

/** Phones show one of these at a time; wide screens show the map, the squads and a tab together. */
type MobileView = 'map' | 'squads' | 'lower';

function sameSheet(a: Sheet, b: Sheet): boolean {
  if (a.kind !== b.kind) return false;
  switch (a.kind) {
    case 'tile':
      return a.tile === (b as typeof a).tile;
    case 'op':
      return a.op === (b as typeof a).op;
    case 'candidate':
      return a.candidate === (b as typeof a).candidate;
    case 'district':
      return a.district === (b as typeof a).district;
    case 'squad':
      return a.squad === (b as typeof a).squad;
    case 'tide':
      return true;
    case 'report':
      return a.title === (b as typeof a).title;
  }
}

/** Redraw and save intervals in ms: a fixed map's pace counts in seconds (a fight takes about five),
 *  so it redraws every tick and saves often; a random map keeps the slow hourly rhythm. */
function intervals(view: View): { redraw: number; save: number } {
  return view.pace ? { redraw: 1000, save: 3000 } : { redraw: 5000, save: 10_000 };
}

/** What got better between two views, shown as it happens: loot flying home from a won trip, and a
 *  banner for each unlock (密室 records come as unlock lines), department and recruit. Runs before the new view renders,
 *  so the gauges know which gains are still in the air. */
function celebrate(prev: View, next: View) {
  if (prev.phase !== 'active' || next.phase !== 'active') return;
  const hq = next.tiles.find((x) => x.terrain === 'hq')?.i;
  for (const s of next.squads) {
    const p = prev.squads.find((x) => x.id === s.id);
    const last = s.last;
    if (!last || !p || p.last?.end === last.end) continue;
    const items = RES_KEYS.filter((k) => (last.loot[k] ?? 0) > 0).map((k) => ({ res: k, n: last.loot[k]! }));
    const from = last.results[last.results.length - 1]?.tile ?? last.walked[last.walked.length - 1] ?? hq;
    if (items.length && from !== undefined) fx.emit({ kind: 'fly', tile: from, items });
  }
  const seen = prev.events[0]?.id ?? -1;
  const fresh = next.events.filter((e) => e.id > seen);
  for (const e of [...fresh].reverse()) {
    if (e.kind === 'unlock') {
      // A department's founding comes as an unlock line too: its own banner below says it.
      if (next.departments.some((d) => d.founded && e.text.includes(d.name) && !prev.departments.find((x) => x.id === d.id)?.founded)) continue;
      const goal = prev.next?.find((n) => e.text.includes(n.name));
      fx.emit({ kind: 'banner', text: e.text, sub: goal?.hint, icon: 'unlock', tone: 'unlock' });
    } else if (e.kind === 'core' || e.kind === 'special' || e.kind === 'drop' || e.kind === 'contiguous') {
      fx.emit({ kind: 'banner', text: e.text, icon: e.kind === 'drop' ? 'equip' : e.kind === 'core' ? 'sp-core' : 'star', tone: 'good' });
    }
  }
  for (const d of next.departments)
    if (d.founded && !prev.departments.find((x) => x.id === d.id)?.founded) fx.emit({ kind: 'banner', text: t('fx.dept', { name: d.name }), sub: d.desc, icon: 'org', tone: 'good' });
  for (const o of next.operatives)
    if (!prev.operatives.some((x) => x.id === o.id)) fx.emit({ kind: 'banner', text: t('fx.recruit', { name: o.name }), sub: o.class_name, icon: o.icon, tone: 'good' });
}

export function App({ game, onRestart }: { game: Game; onRestart: () => void }) {
  const [view, setView] = useState<View>(() => game.view());
  const [now, setNow] = useState(() => game.now());
  const [mv, setMv] = useState<MobileView>('map');
  const [lower, setLower] = useState<Lower>('hq');
  const [pages, setPages] = useState<Sheet[]>([]);
  const [tileSel, setTileSel] = useState<number | null>(null);
  const [ask, setAsk] = useState<ConfirmAsk | null>(null);
  const [toastMsg, setToast] = useState<{ text: string; error: boolean } | null>(null);
  const [routeEdit, setRouteEdit] = useState<RouteEdit | null>(null);
  const [focusTile, setFocusTile] = useState<number | null>(null);
  const lastRefresh = useRef(0);
  const viewRef = useRef(view);
  const workRef = useRef<HTMLDivElement>(null);

  const refresh = useCallback(() => {
    const next = game.view();
    celebrate(viewRef.current, next);
    viewRef.current = next;
    setView(next);
    lastRefresh.current = Date.now();
  }, [game]);

  // Clock: advance the engine every second; rebuild the view when something happened, or at the
  // map's redraw interval; save at its save interval.
  const fixed = !!view.pace;
  useEffect(() => {
    const every = intervals(game.view());
    const id = window.setInterval(() => {
      const n = game.tick();
      setNow(game.now());
      if (n > 0 || Date.now() - lastRefresh.current >= every.redraw - 50) refresh();
    }, 1000);
    const save = window.setInterval(() => game.persist(), every.save);
    const onHide = () => game.persist();
    const onShow = () => {
      if (document.visibilityState === 'visible') {
        const n = game.tick();
        refresh();
        if (n > 0) toast(t('app.away', { n }));
      } else onHide();
    };
    document.addEventListener('visibilitychange', onShow);
    window.addEventListener('pagehide', onHide);
    return () => {
      window.clearInterval(id);
      window.clearInterval(save);
      document.removeEventListener('visibilitychange', onShow);
      window.removeEventListener('pagehide', onHide);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [game, refresh, fixed]);

  useEffect(() => {
    if (focusTile === null) return;
    const id = window.setTimeout(() => setFocusTile(null), 4000);
    return () => window.clearTimeout(id);
  }, [focusTile]);

  const toast = useCallback((text: string, error = false) => {
    setToast({ text, error });
    window.setTimeout(() => setToast((t) => (t && t.text === text ? null : t)), error ? 4200 : 2600);
  }, []);

  const run = useCallback(
    (cmd: Command, okText?: string) => {
      const ack = game.command(cmd);
      if (!ack.ok) toast(ack.error ?? t('app.cannot'), true);
      else if (okText) toast(okText);
      refresh();
      return ack.ok;
    },
    [game, refresh, toast],
  );

  const selectTile = useCallback((i: number | null) => {
    setTileSel(i);
    // On phones a tile's actions sit under the map: go there.
    if (i !== null) {
      setMv('map');
      setPages([]);
    }
  }, []);

  const open = useCallback(
    (s: Sheet | null, reset?: boolean) => {
      // A tile is not a page: its actions show under the map.
      if (s?.kind === 'tile') return selectTile(s.tile);
      setPages((st) => {
        if (!s) return [];
        if (reset) return [s];
        const top = st[st.length - 1];
        return top && sameSheet(top, s) ? st : [...st, s];
      });
    },
    [selectTile],
  );
  // Dev builds only: lets scripts/text_dump.mjs open every sheet.
  useEffect(() => {
    if (import.meta.env.DEV) Object.assign(window, { __idle: { open, game, view: () => game.view(), refresh } });
  }, [open, game, refresh]);
  const popTo = useCallback(
    (n: number) => {
      setPages((st) => st.slice(0, n));
      refresh();
    },
    [refresh],
  );
  const back = useCallback(() => {
    setPages((st) => st.slice(0, -1));
    refresh();
  }, [refresh]);

  // New page: start at its top.
  useEffect(() => {
    workRef.current?.scrollTo({ top: 0 });
  }, [pages.length]);

  // Debug skip changes time; refresh after any toast-producing action in HQ.
  useEffect(() => {
    refresh();
  }, [toastMsg, refresh]);

  // A selected tile that left the board (a new map) is dropped.
  useEffect(() => {
    if (tileSel !== null && (view.phase !== 'active' || !view.tiles[tileSel])) setTileSel(null);
  }, [tileSel, view.phase, view.tiles]);

  const top = pages[pages.length - 1];
  // What is outlined on the map: the selected tile, or where the open operative stands guard.
  const selectedTile = useMemo(() => {
    if (tileSel !== null) return tileSel;
    if (top?.kind === 'op') {
      const a = view.operatives.find((o) => o.id === top.op)?.assignment;
      if (a?.t === 'garrison') return a.tile;
    }
    return null;
  }, [tileSel, top, view.operatives]);

  const lowers = LOWER.filter((x) => x.shown(view));
  // A tab that is not there (yet) falls back to the first one that is.
  const lowerTab: Lower = lowers.some((x) => x.id === lower) ? lower : lowers[0]!.id;
  const tabName = mv === 'lower' ? lowers.find((x) => x.id === lowerTab)!.name : t('panels.squads.title');

  const goTab = useCallback((x: WorkTab) => {
    setPages([]);
    if (x === 'squads') setMv('squads');
    else {
      setLower(x);
      setMv('lower');
    }
  }, []);
  const restart = useCallback(() => {
    setAsk({
      title: t('app.restart.title'),
      body: t('app.restart.body'),
      ok: t('app.restart.ok'),
      danger: true,
      onOk: onRestart,
    });
  }, [onRestart]);
  const ctx: Ctx = useMemo(
    () => ({ game, view, now, open, pages, popTo, selectedTile, selectTile, confirm: setAsk, run, toast, routeEdit, setRouteEdit, focusTile, setFocusTile, tabName, goTab, restart }),
    [game, view, now, open, pages, popTo, selectedTile, selectTile, run, toast, routeEdit, focusTile, tabName, goTab, restart],
  );

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return;
      if (ask) setAsk(null);
      else if (pages.length) back();
      else if (routeEdit) setRouteEdit(null);
      else if (tileSel !== null) setTileSel(null);
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [ask, pages.length, back, routeEdit, tileSel]);

  const alerts = view.pending.filter((p) => p.kind === 'alert' || p.kind === 'defend').length;
  const badge = (x: 'map' | 'squads' | Lower) => {
    if (x === 'map' && view.pending.length) return <span className={'badge' + (alerts ? '' : ' ink')}>{view.pending.length}</span>;
    if (x === 'roster' && view.candidates?.length) return <span className="badge ink">{view.candidates.length}</span>;
    if (x === 'districts') {
      const n = view.districts.filter((d) => d.policy_unlocked && !d.policy).length;
      return n ? <span className="badge ink">{n}</span> : null;
    }
    if (x === 'research') {
      const r = view.research;
      if (!r) return null;
      if (r.offers.length) return <span className="badge ink">{r.offers.length}</span>;
      return r.affordable && r.left ? <span className="badge ink">!</span> : null;
    }
    if (x === 'hq' && view.phase === 'active') {
      // A department to found, a task to hand in, or a breakthrough the player can pay for.
      if (view.departments.some((d) => d.can_found) || view.tasks?.open.some((k) => k.done) || view.armory?.some((a) => a.next === 'breakthrough' && a.affordable))
        return <span className="badge hazard">!</span>;
    }
    return null;
  };
  // Phones show one column at a time: the map while editing a route, a page when one is open.
  const mobileView = routeEdit ? 'map' : pages.length ? 'page' : mv;
  const nav: { id: 'map' | 'squads' | Lower; name: string; icon: string }[] = [
    { id: 'map', name: t('app.tab.map'), icon: 'map' },
    { id: 'squads', name: t('panels.squads.title'), icon: 'squad' },
    ...lowers,
  ];

  return (
    <GameCtx.Provider value={ctx}>
      <div className="app">
        <TopBar />
        {view.phase === 'choosing_map' ? (
          <MapChoice />
        ) : (
          <div className="main" data-mv={mobileView}>
            <div className="map-col">
              <HintLine />
              <NowRow />
              <Board />
              {routeEdit ? <RouteEditor /> : null}
              {tileSel !== null && !routeEdit && view.tiles[tileSel] ? <TilePanel key={tileSel} tile={tileSel} onClose={() => setTileSel(null)} /> : null}
              {/* Phones: the log sits under the map; wide screens keep it at the foot of the workspace. */}
              <div className="log-slot m-only">
                <LogLine />
              </div>
            </div>
            <div className="work">
              {/* Phones show one column at a time: the hint follows the player into the workspace. */}
              <div className="work-hint">
                <HintLine compact />
              </div>
              <div className="work-body" ref={workRef}>
                {pages.length === 0 ? (
                  <>
                    <div className="pane squads-pane">
                      <SquadsPanel />
                      {/* The surge forecast sits with the squads, leaving the map column its height. */}
                      {view.threat ? <TideStrip /> : null}
                    </div>
                    <div className="lower">
                      <div className="work-tabs" role="tablist">
                        {lowers.map((x) => (
                          <button key={x.id} className="tab" role="tab" aria-selected={lowerTab === x.id} onClick={() => goTab(x.id)}>
                            <Icon id={x.icon} /> {x.name}
                            {badge(x.id)}
                          </button>
                        ))}
                      </div>
                      <div className="pane">
                        {lowerTab === 'roster' ? <RosterPanel /> : lowerTab === 'districts' ? <DistrictsPanel /> : lowerTab === 'research' ? <ResearchPanel /> : <HQPanel />}
                      </div>
                    </div>
                  </>
                ) : null}
                {pages.map((s, k) => (
                  // Lower pages stay mounted (hidden) so going back keeps their state.
                  <div key={k} style={{ display: k === pages.length - 1 ? 'contents' : 'none' }}>
                    <SheetHost sheet={s} onClose={back} />
                  </div>
                ))}
              </div>
              <div className="log-slot d-only">
                <LogLine />
              </div>
            </div>
            <nav className="bottom-nav">
              {nav.map((x) => (
                <button
                  key={x.id}
                  aria-selected={mobileView === 'map' ? x.id === 'map' : mobileView === 'squads' ? x.id === 'squads' : mobileView === 'lower' ? x.id === lowerTab : false}
                  onClick={() => (x.id === 'map' ? (setMv('map'), setPages([])) : goTab(x.id))}
                >
                  <Icon id={x.icon} />
                  {x.name}
                  {badge(x.id)}
                </button>
              ))}
            </nav>
          </div>
        )}
      </div>
      <ChapterEndDialog />
      <FxLayer />
      {ask ? <ConfirmDialog ask={ask} onDone={() => setAsk(null)} /> : null}
      {toastMsg ? (
        <div className={'toast' + (toastMsg.error ? ' error' : '')} role="status">
          <Icon id={toastMsg.error ? 'warn' : 'check'} />
          {toastMsg.text}
        </div>
      ) : null}
    </GameCtx.Provider>
  );
}

function SheetHost({ sheet, onClose }: { sheet: Sheet; onClose: () => void }) {
  switch (sheet.kind) {
    case 'tile':
      // Tiles open under the map (App.open); kept for the type.
      return null;
    case 'op':
      return <OpSheet key={sheet.op} op={sheet.op} onClose={onClose} />;
    case 'candidate':
      return <CandidateSheet candidate={sheet.candidate} onClose={onClose} />;
    case 'district':
      return <DistrictSheet district={sheet.district} onClose={onClose} />;
    case 'report':
      return <ReportSheet title={sheet.title} load={sheet.load} onClose={onClose} />;
    case 'squad':
      return <SquadSheet squad={sheet.squad} onClose={onClose} />;
    case 'tide':
      return <TideSheet onClose={onClose} />;
  }
}

function TopBar() {
  const { view, now, game, restart } = useCtx();
  // While systems are still locked (the tutorial), a stock shows once there is any or it comes in,
  // as on the text board; scrap always shows. Medicine sits with the squads, next to the 用药线.
  const sparse = !!view.locked?.length;
  const land = view.tiles.filter((x) => x.owned).length;
  return (
    <header className="topbar">
      <span className="brand">
        <span className="stamp">{t('app.brand.stamp')}</span>
        <h1>{t('app.brand.name')}</h1>
        <span className="cycle">
          {view.pace && view.phase === 'active' ? t('app.map_tutorial') : t('app.cycle', { n: view.cycle })}
          {view.modifier ? ` · ${view.modifier[1]}` : ''}
        </span>
      </span>
      {view.phase === 'active' ? (
        <div className="res">
          <Gauge value={land} res="land" className="res-item land" title={t('app.res.land')}>
            <Icon id="garrison" />
            <span className="num">{land}</span>
          </Gauge>
          {RES_KEYS.map((k, i) => {
            if (k === 'medicine') return null;
            const cap = game.balance.storage_cap[k] ?? 0;
            const have = view.resources[k] ?? 0;
            if (sparse && k !== 'scrap' && !have && !view.income[i]) return null;
            const full = have >= cap;
            return (
              <Gauge key={k} value={have} res={k} className={'res-item' + (full ? ' bad' : '')} title={full ? t('app.res.full', { name: RES_NAMES[k], cap }) : RES_NAMES[k]}>
                <Icon id={`res-${k}`} />
                <span className="num">{full ? `${have}/${cap}` : have}</span>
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
          {view.self_sufficient && view.threat ? (
            <span className="chip good" title={t('app.res.self_sufficient_hint')}>
              {t('app.res.self_sufficient')}
            </span>
          ) : null}
        </div>
      ) : null}
      <span className="clock">
        {game.offset ? <span className="chip warn">{t('app.fast_forward', { h: Math.round(game.offset / 3600) })}</span> : null}
        <button className="btn ghost small restart" onClick={restart} title={t('app.restart.hint')}>
          {t('app.restart.button')}
        </button>
        {/* A fixed map counts from its start in seconds; a random map shows the time of day. */}
        <span className="readout" title={view.pace && view.phase === 'active' ? t('app.elapsed') : undefined}>
          <Icon id="clock" />
          <span className="num">{view.pace && view.phase === 'active' ? fmtElapsed(now - view.started_at) : fmtClock(now)}</span>
        </span>
      </span>
    </header>
  );
}

function RouteEditor() {
  const { game, view, routeEdit, setRouteEdit, run } = useCtx();
  const edit = routeEdit!;
  const si = view.squads.findIndex((s) => s.id === edit.squad);
  const squad = view.squads[si]!;
  const preview = useMemo(() => (edit.route.length ? game.previewRoute(edit.squad, edit.route) : null), [game, edit]);
  return (
    <div className="route-mode-banner" style={{ ['--route-color' as string]: SQUAD_HEX[si] }}>
      <Icon id="route" />
      <div className="grow">
        <div>{tn('app.route.banner', { squad: <b style={{ color: SQUAD_HEX[si] }}>{squad.name}</b> })}</div>
        <div className="small">
          {edit.route.length ? edit.route.map((i) => view.tiles[i]!.label).join(' → ') : <span className="faint">{t('app.route.empty')}</span>}
        </div>
        {preview ? (
          preview.ok ? (
            <div className="small">
              {t('app.route.preview')}
              {preview.stopped !== undefined ? (
                <b className="warn">{t('app.route.turns_back')}</b>
              ) : (
                <b className={preview.outcome === 'victory' ? 'good' : 'bad'}>{OUTCOME_NAMES[preview.outcome ?? 'victory']}</b>
              )}
              {preview.steps
                .filter((s) => s.fought)
                .map((s) => (
                  <span key={s.tile} className={s.outcome === 'victory' ? 'good' : 'bad'}>
                    {' '}
                    {s.label}
                    {s.outcome === 'victory' ? '✓' : '✗'}
                  </span>
                ))}
              <span className="muted">{preview.seconds !== undefined ? t('app.route.seconds', { n: preview.seconds }) : t('app.route.minutes', { n: preview.minutes })}</span>
              {preview.low_hp ? (
                <div className="warn">{t('app.route.low_hp')}</div>
              ) : preview.stopped !== undefined ? (
                <div className="warn">{t('app.route.stops', { tile: view.tiles[preview.stopped]!.label, outcome: OUTCOME_NAMES[preview.outcome ?? 'emergency'] })}</div>
              ) : null}
            </div>
          ) : (
            <div className="small bad">{preview.error}</div>
          )
        ) : null}
      </div>
      <button
        className="btn primary small"
        disabled={!!preview && !preview.ok}
        onClick={() => {
          if (run({ cmd: 'set_route', squad: edit.squad, route: edit.route }, t('app.route.saved', { squad: squad.name }))) setRouteEdit(null);
        }}
      >
        {t('app.route.save')}
      </button>
      <button className="btn small" onClick={() => setRouteEdit({ ...edit, route: [] })}>
        {t('app.route.clear')}
      </button>
      <button className="btn small ghost" onClick={() => setRouteEdit(null)}>
        {t('app.route.cancel')}
      </button>
    </div>
  );
}

function MapChoice() {
  const { view, run } = useCtx();
  return (
    <div className="work-body">
      <div className="pane" style={{ maxWidth: 1200, margin: '0 auto', width: '100%' }}>
        <div>
          <h2 style={{ fontSize: 26 }}>{t('app.choose.title', { n: view.cycle })}</h2>
          <p className="muted">{t('app.choose.intro')}</p>
        </div>
        <RecordsPanel />
        <div className="mapchoice">
          {view.previews.map((p) => (
            <div key={p.index} className="card rivet stack">
              <MiniMap barriers={p.barriers} />
              <h3 style={{ fontSize: 18 }}>{p.modifier_name}</h3>
              <div className="small muted">{p.modifier_desc}</div>
              <div className="small">
                {tn('app.choose.stats', {
                  rifts: <span className="num">{p.rifts}</span>,
                  specials: <span className="num">{p.specials}</span>,
                  districts: <span className="num">{p.districts}</span>,
                })}
              </div>
              <button className="btn primary" onClick={() => run({ cmd: 'choose_map', index: p.index }, t('app.choose.go'))}>
                {t('app.choose.pick')}
              </button>
            </div>
          ))}
        </div>
        {view.research?.library.length ? <Archive /> : null}
        <HQPanel />
      </div>
    </div>
  );
}

function MiniMap({ barriers, bounds }: { barriers: number[]; bounds?: Bounds }) {
  const N = 15;
  const s = 8;
  // A fixed map's rectangle only (random previews use the whole board).
  const b = bounds ?? { x: 0, y: 0, w: N, h: N };
  return (
    <svg viewBox={`${b.x * s} ${b.y * s} ${b.w * s} ${b.h * s}`} style={{ width: '100%', maxWidth: 180, alignSelf: 'center' }} shapeRendering="crispEdges">
      <rect width={N * s} height={N * s} fill="var(--map-bg)" />
      {Array.from({ length: N * N }, (_, i) => (
        <rect key={i} x={(i % N) * s} y={Math.floor(i / N) * s} width={s - 1} height={s - 1} fill={WASH[(Math.floor((i % N) / 5) + Math.floor(i / N / 5) * 3) % WASH.length]} opacity={0.35} />
      ))}
      {barriers.map((i) => (
        <rect key={'b' + i} x={(i % N) * s} y={Math.floor(i / N) * s} width={s - 1} height={s - 1} fill="var(--map-barrier-hi)" />
      ))}
      <rect x={7 * s} y={7 * s} width={s - 1} height={s - 1} fill="var(--hazard)" />
    </svg>
  );
}
