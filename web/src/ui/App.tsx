import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { gameOf, sameGame, type Game } from '../engine/client';
import { t, tn, type Key } from '../i18n';
import { board } from '../board';
import { resKeys } from '../resources';
import { Icon } from '../icons';
import type { Bounds, Command, View } from '../types';
import { ReportSheet } from './BattleReport';
import { Board } from './Board';
import { awaySummary, ConfirmDialog, GameCtx, RefCtx, shows, SQUAD_HEX, useCtx, type Away, type ConfirmAsk, type Ctx, type RefCtxValue, type Sheet, type WorkTab } from './common';
import { PlanBar, planView, type Plan } from './Plan';
import { fx, FxLayer, NoticeArea, STREAK_STEPS, streakSeen, streaks } from './Fx';
import { tierOf } from './payoff';
import { clearNotices, closePopovers, notify, useLayer } from './layers';
import { BuildPanel, PlaceBanner } from './Build';
import { LensBar, lensAvailable, useDistrictLensOn } from './Lens';
import { DistrictsPanel, HQPanel, OutPanel } from './Panels';
import { setLookingHome, SkirmishScreen, useLookingHome } from './Skirmish';
import { Archive, ResearchPanel } from './Research';
import { CandidateSheet, CharPage, DistrictSheet, OpSheet, SquadSheet, TideSheet } from './Sheets';
import { DebugLayer } from './Debug';
import { ColumnNav, Dock, Overview, Pills, TaskFlash, useWide, type NavId } from './Shell';
import { PickSheet, TeamPage } from './Team';
import { cardRef, RefChip, Said, TermSheet, useGlossary } from './Term';

/** The tabs under the squads. Each shows only once it has something unlocked to show. */
type Lower = Exclude<WorkTab, 'squads' | 'roster'>;
/** One operative is already on the squad card; the roster joins the squads' sheet with a second, or hiring. */
const rosterShown = (v: View) => v.operatives.length > 1 || !!v.candidates || !!v.inventory;
// 界面结构 N1（设计者 12-06，#335）：底栏 地图·队伍·营造·研究·出门。总部拆开：部门（id 仍是 'hq'：
// 部门、接下来能解锁、组织等级、规章）并进营造；研究单独一个键；出门是任务板。
const outShown = (v: View) => v.phase === 'active' && !!v.missions && shows(v, 'missions');
const LOWER: { id: Lower; name: string; icon: string; shown: (v: View) => boolean }[] = [
  { id: 'build', name: t('app.tab.build'), icon: 'housing', shown: (v) => !!v.facilities },
  { id: 'districts', name: t('app.tab.districts'), icon: 'trust', shown: (v) => v.districts.some((d) => d.owned) && (shows(v, 'policy') || shows(v, 'district') || shows(v, 'customize') || !v.pace) },
  { id: 'hq', name: t('app.tab.depts'), icon: 'org', shown: () => true },
  { id: 'research', name: t('app.tab.research'), icon: 'trait-book', shown: (v) => !!v.research },
  { id: 'out', name: t('app.tab.out'), icon: 'route', shown: outShown },
];

/** The bottom keys past the map and the squads: each folds some of the tabs above. */
const NAV_GROUPS: { name: Key; icon: string; tabs: Lower[] }[] = [
  { name: 'app.nav.city', icon: 'housing', tabs: ['build', 'districts', 'hq'] },
  { name: 'app.tab.research', icon: 'trait-book', tabs: ['research'] },
  { name: 'app.tab.out', icon: 'route', tabs: ['out'] },
];

/** A bottom key: where it goes (`id`) and the tabs it stands for (lit while one of them is open). */
export type NavItem = { id: NavId; name: string; icon: string; tabs: NavId[] };

/** A key's badge: the first of its tabs that has one. */
function navBadge(nav: NavItem[], id: NavId, badge: (x: NavId) => ReactNode): ReactNode {
  const item = nav.find((x) => x.id === id);
  for (const x of item?.tabs ?? [id]) {
    const b = badge(x);
    if (b) return b;
  }
  return null;
}

/** Phones show one of these at a time; wide screens show the map, the squads and a tab together. */
type MobileView = 'map' | 'squads' | 'lower';

function sameSheet(a: Sheet, b: Sheet): boolean {
  if (a.kind !== b.kind) return false;
  switch (a.kind) {
    case 'tile':
      return a.tile === (b as typeof a).tile;
    case 'op':
      return a.op === (b as typeof a).op;
    case 'char':
      return a.def === (b as typeof a).def;
    case 'candidate':
      return a.candidate === (b as typeof a).candidate;
    case 'district':
      return a.district === (b as typeof a).district;
    case 'squad':
      return a.squad === (b as typeof a).squad;
    case 'pick':
      return a.squad === (b as typeof a).squad && a.replace === (b as typeof a).replace;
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
  next.squads.forEach((s, si) => {
    // 出击节奏：一趟刚出发，路线从总部按拍亮到第一仗（没有仗就整条）。
    const trip = s.running;
    if (!trip || prev.squads.find((x) => x.id === s.id)?.running?.start === trip.start) return;
    const first = trip.results[0]?.tile;
    const upto = first !== undefined ? trip.walked.indexOf(first) : -1;
    const way = upto >= 0 ? trip.walked.slice(0, upto + 1) : trip.walked;
    fx.emit({ kind: 'trail', tiles: [...(hq !== undefined ? [hq] : []), ...way], color: SQUAD_HEX[si % SQUAD_HEX.length] });
  });
  for (const s of next.squads) {
    const p = prev.squads.find((x) => x.id === s.id);
    const last = s.last;
    if (!last || !p || p.last?.end === last.end) continue;
    // 连续出击：同一小队连赢几趟，到 3、5、10 趟时演出升档（总部那一格炸开，三档盖印）。
    // 一趟没打仗（巡逻、空跑）不算，也不打断。
    const fresh = last.results.length > 0 && last.end > (streakSeen.get(s.id) ?? -Infinity);
    streakSeen.set(s.id, Math.max(last.end, streakSeen.get(s.id) ?? -Infinity));
    const n = !fresh ? (streaks.get(s.id) ?? 0) : last.outcome === 'victory' ? (streaks.get(s.id) ?? 0) + 1 : 0;
    streaks.set(s.id, n);
    const step = fresh ? STREAK_STEPS[n] : undefined;
    if (step) {
      const text = t('fx.streak', { squad: s.ref.name, n });
      if (step < 3) fx.emit({ kind: 'banner', text, icon: 'star', tone: 'good' });
      fx.emit({ kind: 'moment', tier: step, tile: hq, text, icon: 'star' });
    }
    const items = resKeys().filter((k) => (last.loot[k] ?? 0) > 0).map((k) => ({ res: k, n: last.loot[k]! }));
    // 战利品打赢时已经跳到小队身上（Fight.tsx），回到家从总部（小队所在）飞进资源牌。
    const from = hq ?? last.results[last.results.length - 1]?.tile ?? last.walked[last.walked.length - 1];
    if (items.length && from !== undefined) fx.emit({ kind: 'fly', tile: from, items });
  }
  const seen = prev.events[0]?.id ?? -1;
  const fresh = next.events.filter((e) => e.id > seen);
  for (const e of [...fresh].reverse()) {
    // 爽点演出按级别分档（payoff.ts）：横幅照旧，二档起横幅换成大号，三档改由全屏一刻说出这句话。
    const tier = tierOf(e);
    const icon = e.kind === 'unlock' ? 'unlock' : e.kind === 'drop' ? 'equip' : e.kind === 'core' ? 'sp-core' : 'star';
    let bannered = tier === 3;
    if (e.kind === 'unlock') {
      // A department's founding comes as an unlock line too: its own banner below says it.
      if (next.departments.some((d) => d.founded && e.text.includes(d.ref.name) && !prev.departments.find((x) => x.id === d.id)?.founded)) continue;
      const goal = prev.next?.find((n) => e.text.includes(n.ref.name));
      if (!bannered) fx.emit({ kind: 'banner', text: e.text, sub: goal?.hint, icon, tone: tier === 2 ? 'big' : 'unlock' });
      bannered = true;
    } else if (e.kind === 'core' || e.kind === 'special' || e.kind === 'drop' || e.kind === 'contiguous') {
      if (!bannered) fx.emit({ kind: 'banner', text: e.text, icon, tone: tier === 2 ? 'big' : 'good' });
      bannered = true;
    }
    if (tier === 2 && !bannered) fx.emit({ kind: 'banner', text: e.text, icon, tone: 'big' });
    // 头一回认出一个名字（反应进图鉴，或家开局里白话换成真名）：横幅说一声，不然只是字悄悄变了（12-06 试玩）
    if (!bannered && (e.key === 'event.codex_lit' || e.key === 'event.name_lit')) {
      fx.emit({ kind: 'banner', text: e.text, icon: 'star', tone: 'good' });
      bannered = true;
    }
    if (tier !== 0) fx.emit({ kind: 'moment', tier, tile: e.tile, text: e.text, icon });
  }
  for (const d of next.departments)
    if (d.founded && !prev.departments.find((x) => x.id === d.id)?.founded) fx.emit({ kind: 'banner', text: t('fx.dept', { name: d.ref.name }), sub: d.desc, icon: 'org', tone: 'good' });
  for (const o of next.operatives)
    if (!prev.operatives.some((x) => x.id === o.id)) fx.emit({ kind: 'banner', text: t('fx.recruit', { name: o.ref.name }), sub: o.class_ref.name, icon: o.ref.icon ?? '', tone: 'good' });
}

/** 预测分片（#354）：一帧里最多算这么久，留出画面和输入的时间。 */
const TIDE_FRAME_MS = 8;
/** 每片大约算这么久；片数按耗时自调。 */
const TIDE_PIECE_MS = 4;
/** 第一片推进的游戏秒数。 */
const TIDE_SLICE_START = 600;

export function App({ game, onRestart }: { game: Game; onRestart: () => void }) {
  const [view, setView] = useState<View>(() => game.view());
  const [now, setNow] = useState(() => game.now());
  const [mv, setMv] = useState<MobileView>('map');
  const [placing, setPlacing] = useState<string | null>(null);
  const [lower, setLower] = useState<Lower>('hq');
  const [pages, setPages] = useState<Sheet[]>([]);
  const [tileSel, setTileSel] = useState<number | null>(null);
  const [ask, setAsk] = useState<ConfirmAsk | null>(null);
  const [plan, setPlan] = useState<Plan | null>(null);
  // 街区镜头 (Lens.tsx): its bar takes the place of the tile's bar under the map.
  const districtLens = useDistrictLensOn() && lensAvailable(view);
  const [focusTile, setFocusTile] = useState<number | null>(null);
  const [flySeq, setFlySeq] = useState(0);
  const [matterTile, setMatterTile] = useState<number | null>(null);
  const [away, setAway] = useState<Away | null>(() => (game.left ? awaySummary(game.left, game.view()) : null));
  const clearAway = useCallback(() => setAway(null), []);
  const lastRefresh = useRef(0);
  const viewRef = useRef(view);
  const workRef = useRef<HTMLDivElement>(null);

  // 敌袭预测分几帧算（#354）：命令之后先用上一张预测画出来，新的在帧与帧之间算完再补一张视图。
  const tideTimer = useRef<number | null>(null);
  const tideFrame = useRef<number | null>(null);
  const tideSecs = useRef(TIDE_SLICE_START);
  const refreshRef = useRef<() => void>(() => {});
  const pumpTide = useCallback(() => {
    if (tideTimer.current !== null) return;
    const slice = () => {
      tideTimer.current = null;
      const start = performance.now();
      let done = false;
      while (!done && performance.now() - start < TIDE_FRAME_MS) {
        const s = performance.now();
        done = game.tideWork(tideSecs.current);
        const ms = performance.now() - s;
        // 每片的游戏秒数按上一片的耗时调，让一片大约花 TIDE_PIECE_MS。
        if (ms > 0.5) tideSecs.current = Math.max(60, Math.min(43200, Math.round((tideSecs.current * TIDE_PIECE_MS) / ms)));
      }
      if (done) refreshRef.current();
      else tideTimer.current = window.setTimeout(slice, 0);
    };
    // 第一片等这一帧画出来再算：按下的结果先上屏。
    if (tideFrame.current !== null) return;
    tideFrame.current = window.requestAnimationFrame(() => {
      tideFrame.current = null;
      tideTimer.current = window.setTimeout(slice, 0);
    });
  }, [game]);
  useEffect(
    () => () => {
      if (tideTimer.current !== null) window.clearTimeout(tideTimer.current);
      if (tideFrame.current !== null) window.cancelAnimationFrame(tideFrame.current);
      tideFrame.current = null;
      tideTimer.current = null;
    },
    [game],
  );

  const refresh = useCallback(() => {
    const next = game.viewQuick();
    if (next.tide_pending) pumpTide();
    // Another game loaded in place (a scene, an imported save): its recruits and unlocks are not news.
    if (sameGame(viewRef.current, next)) celebrate(viewRef.current, next);
    else {
      streaks.clear();
      streakSeen.clear();
    }
    viewRef.current = next;
    setView(next);
    lastRefresh.current = Date.now();
  }, [game, pumpTide]);
  refreshRef.current = refresh;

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
        const left = viewRef.current;
        const n = game.tick();
        refresh();
        const sum = awaySummary(left, viewRef.current);
        if (sum) setAway(sum);
        else if (n > 0) toast(t('app.away', { n }));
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
  }, [focusTile, flySeq]);

  const toast = useCallback(
    (text: string, error = false) => {
      notify({ kind: 'toast', text, icon: error ? 'warn' : 'check', tone: error ? 'error' : 'ok' });
      // Debug skips change time: whatever said something, the view follows.
      refresh();
    },
    [refresh],
  );
  // Another game, a new cycle or a new map: last round's notices do not stay on the new screen.
  useEffect(() => clearNotices(), [gameOf(view), view.phase, view.cycle]); // eslint-disable-line react-hooks/exhaustive-deps

  // 按下先画反馈、结果后到（#356）：命令当场执行（调用方要它的成败），按下引起的变化（关面板、
  // 提示条）当帧画出来；新视图等这一帧画完再取，取视图和整页重画不压住按下的反馈。
  const soonFrame = useRef<number | null>(null);
  const refreshSoon = useCallback(() => {
    if (soonFrame.current !== null) return;
    soonFrame.current = window.requestAnimationFrame(() => {
      soonFrame.current = window.setTimeout(() => {
        soonFrame.current = null;
        refresh();
      }, 0);
    });
  }, [refresh]);
  const run = useCallback(
    (cmd: Command, okText?: string) => {
      const ack = game.command(cmd);
      if (!ack.ok) notify({ kind: 'toast', text: ack.error ?? t('app.cannot'), icon: 'warn', tone: 'error' });
      else if (okText) notify({ kind: 'toast', text: okText, icon: 'check', tone: 'ok' });
      refreshSoon();
      return ack.ok;
    },
    [game, refreshSoon],
  );

  const selectTile = useCallback((i: number | null) => {
    setTileSel(i);
    // On phones a tile's actions sit under the map: go there.
    if (i !== null) {
      setMv('map');
      setPages([]);
    }
  }, []);

  const flyToTile = useCallback((i: number) => {
    closePopovers();
    setTileSel(i);
    setMv('map');
    setPages([]);
    setPlan((p) => (p && p.anchors.includes(i) ? { ...p, sel: i } : p));
    setFocusTile(i);
    setFlySeq((n) => n + 1);
  }, []);

  const open = useCallback(
    (s: Sheet | null, reset?: boolean) => {
      // A tile is not a page: its actions show under the map.
      if (s?.kind === 'tile') return selectTile(s.tile);
      if (s) setMatterTile(null);
      setPages((st) => {
        if (!s) return [];
        if (reset) return [s];
        const top = st[st.length - 1];
        return top && sameSheet(top, s) ? st : [...st, s];
      });
    },
    [selectTile],
  );
  const navSnapRef = useRef<{ mv: MobileView; lower: Lower; pages: Sheet[]; tileSel: number | null } | null>(null);
  // Dev builds only: lets scripts/text_dump.mjs and audit/run.mjs open sheets and restore navigation.
  useEffect(() => {
    if (import.meta.env.DEV) {
      Object.assign(window, {
        __idle: {
          open,
          game,
          view: () => game.view(),
          refresh,
          snapNav: () => {
            navSnapRef.current = { mv, lower, pages, tileSel };
            return true;
          },
          restoreNav: () => {
            const s = navSnapRef.current;
            if (!s) return;
            setMv(s.mv);
            setLower(s.lower);
            setPages(s.pages);
            setTileSel(s.tileSel);
            setFocusTile(null);
            setMatterTile(null);
          },
        },
      });
    }
  }, [open, game, refresh, mv, lower, pages, tileSel]);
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

  // A selected tile that left the board (a new map) is dropped.
  useEffect(() => {
    if (tileSel !== null && (view.phase !== 'active' || !view.tiles[tileSel])) setTileSel(null);
  }, [tileSel, view.phase, view.tiles]);
  useEffect(() => {
    if (matterTile !== null && (view.phase !== 'active' || !!plan || !!placing || districtLens || !view.tiles[matterTile]?.matters?.length)) setMatterTile(null);
  }, [matterTile, view.phase, view.tiles, plan, placing, districtLens]);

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
  const tabName = mv === 'lower' ? lowers.find((x) => x.id === lowerTab)!.name : t('app.tab.team');

  const goTab = useCallback((x: WorkTab) => {
    setPages([]);
    setPlacing(null);
    setMatterTile(null);
    if (x === 'squads' || x === 'roster') setMv('squads');
    else {
      setLower(x);
      setMv('lower');
    }
  }, []);
  const toMap = useCallback(() => {
    setMv('map');
    setPages([]);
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
  // The plan's previews follow the game (health, stock, other squads' routes) as well as the taps.
  const planPreview = useMemo(() => planView(game, view, plan), [game, view.revision, view.time, plan]); // eslint-disable-line react-hooks/exhaustive-deps
  // A plan for a squad that is gone (or emptied) is dropped.
  useEffect(() => {
    if (plan && !view.squads.some((s) => s.id === plan.squad && s.members.length)) setPlan(null);
  }, [plan, view.squads]);
  const ctx: Ctx = useMemo(
    () => ({ game, view, now, open, pages, popTo, selectedTile, selectTile, confirm: setAsk, run, toast, plan, setPlan, planPreview, placing, setPlacing, away, clearAway, focusTile, setFocusTile, flySeq, flyToTile, matterTile, setMatterTile, tabName, goTab, toMap, restart }),
    [game, view, now, open, pages, popTo, selectedTile, selectTile, run, toast, plan, planPreview, placing, away, clearAway, focusTile, flySeq, flyToTile, matterTile, tabName, goTab, toMap, restart],
  );

  const refCtx: RefCtxValue = useMemo(() => ({ game, view, open, flyToTile }), [game, view, open, flyToTile]);

  // The layers this screen holds, on the one stack (layers.ts): Escape closes the last one opened.
  useLayer(tileSel !== null, 'panel', () => setTileSel(null));
  useLayer(!!placing, 'panel', () => setPlacing(null));
  useLayer(!!plan, 'panel', () => setPlan(null));
  useLayer(pages.length > 0, 'panel', back);
  useLayer(!!ask, 'dialog', () => setAsk(null));

  const badge = (x: NavId) => {
    // The map's pending work is the 该做的事 line itself: no badge on top of it.
    if (x === 'squads' && view.candidates?.length) return <span className="badge ink">{view.candidates.length}</span>;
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
  // 小地图开着时整屏盖住家；点“看家”切回来看（两边都停着），任务结束时复位。
  const skOn = !!view.missions?.on?.skirmish;
  const looking = useLookingHome();
  useEffect(() => {
    if (!skOn) setLookingHome(false);
  }, [skOn]);
  const inSkirmish = skOn && !looking;
  // Phones show one column at a time: the map while planning, a page when one is open.
  const mobileView = plan || placing ? 'map' : pages.length ? 'page' : mv;
  // A page lights the key it belongs to: someone, a squad, a pick or a candidate → 队伍; a district
  // → its tab; the rest (a report, the surge table) the key it was opened from.
  const pageNav = (s: Sheet | undefined): NavId => {
    switch (s?.kind) {
      case 'op':
      case 'squad':
      case 'pick':
      case 'candidate':
        return 'squads';
      case 'district':
        return lowers.some((x) => x.id === 'districts') ? 'districts' : 'map';
      default:
        return mv === 'squads' ? 'squads' : mv === 'lower' ? lowerTab : 'map';
    }
  };
  const current: NavId = mobileView === 'map' ? 'map' : mobileView === 'squads' ? 'squads' : mobileView === 'lower' ? lowerTab : pageNav(pages[0]);
  // 底栏的键（界面结构 N1）：地图、队伍，再按 NAV_GROUPS 折起来的营造（建筑、街区、部门）、研究、出门。
  // 一个键去它那组开着的页签，没有就去第一个；一组有两个以上页签时，页顶出页签。
  const groupOf = (x: NavId) => NAV_GROUPS.find((g) => g.tabs.includes(x as Lower));
  // 宽屏（右栏常驻）上“地图”键变成右栏的“概况”页签：地图一直在左边。
  const wide = useWide();
  const nav: NavItem[] = [
    wide ? { id: 'map', name: t('app.tab.overview'), icon: 'report', tabs: ['map'] } : { id: 'map', name: t('app.tab.map'), icon: 'map', tabs: ['map'] },
    { id: 'squads', name: t('app.tab.team'), icon: 'squad', tabs: ['squads', 'roster'] },
    ...NAV_GROUPS.flatMap((g) => {
      const tabs = lowers.filter((x) => g.tabs.includes(x.id)).map((x) => x.id);
      if (!tabs.length) return [];
      const id = tabs.includes(lowerTab) ? lowerTab : tabs[0]!;
      return [{ id, name: tabs.length > 1 ? t(g.name) : lowers.find((x) => x.id === id)!.name, icon: g.icon, tabs }];
    }),
  ];
  const goNav = (id: NavId) => (id === 'map' || (!pages.length && nav.find((x) => x.id === id)?.tabs.includes(current)) ? toMap() : goTab(id as WorkTab));
  const dock = (
    <Dock wide={wide} items={nav} current={current} onGo={goNav} badge={(x) => navBadge(nav, x, badge)} routeEditor={plan ? <PlanBar /> : placing ? <PlaceBanner /> : districtLens ? <LensBar /> : null} />
  );
  const groupTabs = mv === 'lower' ? lowers.filter((x) => groupOf(lowerTab)?.tabs.includes(x.id)) : [];
  return (
    <GameCtx.Provider value={ctx}>
      <RefCtx.Provider value={refCtx}>
            <div className="app">
        {view.phase === 'choosing_map' ? (
          <MapChoice />
        ) : (
          // 任务的小地图整屏盖着时，家的画面藏起来（还挂着、量得到大小，回来时原样）：底下的东西点不到也不该被读到。
          <div className="main" data-mv={mobileView} style={inSkirmish ? { visibility: 'hidden' } : undefined} inert={inSkirmish ? true : undefined}>
            <div className="stage">
              {/* another game loaded in place (a scene, an imported save) starts the gauges and
                  the map afresh: no gains counted from the old game, the map on its own ground */}
              <Pills key={`pills:${gameOf(view)}`} />
              {wide ? null : <TaskFlash key={`task:${gameOf(view)}`} />}
              <Board key={`board:${gameOf(view)}`} />
              {/* The lit key again: back to the map; from a page under it, to its list. */}
              {wide ? null : dock}
            </div>
            <div className="work" data-layer="bar" data-lane="lr">
              {/* Phones: this column is a sheet over the map; its head closes it. Wide screens: the
                  column stays, with the keys as tabs at its top (docs/design-v2-ui.md 十四). */}
              {wide ? (
                <ColumnNav items={nav} current={current} onGo={goNav} badge={(x) => navBadge(nav, x, badge)} />
              ) : (
                <div className="sheet-head">
                  <h2>{pages.length ? '' : tabName}</h2>
                  <button className="btn ghost small" onClick={toMap} aria-label={t('shell.sheet.close')} title={t('shell.sheet.close')}>
                    <Icon id="close" size={16} />
                  </button>
                </div>
              )}
              <div className="work-body" ref={workRef}>
                {wide && mobileView === 'map' && !pages.length ? <Overview key={`overview:${gameOf(view)}`} /> : null}
                {pages.length === 0 ? (
                  <>
                    <div className="pane squads-pane">
                      <TeamPage roster={rosterShown(view)} />
                    </div>
                    <div className="lower">
                      <div className="work-tabs" role="tablist" hidden={groupTabs.length < 2}>
                        {groupTabs.map((x) => (
                          <button key={x.id} className="tab" role="tab" aria-selected={lowerTab === x.id} onClick={() => goTab(x.id)}>
                            <Icon id={x.icon} /> {x.name}
                            {badge(x.id)}
                          </button>
                        ))}
                      </div>
                      <div className="pane">
                        {lowerTab === 'build' ? <BuildPanel /> : lowerTab === 'districts' ? <DistrictsPanel /> : lowerTab === 'research' ? <ResearchPanel /> : lowerTab === 'out' ? <OutPanel /> : <HQPanel />}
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
              {wide ? dock : null}
            </div>
          </div>
        )}
      </div>
      <SkirmishScreen />
      <TermSheet />
      <FxLayer />
      <NoticeArea />
      <DebugLayer />
      {ask ? <ConfirmDialog ask={ask} onDone={() => setAsk(null)} /> : null}
      </RefCtx.Provider>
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
    case 'char':
      return <CharPage key={sheet.def} def={sheet.def} onClose={onClose} />;
    case 'candidate':
      return <CandidateSheet candidate={sheet.candidate} onClose={onClose} />;
    case 'district':
      return <DistrictSheet district={sheet.district} onClose={onClose} />;
    case 'report':
      return <ReportSheet title={sheet.title} load={sheet.load} diagnosis={sheet.diagnosis} at={sheet.at} onClose={onClose} />;
    case 'squad':
      return <SquadSheet squad={sheet.squad} onClose={onClose} />;
    case 'pick':
      return <PickSheet squad={sheet.squad} replace={sheet.replace} onClose={onClose} />;
    case 'tide':
      return <TideSheet onClose={onClose} />;
  }
}

function MapChoice() {
  const { view, run } = useCtx();
  const g = useGlossary();
  return (
    <div className="work-body">
      <div className="pane" style={{ maxWidth: 1200, margin: '0 auto', width: '100%' }}>
        <div>
          <h2 style={{ fontSize: 26 }}>{t('app.choose.title', { n: view.cycle })}</h2>
          <p className="muted">{t('app.choose.intro')}</p>
        </div>
        <div className="mapchoice">
          {view.previews.map((p) => (
            <div key={p.index} className="card rivet stack">
              <MiniMap barriers={p.barriers} />
              <div className="row">
                <RefChip r={p.modifier_ref ?? cardRef(g, `modifier.${p.modifier}`, view)} />
              </div>
              <div className="small muted">
                <Said text={p.modifier_desc} segs={p.modifier_desc_segs} />
              </div>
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
  const { game } = useCtx();
  const colors = game.content.district_colors;
  const { w: N, h: H, hq } = board();
  const s = 8;
  // A fixed map's rectangle only (random previews use the whole board).
  const b = bounds ?? { x: 0, y: 0, w: N, h: H };
  return (
    <svg viewBox={`${b.x * s} ${b.y * s} ${b.w * s} ${b.h * s}`} style={{ width: '100%', maxWidth: 180, alignSelf: 'center' }} shapeRendering="crispEdges">
      <rect width={N * s} height={H * s} fill="var(--map-bg)" />
      {Array.from({ length: N * H }, (_, i) => (
        <rect
          key={i}
          x={(i % N) * s}
          y={Math.floor(i / N) * s}
          width={s - 1}
          height={s - 1}
          fill={colors.length ? colors[(Math.floor((i % N) / 5) + Math.floor(i / N / 5) * 3) % colors.length]!.rgb : 'var(--map-ground)'}
          opacity={0.28}
        />
      ))}
      {barriers.map((i) => (
        <rect key={'b' + i} x={(i % N) * s} y={Math.floor(i / N) * s} width={s - 1} height={s - 1} fill="var(--map-barrier-hi)" />
      ))}
      <rect x={hq[0] * s} y={hq[1] * s} width={s - 1} height={s - 1} fill="var(--hazard)" />
    </svg>
  );
}
