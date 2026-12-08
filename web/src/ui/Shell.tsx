// The play screen's shell, phone first: the map fills the screen; floating pills on top carry the
// stocks, the current goal (a ring) and a menu; at the bottom sit one line for what the squads are
// doing, one line for what to do next, the action bar (the selected tile's one main action) and a
// small tab pill that shows a peek on a long press. Everything shows one line and opens in place.
import { defaultKit, defaultPotions } from './Skirmish';
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, useSyncExternalStore, type ReactNode } from 'react';
import { t, tn } from '../i18n';
import { Icon } from '../icons';
import { DebugKey } from './Debug';
import { SquadBriefs } from './Team';
import type { MatterView, PendingView, Resources, SnapUnit, SquadView, View } from '../types';
import { resKeys, resName, resIcon, resWith } from '../resources';
import { Cost, fmtClock, fmtElapsed, fmtIn, fmtIncome, fmtRate, HpShieldBar, Section, shows, softDisabled, SQUAD_HEX, useCtx, type WorkTab } from './common';
import { Gauge } from './Fx';
import { useDistrictLens } from './Lens';
import { setFloatsOn, useFloatsOn } from './Floats';
import { Apprentice, CycleBlock, HistorySection, HpBar, LogLine, NOW_ORDER, PENDING_ICON, NextUnlocks, SaveSection } from './Panels';
import { holdNoticeSlot, noticeStore, onNoticePreempt, useLayer } from './layers';
import { setToolsSlot } from './slot';
import { usePrimaryShown } from './primary';
import { TilePanel, TileTagsBrief } from './TileSheet';
import { cardRef, heldTags, opRef, PassById, RefChip, resRef, Said, shieldLike, squadRef, TagChip, Term, TileLink, useGlossary } from './Term';
import { clock, liveFight } from './Fight';
import { reactionRows } from './Floats';
import { loopRoute, sortieLine, sortieTarget, startPlan } from './Plan';
import type { NavItem } from './App';
import { SkirmishBackLine } from './Skirmish';
import { MailKey, PauseKey } from './Errands';
import { Chip, MoreKey, NavKey, PrimaryKey, RoundKey } from './kit';

export type NavId = 'map' | WorkTab;

/** Stocks, the goal ring and the menu, floating over the top of the map. */
export function Pills() {
  const { view, now, game } = useCtx();
  const [menu, setMenu] = useState(false);
  const wide = useWide();
  const bar = useRef<HTMLDivElement>(null);
  // 手机上顶栏的高度量出来（资源一行、键一行，键放不下时再折一行）：给新来的目标和提示让位
  useLayoutEffect(() => {
    const el = bar.current;
    const stage = el?.closest<HTMLElement>('.stage');
    if (!el || !stage || wide) return;
    const put = () => stage.style.setProperty('--pills-h', `${el.offsetHeight}px`);
    put();
    const ro = new ResizeObserver(put);
    ro.observe(el);
    return () => {
      ro.disconnect();
      stage.style.removeProperty('--pills-h');
    };
  }, [wide]); // eslint-disable-line react-hooks/exhaustive-deps
  const menuKey = useRef<HTMLButtonElement>(null);
  const menuPop = useRef<HTMLDivElement>(null);
  useLayer(menu, 'popover', () => setMenu(false), () => [menuKey.current, menuPop.current]);
  const floats = useFloatsOn();
  const sparse = !!view.locked?.length;
  const land = view.tiles.filter((x) => x.owned).length;
  // The stocks shown: our ground, every resource that has something going on, the power.
  const stocks = resKeys()
    .map((k, i) => ({ k, i, have: view.resources[k] ?? 0, cap: view.storage_cap[k] ?? 0 }))
    .filter((x) => !(sparse && x.k !== resWith('currency') && !x.have && !view.income[x.i]));
  const items: { key: string; node: ReactNode }[] = [
    {
      key: 'land',
      node: (
        <Gauge value={land} res="land" className="res-item land" title={t('app.res.land')}>
          <Icon id="garrison" />
          <span className="res-name" data-audit-skip>{t('app.res.land_short')}</span>
          <span className="num">{land}</span>
        </Gauge>
      ),
    },
    ...stocks.map(({ k, i, have, cap }) => ({
      key: k,
      node: (
        <Gauge value={have} res={k} className={'res-item' + (have >= cap ? ' bad' : '')} title={have >= cap ? t('app.res.full', { name: resName(k), cap }) : resName(k)}>
          <Icon id={resIcon(k)} />
          {/* 图标旁带上名字（12-06 试玩：四个图标认不出是什么）。只是图标的标签：整条点开是带词条的全部资源，所以不算裸写的词条 */}
          <span className="res-name" data-audit-skip>{resName(k)}</span>
          <span className="num">{have}</span>
          {view.income[i] ? <span className="rate">{fmtIncome(view, view.income[i]!)}</span> : null}
        </Gauge>
      ),
    })),
    ...(view.power
      ? [
          {
            key: 'power',
            node: (
              <span className={'res-item ' + (view.power[0] < view.power[1] ? 'bad' : '')} title={t('app.res.power')}>
                <Icon id="power" />
                <span className="num">
                  {view.power[0]}/{view.power[1]}
                </span>
              </span>
            ),
          },
        ]
      : []),
  ];
  return (
    <div ref={bar} className="pills" data-layer="bar" data-lane="lr">
      <ResPill items={items} stocks={stocks} land={land} />
      <IdlePill />
      <GoalKey />
      <TodoPill />
      <PauseKey />
      <MailKey />
      <span className="tools-slot" ref={setToolsSlot} />
      <DebugKey round />
      <RoundKey ref={menuKey} onClick={() => setMenu((m) => !m)} aria-expanded={menu} aria-label={t('shell.menu')} title={t('shell.menu')}>
        <span className="dots" aria-hidden>
          <i />
          <i />
          <i />
        </span>
      </RoundKey>
      {menu ? (
        <>
          <div ref={menuPop} className="menu-pop more-menu" data-layer="popover">
            <div className="row" style={{ gap: 8 }}>
              <span className="row wrap muted small grow" style={{ gap: 4 }}>
                <span>{view.home ? t('app.map_home') : t('app.cycle', { n: view.cycle })}</span>
                {view.modifier_ref ? (
                  <>
                    <span>·</span>
                    <RefChip r={view.modifier_ref} />
                  </>
                ) : null}
              </span>
              <span className="row num" title={view.pace ? t('app.elapsed') : undefined} style={{ gap: 4 }}>
                <Icon id="clock" />
                {view.pace ? fmtElapsed(now - view.started_at) : fmtClock(now)}
              </span>
            </div>
            {game.offset ? <Chip tone="warn">{t('app.fast_forward', { h: Math.round(game.offset / 3600) })}</Chip> : null}
            {view.pace ? <LogLine /> : null}
            {/* 本轮信息、记录、存档与调试（docs/design-v2-ui.md 十四：从总部挪来） */}
            {view.phase === 'active' && shows(view, 'collapse') ? <CycleBlock /> : null}
            <HistorySection />
            {/* 设置：飘字开关，以后的音量、动画也放这里 */}
            <Section title={t('shell.menu.settings')} icon="rules">
              <label className="switch small">
                <input type="checkbox" checked={floats} onChange={(e) => setFloatsOn(e.target.checked)} />
                {t('shell.menu.rx_floats')}
              </label>
            </Section>
            <SaveSection onRestart={() => setMenu(false)} />
          </div>
        </>
      ) : null}
    </div>
  );
}

/** The stocks on their plaque: an icon and a number each, as many as fit in one line; the rest
 *  wait behind a "+n" at the end. A tap opens all of them with their names, caps and rates. */
function ResPill({ items, stocks, land }: { items: { key: string; node: ReactNode }[]; stocks: { k: string; i: number; have: number; cap: number }[]; land: number }) {
  const { view } = useCtx();
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLButtonElement>(null);
  const pop = useRef<HTMLDivElement>(null);
  useLayer(open, 'popover', () => setOpen(false), () => [ref.current, pop.current]);
  const [fit, setFit] = useState(items.length);
  const keys = items.map((x) => x.key).join(',');
  // How many fit: measured with all of them laid out (the hidden ones keep their width).
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const measure = () => {
      const slots = [...el.querySelectorAll<HTMLElement>(':scope > .res-slot')];
      const more = el.querySelector<HTMLElement>(':scope > .res-more');
      const cs = getComputedStyle(el);
      const gap = parseFloat(cs.columnGap) || 0;
      const room = el.clientWidth - (parseFloat(cs.paddingLeft) || 0) - (parseFloat(cs.paddingRight) || 0);
      const widths = slots.map((s) => s.offsetWidth);
      const all = widths.reduce((a, w) => a + w, 0) + gap * Math.max(0, widths.length - 1);
      let n = widths.length;
      if (all > room + 0.5) {
        const tail = (more?.offsetWidth ?? 28) + gap;
        let used = 0;
        n = 0;
        while (n < widths.length && used + widths[n]! + (n ? gap : 0) + tail <= room + 0.5) used += widths[n++]! + (n > 1 ? gap : 0);
      }
      setFit((f) => (f === n ? f : n));
    };
    measure();
    const ro = typeof ResizeObserver !== 'undefined' ? new ResizeObserver(measure) : null;
    ro?.observe(el);
    return () => ro?.disconnect();
  }, [keys, view.revision]);
  const hidden = items.length - fit;
  return (
    <>
      <button ref={ref} className="pill res-pill" onClick={() => setOpen((o) => !o)} aria-expanded={open} aria-label={t('shell.res.all')} title={t('shell.res.all')}>
        {items.map((x, k) => (
          <span key={x.key} className={'res-slot' + (k >= fit ? ' res-off' : '')} aria-hidden={k >= fit || undefined}>
            {x.node}
          </span>
        ))}
        {/* how many more: three dots and the count (not "+n": the idle pill next door counts gains that way) */}
        <span className={'res-more num' + (hidden > 0 ? '' : ' res-off')} title={t('shell.res.more', { n: Math.max(1, hidden) })}>
          <span className="dots" aria-hidden>
            <i />
            <i />
            <i />
          </span>
          {Math.max(1, hidden)}
        </span>
      </button>
      {open ? (
        <>
          <div ref={pop} className="menu-pop res-pop" data-layer="popover" role="dialog" aria-label={t('shell.res.all')}>
            <div className="res-row">
              <Icon id="garrison" size={16} />
              <span className="grow">{t('app.res.land')}</span>
              <span className="num">{land}</span>
            </div>
            {stocks.map(({ k, i, have, cap }) => (
              <div key={k} className={'res-row' + (have >= cap ? ' bad' : '')}>
                <span className="grow">
                  <RefChip r={resRef(k)} />
                </span>
                <span className="num">{t('shell.res.have_cap', { have, cap })}</span>
                <span className="num res-rate">{view.income[i] ? fmtIncome(view, view.income[i]!) : ''}</span>
              </div>
            ))}
            {view.power ? (
              <div className={'res-row' + (view.power[0] < view.power[1] ? ' bad' : '')}>
                <Icon id="power" size={16} />
                <span className="grow">{t('app.res.power')}</span>
                <span className="num">
                  {view.power[0]}/{view.power[1]}
                </span>
                <span className="res-rate" />
              </div>
            ) : null}
          </div>
        </>
      ) : null}
    </>
  );
}

/** 挂机信息 (docs/design-v2-ui.md §2): a pill that drops a panel under the top bar with what happened
 *  while away, what each squad is doing, the gains taken with one tap right there, and the log. It
 *  lights up while something waits to be taken. A formal run only (the tutorial is played seated). */
function IdlePill() {
  const { view, now, away, clearAway, run, open: openSheet, goTab, game } = useCtx();
  const g = useGlossary();
  const [open, setOpen] = useState(false);
  // Hire previews, once per view: the button is off when the roster is full or scrap is short.
  const hire = useMemo(
    () => new Map((view.candidates ?? []).map((c) => [c.id, game.dryRun({ cmd: 'hire', candidate: c.id }).ok])),
    [game, view.candidates, view.revision], // eslint-disable-line react-hooks/exhaustive-deps
  );
  const close = () => {
    setOpen(false);
    clearAway();
  };
  const key = useRef<HTMLButtonElement>(null);
  const pop = useRef<HTMLDivElement>(null);
  useLayer(open && !view.pace, 'popover', close, () => [key.current, pop.current]);
  if (view.pace) return null;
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
  const healRes = resWith('healing');
  const curRes = resWith('currency');
  const rshRes = resWith('research');
  return (
    <>
      <button ref={key} className={'pill idle-pill' + (n ? ' has' : '')} onClick={() => (open ? close() : setOpen(true))} aria-expanded={open} aria-label={label} title={label}>
        {n ? <Icon id="clock" size={16} /> : <span className="idle-dot" aria-hidden />}
        <span className="idle-word">{t('shell.idle.pill')}</span>
        {n ? <span className="num">{t('shell.idle.pill_n', { n })}</span> : null}
        <Icon id="chevron-right" size={12} className={'idle-caret' + (open ? ' open' : '')} />
      </button>
      {open ? (
        <>
          <div ref={pop} className="menu-pop idle-pop" data-layer="popover" role="dialog" aria-label={t('shell.idle.title')}>
            {away ? (
              <div className="away-card stack" style={{ gap: 4 }}>
                <b className="small">{t('shell.idle.away', { t: fmtIn(away.secs) })}</b>
                <div className="row wrap small" style={{ gap: 8 }}>
                  {away.res.map((x) => (
                    <RefChip key={x.key} r={resRef(x.key)} n={t(x.n > 0 ? 'shell.idle.gain' : 'shell.idle.loss', { n: Math.abs(x.n) })} compact bad={x.n < 0} />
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
                  const trip = s.running;
                  const mode: ReactNode = s.wait
                    ? tn('shell.idle.wait', { why: <Said text={s.wait.text} segs={s.wait.text_segs} /> })
                    : s.once && !trip
                      ? tn('shell.idle.once', { tile: <TileLink tile={s.route[s.route.length - 1]!} /> })
                      : s.parked?.length
                        ? t('shell.idle.parked')
                        : s.route.length
                          ? t('shell.idle.route', { n: s.route.length })
                          : t('shell.idle.standby');
                  // 每小时净产出 of the standing route, from the engine's laps run ahead (x100).
                  const net = s.net_per_hour;
                  const rates = net ? resKeys().map((k, j) => ({ k, v: net[j] ?? 0 })).filter((x) => x.v !== 0) : [];
                  return (
                    <div key={s.id} className="stack" style={{ gap: 2 }}>
                      <div className="row" style={{ gap: 6 }}>
                        <RefChip r={s.ref ?? squadRef(view, s.id)} />
                        <span className="grow ellipsis">{mode}</span>
                        <span className="muted num">{trip ? (trip.end - now <= 0 ? t('shell.act.back') : fmtIn(trip.end - now)) : ''}</span>
                      </div>
                      {rates.length ? (
                        <div className="row wrap tiny muted" style={{ gap: 6 }} title={t('shell.idle.rate_hint')}>
                          <span>{t('shell.idle.rate')}</span>
                          {rates.map((x) => (
                            <RefChip key={x.k} r={resRef(x.k)} n={fmtRate(x.v)} compact />
                          ))}
                          {s.med_laps_left !== undefined ? (
                            <span className="warn">
                              {tn('shell.idle.med_short', { res: <RefChip r={resRef(healRes)} />, n: s.med_laps_left })}
                            </span>
                          ) : null}
                        </div>
                      ) : s.med_laps_left !== undefined ? (
                        <div className="tiny warn">
                          {tn('shell.idle.med_short', { res: <RefChip r={resRef(healRes)} />, n: s.med_laps_left })}
                        </div>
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
                      <button key={d.id} className="todo offer" title={d.desc} onClick={() => run({ cmd: 'pick_doctrine', doctrine: d.id }, t('research.draw.picked', { name: d.ref.name }))}>
                        <span className="grow stack" style={{ gap: 2, minWidth: 0 }}>
                          <span className="row" style={{ gap: 4 }}>
                            <RefChip r={d.ref ?? cardRef(g, `doctrine.${d.id}`, view)} />
                          </span>
                          <span className="offer-desc">
                            <Said text={d.desc} segs={d.desc_segs} />
                          </span>
                        </span>
                        <Chip tiny>{RARITY[d.rarity] ?? ''}</Chip>
                      </button>
                    ))}
                  </div>
                ) : draw && r ? (
                  <button className="todo go" {...softDisabled(!r.affordable, () => run({ cmd: 'research' }))}>
                    <Icon id="trait-book" size={16} />
                    <span className="ellipsis grow">{tn('shell.idle.research_draw', { res: <RefChip r={resRef(rshRes)} /> })}</span>
                    <Cost cost={{ [rshRes]: r.cost }} have={view.resources} />
                  </button>
                ) : null}
                {cands.map((c) => (
                  <div key={'c' + c.id} className="collect-row">
                    <button className="todo" onClick={() => openSheet({ kind: 'candidate', candidate: c.id }, true)} title={t('shell.idle.candidate_open')}>
                      <span className="ellipsis grow">
                        {tn('shell.idle.candidate', {
                          name: <RefChip r={c.ref ?? { kind: 'candidate', id: String(c.id), term: `candidate.${c.id}`, name: c.op.ref.name, icon: c.op.ref.icon, open: 'panel' }} />,
                          class: <RefChip r={c.op.class_ref ?? cardRef(g, `class.${c.op.class}`, view)} />,
                        })}
                      </span>
                    </button>
                    <button className="todo go flex-none" {...softDisabled(!hire.get(c.id), () => run({ cmd: 'hire', candidate: c.id }, t('sheets.candidate.hired', { name: c.op.ref.name })))}>
                      {c.cost ? tn('shell.idle.hire_cost', { cost: <Cost cost={{ [curRes]: c.cost }} have={view.resources} /> }) : t('shell.idle.hire_free')}
                    </button>
                  </div>
                ))}
                {tasks.map((x) => (
                  <button key={'t' + x.id} className="todo go" onClick={() => run({ cmd: 'claim_task', task: x.id }, t('panels.tasks.claimed', { name: x.ref.name }))} title={x.desc}>
                    <Icon id="check" size={16} />
                    <span className="ellipsis grow">{tn('now.task', { name: <RefChip r={x.ref ?? cardRef(g, `task.${x.id}`, view)} /> })}</span>
                    <Cost cost={x.reward} />
                  </button>
                ))}
                {depts.map((d) => (
                  <button key={'d' + d.id} className={'todo ' + (d.can_found ? 'go' : '')} {...softDisabled(!d.can_found, () => run({ cmd: 'found_department', department: d.id }, t('panels.dept.done', { name: d.ref.name })))} title={d.desc}>
                    <Icon id="org" size={16} />
                    <span className="ellipsis grow">{tn('now.found', { name: <RefChip r={d.ref ?? cardRef(g, `department.${d.id}`, view)} /> })}</span>
                    <Cost cost={d.cost} have={view.resources} />
                  </button>
                ))}
              </div>
            ) : (
              <span className="faint small">{t('shell.idle.nothing')}</span>
            )}
            {/* 见习任务（docs/design-v2-ui.md 十四：从总部挪来）：做完的在上面能直接领，这里列还在做的 */}
            <Apprentice undone />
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
  label: ReactNode;
  title: string;
  tone: string;
  /** How loud a blocker is: red for what is lost if left, amber for a squad that stopped. */
  level?: 'red' | 'amber';
  cost?: ReactNode;
  disabled?: boolean;
  matterTile?: number;
  go: () => void;
}

/** What a tap on one of the engine's pending entries does. */
function usePendingAct(): (p: PendingView) => void {
  const { view, open, run, setFocusTile, setPlan, goTab, flyToTile } = useCtx();
  return (p: PendingView) => {
    if (p.tile !== undefined) setFocusTile(p.tile);
    if (p.kind === 'candidate' && p.candidate !== undefined) open({ kind: 'candidate', candidate: p.candidate }, true);
    else if (p.kind === 'policy' && p.district !== undefined) open({ kind: 'district', district: p.district }, true);
    else if (p.kind === 'research') goTab('research');
    else if (p.kind === 'equip' && p.op !== undefined) {
      // The staged game's nudge: one tap puts the stash's first item on the operative it names.
      const it = view.inventory?.[0];
      if (it) run({ cmd: 'equip', op: p.op, item: it.id }, t('sheets.equip.equipped', { item: it.ref.name }));
      else open({ kind: 'op', op: p.op }, true);
    }
    else if (p.kind === 'alert_more' || p.kind === 'defend_more') open({ kind: 'tide' }, true);
    else if (p.kind === 'route') {
      // The squad named in the line (by its reference, else by the name it starts with) gets a route;
      // without one, look at the tile.
      const sqId = p.text_segs?.find((seg) => seg.ref?.kind === 'squad')?.ref?.id;
      const s = (sqId !== undefined ? view.squads.find((x) => String(x.id) === sqId) : undefined) ?? view.squads.find((x) => p.text.startsWith(x.ref.name));
      if (s) startPlan(setPlan, s);
      else if (p.tile !== undefined) flyToTile(p.tile);
    } else if (p.tile !== undefined) flyToTile(p.tile);
  };
}

/** Everything waiting on the player, most urgent first: the engine's pending list, departments ready
 *  to found, finished tasks, candidates. The tutorial's line and the map's peek. */
function useTodos(): Todo[] {
  const { view, run, open } = useCtx();
  const g = useGlossary();
  const act = usePendingAct();
  const out: Todo[] = [];
  const pending = view.pending.map((p, origIdx) => ({ p, origIdx })).sort((a, b) => NOW_ORDER.indexOf(a.p.kind) - NOW_ORDER.indexOf(b.p.kind));
  pending.forEach(({ p, origIdx }) =>
    out.push({
      key: 'p' + origIdx,
      icon: PENDING_ICON[p.kind] ?? 'event',
      label: <Said text={p.text} segs={p.text_segs} />,
      title: p.text,
      tone: p.kind,
      matterTile: p.tile ?? p.tiles?.[0],
      go: () => act(p),
    }),
  );
  for (const d of view.departments.filter((d) => !d.founded && d.ready))
    out.push({
      key: 'd' + d.id,
      icon: 'org',
      label: tn('now.found', { name: <RefChip r={d.ref ?? cardRef(g, `department.${d.id}`, view)} /> }),
      title: t('now.found', { name: d.ref.name }),
      tone: d.can_found ? 'go' : 'wait',
      cost: <Cost cost={d.cost} have={view.resources} />,
      disabled: !d.can_found,
      go: () => run({ cmd: 'found_department', department: d.id }, t('panels.dept.done', { name: d.ref.name })),
    });
  for (const x of view.tasks?.open.filter((x) => x.done) ?? [])
    out.push({
      key: 't' + x.id,
      icon: 'check',
      label: tn('now.task', { name: <RefChip r={x.ref ?? cardRef(g, `task.${x.id}`, view)} /> }),
      title: t('now.task', { name: x.ref.name }),
      tone: 'go',
      go: () => run({ cmd: 'claim_task', task: x.id }, t('panels.tasks.claimed', { name: x.ref.name })),
    });
  for (const c of view.candidates ?? [])
    if (!view.pending.some((p) => p.candidate === c.id))
      out.push({
        key: 'c' + c.id,
        icon: c.op.ref.icon ?? '',
        label: tn('now.candidate', {
          name: <RefChip r={c.ref ?? { kind: 'candidate', id: String(c.id), term: `candidate.${c.id}`, name: c.op.ref.name, icon: c.op.ref.icon, open: 'panel' }} />,
        }),
        title: t('now.candidate', { name: c.op.ref.name }),
        tone: 'candidate',
        go: () => open({ kind: 'candidate', candidate: c.id }, true),
      });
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
  const { view, setFocusTile, flyToTile, setPlan, open } = useCtx();
  const act = usePendingAct();
  const out: (Todo & { rank: number; sub: number })[] = [];
  const healRes = resWith('healing');
  const showRoute = (s: SquadView) => {
    const route = loopRoute(s);
    if (route.length) setFocusTile(route[0]!);
    startPlan(setPlan, s);
  };
  view.pending.forEach((p, k) => {
    const rank = blockRank(p);
    if (rank === null) return;
    out.push({
      key: 'p' + k,
      icon: PENDING_ICON[p.kind] ?? 'event',
      label: <Said text={p.text} segs={p.text_segs} />,
      title: p.text,
      tone: p.kind,
      level: rank < 2 ? 'red' : rank === 2 ? 'amber' : undefined,
      rank,
      sub: NOW_ORDER.indexOf(p.kind),
      matterTile: p.tile ?? p.tiles?.[0],
      go: () => act(p),
    });
  });
  // 待办条里点一格：和坐标引用一样，镜头飞过去、那一格闪一下（docs/design-v2-ui.md 第十二节第 2 条）。
  const look = (tile: number) => flyToTile(tile);
  for (const s of view.squads) {
    if (!s.members.length) continue;
    const sq = <RefChip r={s.ref ?? squadRef(view, s.id)} />;
    if (s.wait) {
      out.push({
        key: 'a' + s.id,
        icon: 'alert',
        label: tn('shell.block.wait', { squad: sq, why: <Said text={s.wait.text} segs={s.wait.text_segs} /> }),
        title: t('shell.block.wait', { squad: s.ref.name, why: s.wait.text }),
        tone: 'wall',
        level: 'amber',
        rank: 2,
        sub: 0,
        go: () => open({ kind: 'squad', squad: s.id }),
      });
    } else if (!s.once && s.route.length && !s.parked?.length && s.last?.stopped) {
      const at = s.last.stopped;
      const wm = view.tiles[at.tile]?.matters?.find((m) => m.kind === 'wall' && m.squad === s.id);
      out.push({
        key: 'w' + s.id,
        icon: wm?.icon ?? 'warn',
        label: wm ? <Said text={wm.text} segs={wm.text_segs} /> : tn('shell.block.wall', { squad: sq, tile: <TileLink r={at.tile_ref} tile={at.tile} /> }),
        title: wm?.text ?? t('shell.block.wall', { squad: s.ref.name, tile: at.tile_ref.name }),
        tone: 'wall',
        level: 'amber',
        rank: 2,
        sub: 0,
        matterTile: at.tile,
        go: () => look(at.tile),
      });
    } else if (loopRoute(s).length && s.med_laps_left !== undefined) {
      // 整圈耗药超标: the route's laps use medicine faster than the stock lasts; a tap plans it anew.
      out.push({
        key: 'm' + s.id,
        icon: 'route',
        label: tn('shell.block.med_short', { squad: sq, res: <RefChip r={resRef(healRes)} />, n: s.med_laps_left }),
        title: t('shell.block.med_short', { squad: s.ref.name, res: resName(healRes), n: s.med_laps_left }),
        tone: 'wall',
        level: 'amber',
        rank: 2,
        sub: 1,
        go: () => showRoute(s),
      });
    }
  }
  return out.sort((a, b) => a.rank - b.rank || a.sub - b.sub);
}

/** How long a new hint stays marked as new, in seconds of game time. */
// 桌面宽屏（docs/design-v2-ui.md 十四）：右栏常驻、导航做成右栏顶上的页签。和 style.css 里
// 1024px 那一档对齐，窄于它照手机排法。
const WIDE = '(min-width: 1024px)';
const wideSub = (f: () => void) => {
  const m = window.matchMedia(WIDE);
  m.addEventListener('change', f);
  return () => m.removeEventListener('change', f);
};
export function useWide(): boolean {
  return useSyncExternalStore(wideSub, () => window.matchMedia(WIDE).matches, () => false);
}

const HINT_FRESH_SECS = 12;

/** How long a new hint stays unfolded on the task card by itself, in milliseconds. */
const HINT_SHOW_MS = 4000;

// The to-do list's popover (the key in the top bar) is opened from the bar and from a tile's
// matters ("show me in the list"): one small store both read.
type TodoPop = { open: boolean; flash: string | null };
let todoPop: TodoPop = { open: false, flash: null };
const todoPopSubs = new Set<() => void>();
function setTodoPop(next: Partial<TodoPop>) {
  todoPop = { ...todoPop, ...next };
  todoPopSubs.forEach((f) => f());
}
function useTodoPop(): TodoPop {
  return useSyncExternalStore(
    (f) => {
      todoPopSubs.add(f);
      return () => todoPopSubs.delete(f);
    },
    () => todoPop,
  );
}
let flashTimer: number | undefined;
/** Open the to-do list and light up one row in it for a moment. */
function locateTodo(key: string) {
  setTodoPop({ open: true, flash: key });
  window.clearTimeout(flashTimer);
  flashTimer = window.setTimeout(() => todoPop.flash === key && setTodoPop({ flash: null }), 2000);
  requestAnimationFrame(() => document.querySelector(`[data-todo-key="${key}"]`)?.scrollIntoView({ block: 'nearest' }));
}

/** The to-dos the screen shows: every pending thing in a fixed-pace map, else only the blockers. */
function useScreenTodos(): Todo[] {
  const { view } = useCtx();
  const every = useTodos();
  const blocks = useBlocks();
  return view.pace ? every : blocks;
}

/** 底栏的小队那一条，和打仗时它展开成的战况条：在打仗的小队换成战况条（两边每个单位的血、
 *  护盾、标签，和这一下打了什么，即战报日志那一行），别的小队照旧留在那一条里。战况条跟地图
 *  回放同一张时间表，每落地一条日志才重画一次，不逐帧；点它打开这一仗的战报，停在同一条。 */
function SquadLines({ otherwise }: { otherwise: ReactNode }) {
  const { game, view, open } = useCtx();
  const rows = reactionRows(useGlossary());
  const [, tick] = useState(0);
  const lives = view.squads.map((s, i) => ({ s, i, ...liveFight(game, view, s, rows) }));
  const wake = Math.min(...lives.map((l) => l.wake));
  useEffect(() => {
    if (wake === Infinity) return;
    const ms = Math.max(30, (wake - clock(game)) * 1000 + 10);
    const id = window.setTimeout(() => tick((x) => x + 1), Math.min(ms, 60_000));
    return () => window.clearTimeout(id);
  });
  const fights = lives.filter((l) => l.live);
  // The one line over the keys (docs/design-v2-ui.md 十四): a fight going on, else the first to-do.
  if (!fights.length) return <>{otherwise}</>;
  return (
    <>
      {fights.map(({ s, i, live }) => {
        const { tile, report, entry } = live!;
        const log = report.log;
        const at = Math.max(0, entry);
        let snap: SnapUnit[] | undefined;
        for (let k = at; k >= 0 && !snap; k--) if (log[k]?.snap?.length) snap = log[k]!.snap;
        snap ??= log.find((e) => e.snap?.length)?.snap;
        const e = entry >= 0 ? log[entry] : undefined;
        const name = view.tiles[tile]?.ref.name ?? String(tile);
        const go = () => open({ kind: 'report', title: `${s.ref.name} · ${name}`, load: () => report, at });
        return (
          <div
            key={s.id}
            className="line fight-strip"
            onClick={go}
          >
            <span className="fs-head">
              <b style={{ color: SQUAD_HEX[i % SQUAD_HEX.length] }}>{s.ref.name}</b>
              {/* 战况条每落地一条就换内容，里面的词条只看不点（点了会随下一条消失）：点哪都打开战报，在那里点。 */}
              <span className="fs-said" inert>
                {e && e.kind !== 'round' ? <Said text={e.text} segs={e.text_segs} /> : e ? t('report.log.round', { n: e.round }) : t('shell.fight.start')}
              </span>
              <button type="button" className="fs-open" aria-label={t('shell.fight.open', { squad: s.ref.name, tile: name })} title={t('shell.fight.open', { squad: s.ref.name, tile: name })}>
                <Icon id="report" />
              </button>
            </span>
            {snap ? (
              <span className="fs-field" inert>
                <FsSide units={snap.filter((u) => u.side === 'ally' && !u.fixture)} actor={e?.actor} target={e?.target} />
                <span className="fs-vs faint">{t('report.field.vs')}</span>
                <FsSide units={snap.filter((u) => u.side === 'enemy')} actor={e?.actor} target={e?.target} />
              </span>
            ) : null}
          </div>
        );
      })}
    </>
  );
}

/** 战况条的一边：每个单位一格，图标、血和护盾、身上的标签。 */
function FsSide({ units, actor, target }: { units: SnapUnit[]; actor?: string; target?: string }) {
  const { game } = useCtx();
  const held = heldTags(game);
  return (
    <span className="fs-side">
      {units.map((u, k) => {
        const pct = (u.hp * 100) / Math.max(1, u.max_hp);
        return (
          <span key={k} className={'fs-unit' + (u.alive ? '' : ' dead') + (u.name === actor ? ' actor' : '') + (u.name === target ? ' target' : '')} title={u.name}>
            <Icon id={u.icon} size={14} />
            <span className="fs-bar">
              <HpShieldBar hp={u.hp} max={u.max_hp} shield={u.alive ? Math.max(0, u.shield) : 0} tone={pct < 30 ? 'bad' : pct < 60 ? 'warn' : 'good'} />
              <span className="fs-tags">
                {u.alive ? held.map((d, j) => ((u.tags[j] ?? 0) > 0 && !shieldLike(d) ? <TagChip key={d.id} tag={d.id} n={u.tags[j]} compact="dot" /> : null)) : null}
              </span>
            </span>
          </span>
        );
      })}
    </span>
  );
}

/** Under the 队伍 key: a thin bar for each squad with people in it, its trip so far while out
 *  (the squad's colour), else its health (green, amber, red). Replaces the squads' line over the
 *  keys (docs/design-v2-ui.md 十四). */
function SquadBars() {
  const { view, now } = useCtx();
  const bars = view.squads
    .map((s, i) => {
      const ms = s.members.map((id) => view.operatives.find((o) => o.id === id)).filter(Boolean) as View['operatives'];
      if (!ms.length) return null;
      const trip = s.running;
      const hp = ms.reduce((x, m) => x + (m.health.down ? 0 : m.health.hp), 0);
      const max = ms.reduce((x, m) => x + m.health.max, 0);
      const pct = trip ? Math.min(100, Math.max(0, ((now - trip.start) * 100) / Math.max(1, trip.end - trip.start))) : (hp * 100) / Math.max(1, max);
      const tone = trip ? 'out' : pct < 30 ? 'bad' : pct < 60 ? 'warn' : 'good';
      return (
        <i key={s.id} className={'nav-bar ' + tone} style={{ ['--squad' as string]: SQUAD_HEX[i % SQUAD_HEX.length] }}>
          <i style={{ width: `${Math.round(pct)}%` }} />
        </i>
      );
    })
    .filter(Boolean);
  return bars.length ? (
    <span className="nav-bars" aria-hidden>
      {bars}
    </span>
  ) : null;
}

/** One to-do as a row: tap does it; a pin flies to its tile when it has matters there. */
function TodoRow({ x, flash }: { x: Todo; flash?: boolean }) {
  const { view, flyToTile, matterTile, setMatterTile } = useCtx();
  const mt = x.matterTile !== undefined && (view.tiles[x.matterTile]?.matters?.length ?? 0) > 0 ? x.matterTile : undefined;
  return (
    <div data-todo-key={x.key} className={'todo-row' + (flash ? ' flash' : '')}>
      <button className={'todo ' + x.tone + (x.level ? ' lv-' + x.level : '')} {...softDisabled(x.disabled, x.go)} title={x.title}>
        <Icon id={x.icon} size={16} />
        <span className="ellipsis grow">{x.label}</span>
        {x.cost}
      </button>
      {mt !== undefined ? (
        <button
          type="button"
          className={'todo-pin' + (matterTile === mt ? ' on' : '')}
          data-todo-map={mt}
          aria-label={t('shell.todo.on_map')}
          title={t('shell.todo.on_map')}
          onClick={() => {
            flyToTile(mt);
            setMatterTile(mt);
          }}
        >
          <Icon id="map" size={16} />
        </button>
      ) : null}
    </div>
  );
}

/** The top bar's to-do key: how many, red when something is lost if left; a tap opens the list. */
function TodoPill() {
  const wide = useWide();
  const todos = useScreenTodos();
  const pop = useTodoPop();
  const key = useRef<HTMLButtonElement>(null);
  const box = useRef<HTMLDivElement>(null);
  const open = pop.open && todos.length > 0 && !wide;
  useLayer(open, 'popover', () => setTodoPop({ open: false }), () => [key.current, box.current]);
  // 宽屏上待办整张单在右栏的概况页里
  if (!todos.length || wide) return null;
  const red = todos.some((x) => x.level === 'red');
  return (
    <>
      <RoundKey
        ref={key}
        className={'todo-pill' + (red ? ' red' : '')}
        onClick={() => setTodoPop({ open: !pop.open })}
        aria-expanded={open}
        aria-label={t('shell.todo.list', { n: todos.length })}
        title={t('shell.todo.list', { n: todos.length })}
      >
        <Icon id="warn" size={16} />
        <span className="num">{todos.length}</span>
      </RoundKey>
      {open ? (
        <div ref={box} className="menu-pop todo-pop" data-layer="popover">
          {todos.map((x) => (
            <TodoRow key={x.key} x={x} flash={pop.flash === x.key} />
          ))}
        </div>
      ) : null}
    </>
  );
}

/** 任务卡 (docs/design-v2-ui.md 十四): under the top bar, the goal and the latest hint. One line
 *  each; a new hint unfolds by itself for a few seconds, then folds back to one line and keeps its
 *  "new" tag until the player has opened it. A tap opens or folds it; a press elsewhere folds it. */
/** 目标一行：现在该做什么。有格子时点这一行就把地图移过去（手机上这一行在顶栏第二行、键的左边）。 */
export function GoalLine({ bar }: { bar?: boolean }) {
  const { view, flyToTile } = useCtx();
  const goal = view.goal;
  if (!goal) return null;
  const tile = goal.tile;
  return (
    // The goal stays: what to do now. Stuck too long, it points at its tile.
    <div
      className={'line goal' + (goal.stalled ? ' stalled' : '') + (bar ? ' goal-pill' : '') + (tile !== undefined ? ' goes' : '')}
      role="status"
      data-goal
      title={tile !== undefined ? t('shell.goal.on_map') : undefined}
      onClick={tile !== undefined ? (e) => {
        if ((e.target as HTMLElement).closest('button')) return;
        flyToTile(tile);
      } : undefined}
    >
      <span className="hint-tag">{t('shell.goal.tag')}</span>
      <span className="hint-text grow">
        <Said text={goal.text} segs={goal.text_segs} />
        {goal.why ? (
          <span className="goal-why" data-goal-why>
            <span className="why-line">
              <b>{t('shell.goal.why')}</b>
              <Said text={goal.why.text} segs={goal.why.text_segs} />
            </span>
            {goal.why.fix ? (
              <span className="why-line">
                <b>{t('shell.goal.fix')}</b>
                <Said text={goal.why.fix} segs={goal.why.fix_segs} />
              </span>
            ) : null}
          </span>
        ) : null}
      </span>
    </div>
  );
}

// 目标和提示（docs/design-v2-ui.md 十四）：平时收在顶栏第二行的目标键（0/1 那个环）里，点开看；
// 新来的目标或提示先在顶栏下面亮 HINT_SHOW_MS，再收回键里，键上挂一个点，点开过才消。
type News = { flash: boolean; unseen: boolean };
let news: News = { flash: false, unseen: false };
const newsSubs = new Set<() => void>();
const setNews = (patch: Partial<News>) => {
  news = { ...news, ...patch };
  newsSubs.forEach((f) => f());
};
const useNews = () =>
  useSyncExternalStore(
    (f) => {
      newsSubs.add(f);
      return () => newsSubs.delete(f);
    },
    () => news,
    () => news,
  );
// The hint stays shown after the view stops naming it (it names one only while it is current).
let lastHint: View['hint'] = undefined;
function currentHint(view: View): View['hint'] {
  if (view.hint) lastHint = view.hint;
  return view.hint ?? lastHint;
}

/** 目标、提示整段显示（概况页、目标键的下拉、新来时顶栏下的那张卡共用）。 */
export function TaskCard() {
  const { view, now } = useCtx();
  const { unseen } = useNews();
  const hint = currentHint(view);
  const hintKey = hint ? `${hint.t}:${hint.text}` : null;
  // Hints that come together while the page is open wait in line: one at a time, oldest first,
  // the player steps to the next (the last one is the hint the view names). What was already
  // there when the page opened (a save, a scene) is not queued.
  const seen = useRef<Set<number> | null>(null);
  if (seen.current === null) seen.current = new Set(view.events.filter((e) => e.kind === 'hint').map((e) => e.id));
  const [, bump] = useState(0);
  const pending = view.events.filter((e) => e.kind === 'hint' && !seen.current!.has(e.id)).reverse();
  const queued = pending.length > 1 ? pending[0] : null;
  const shown = queued ? { text: queued.text, text_segs: queued.text_segs } : hint;
  useEffect(() => {
    // The last one left is the current hint: nothing waits behind it any more.
    if (pending.length === 1) seen.current!.add(pending[0].id);
  });
  const goal = view.goal;
  if (!goal && !hint) return null;
  const fresh = !!hint && (unseen || now - hint.t < HINT_FRESH_SECS);
  return (
    <div className="task-card">
      {goal ? <GoalLine /> : null}
      {hint ? (
        <div key={hintKey!} className={'line hint' + (fresh ? ' fresh' : '')} role="status">
          <span className="hint-tag">{fresh ? t('panels.hint.new') : t('panels.hint.tag')}</span>
          <span className="hint-text">
            <Said text={shown!.text} segs={shown!.text_segs} />
          </span>
          {queued ? (
            <button
              type="button"
              className="link-btn hint-next"
              data-hint-next
              onClick={(e) => {
                e.stopPropagation();
                seen.current!.add(queued.id);
                bump((k) => k + 1);
              }}
            >
              {t('shell.hint.next', { n: pending.length - 1 })}
            </button>
          ) : null}
        </div>
      ) : null}
    </div>
  );
}

/** 新来的目标或提示：在顶栏下面亮一会儿再收回目标键（手机排法；宽屏的概况页本来就整段显示）。
 *  点一下就收。 */
export function TaskFlash() {
  const { view, now } = useCtx();
  const { flash } = useNews();
  const hint = currentHint(view);
  const hintKey = hint && now - hint.t < HINT_FRESH_SECS ? `${hint.t}:${hint.text}` : null;
  // 目标没换、但刚输了一仗多出“还没拿下”那一句，也亮一下
  const goalKey = view.goal ? `${view.goal.text}|${view.goal.why?.text ?? ''}` : null;
  const first = useRef(true);
  const timer = useRef<number | undefined>(undefined);
  // 有新的要亮，但通知口还被横幅占着：等它们走完（通知只有一个口，layers.ts）
  const [want, setWant] = useState(0);
  const busy = useSyncExternalStore(noticeStore.subscribe, noticeStore.get).length > 0;
  const end = useCallback(() => {
    window.clearTimeout(timer.current);
    setNews({ flash: false });
    holdNoticeSlot(false);
  }, []);
  useEffect(() => {
    const off = onNoticePreempt(end);
    return () => {
      off();
      end();
    };
  }, [end]);
  useEffect(() => {
    // 开局（读档、场景）时只有刚来的提示算新的；之后目标换了也算
    const wasFirst = first.current;
    first.current = false;
    if (!hintKey && (wasFirst || !goalKey)) return;
    setNews({ unseen: true });
    setWant((k) => k + 1);
  }, [hintKey, goalKey]);
  // 任务的小地图整屏盖着家时不亮（看不见），回家再亮
  const away = !!view.missions?.on?.skirmish;
  useEffect(() => {
    if (!want || busy || away) return;
    setWant(0);
    setNews({ flash: true });
    holdNoticeSlot(true);
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(end, HINT_SHOW_MS);
  }, [want, busy, away, end]);
  const box = useRef<HTMLDivElement>(null);
  if (!flash || (!hint && !goalKey)) return null;
  return (
    <div
      ref={box}
      className="task-flash"
      data-layer="bar"
      data-lane="lr"
      onClick={(e) => {
        if ((e.target as HTMLElement).closest('button, [data-goal]')) return;
        end();
      }}
    >
      <TaskCard />
    </div>
  );
}

/** 顶栏第二行的目标键：环是下一个解锁的进度；点开是目标、提示和下一个解锁。 */
function GoalKey() {
  const { view } = useCtx();
  const { unseen, flash } = useNews();
  const [open, setOpen] = useState(false);
  const key = useRef<HTMLButtonElement>(null);
  const pop = useRef<HTMLDivElement>(null);
  useLayer(open, 'popover', () => setOpen(false), () => [key.current, pop.current]);
  const next = view.next?.[0];
  const goal = view.goal;
  const hint = currentHint(view);
  if (!next && !goal && !hint) return null;
  const pct = next ? Math.min(1, next.have / Math.max(1, next.need)) : 0;
  const R = 15;
  const C = 2 * Math.PI * R;
  const label = t('shell.task.open');
  return (
    <>
      <RoundKey
        ref={key}
        className={'goal-ring' + (unseen ? ' news' : '')}
        onClick={() => {
          setOpen(!open);
          setNews({ flash: false, unseen: false });
        }}
        aria-expanded={open}
        aria-label={label}
        title={label}
      >
        {next ? (
          <>
            <svg viewBox="0 0 40 40" width="40" height="40" aria-hidden>
              <circle cx="20" cy="20" r={R} className="ring-bg" />
              <circle cx="20" cy="20" r={R} className="ring-fg" strokeDasharray={`${C * pct} ${C}`} transform="rotate(-90 20 20)" />
            </svg>
            <span className="num">
              {next.have}/{next.need}
            </span>
          </>
        ) : (
          <Icon id="report" size={16} />
        )}
      </RoundKey>
      {/* 目标收在环里以后也留一行短字（12-06 试玩：收起后找不回来）；打输过就先写出路。点它和点环一样。
          新目标正在顶栏下面整段亮着时不重复。 */}
      {goal && !flash ? (
        <button
          type="button"
          className="pill goal-peek"
          data-goal-peek
          onClick={() => {
            setOpen(!open);
            setNews({ flash: false, unseen: false });
          }}
          aria-expanded={open}
          title={label}
        >
          <span className="ellipsis">
            {goal.why?.fix ? (
              <>
                <b>{t('shell.goal.fix')}</b> <Said text={goal.why.fix} segs={goal.why.fix_segs} />
              </>
            ) : (
              <Said text={goal.text} segs={goal.text_segs} />
            )}
          </span>
        </button>
      ) : null}
      {open ? (
        <div ref={pop} className="menu-pop task-pop" data-layer="popover">
          <TaskCard />
          {/* 接下来能解锁：原来在总部（部门）页，并进这里（#337） */}
          <NextUnlocks />
        </div>
      ) : null}
    </>
  );
}

/** 概况页（桌面右栏的默认页，docs/design-v2-ui.md 十四）：任务卡整段、打仗的战况条、每队一行、
 *  整张待办单。 */
export function Overview() {
  const todos = useScreenTodos();
  const pop = useTodoPop();
  return (
    <div className="overview">
      <TaskCard />
      <SquadLines otherwise={null} />
      <SquadBriefs />
      {todos.length ? (
        <div className="overview-todos">
          <h3 className="overview-head">{t('shell.todo.list', { n: todos.length })}</h3>
          {todos.map((x) => (
            <TodoRow key={x.key} x={x} flash={pop.flash === x.key} />
          ))}
        </div>
      ) : null}
    </div>
  );
}

/** 宽屏右栏顶上的页签：同一排导航键，换个地方摆。 */
export function ColumnNav({ items, current, onGo, badge }: { items: NavItem[]; current: NavId; onGo: (id: NavId) => void; badge: (id: NavId) => ReactNode }) {
  return (
    <div className="column-nav" data-layer="bar">
      <NavKeys items={items} current={current} onGo={onGo} badge={badge} bars={<SquadBars />} />
    </div>
  );
}

/** Over the keys: the most urgent to-do, one line (the rest are in the top bar's list). */
function TodoLine({ todos }: { todos: Todo[] }) {
  const first = todos[0];
  if (!first) return null;
  return (
    <div className="line todos">
      <div className={'todo-first' + (first.level ? ' lv-' + first.level : '')}>
        <span className="dot" aria-hidden />
        <TodoRow x={first} />
      </div>
    </div>
  );
}

function ActionRefusal({ why, shortfall }: { why?: string; shortfall?: Resources }) {
  return shortfall ? <span className="bar-shortfall"><Cost cost={shortfall} shortfall /></span> : <Said text={why ?? ''} />;
}

/** The action bar: the selected tile's one main action with its preview and one button to do it.
 *  The plus opens everything else that tile can do. Nothing selected: it says to pick a tile. */
function ActionBar({ onMore, more }: { onMore: () => void; more: boolean }) {
  const { view, game, run, selectedTile, selectTile, setPlan } = useCtx();
  const g = useGlossary();
  const squads = view.squads.filter((s) => s.members.length);
  const [pick, setPick] = useState<number | null>(null);
  const squad = squads.find((s) => s.id === pick) ?? squads.find((s) => !s.running) ?? squads[0];
  const tile = selectedTile !== null ? view.tiles[selectedTile] : undefined;
  const target = !!tile && sortieTarget(view, tile.i);
  const sweep = tile ? view.missions?.sweeps?.find((x) => x.tile === tile.i) : undefined;
  // 出击一趟 to that tile, the way there filled in by the engine: its preview is the bar's line.
  const preview = useMemo(
    () => (target && squad && tile ? game.previewSortie(squad.id, [tile.i], false) : null),
    [game, target, squad?.id, tile?.i, view.revision, view.time], // eslint-disable-line react-hooks/exhaustive-deps
  );
  // The tile's panel open: its main action takes the red key (primary.ts).
  const primary = usePrimaryShown();
  // Nothing selected, nothing to do here: the bar appears with a tile.
  if (!tile) return null;
  let text: ReactNode;
  let sub: ReactNode = null;
  let tone = '';
  let tileAction = false;
  let button: ReactNode = null;
  const tLink = <TileLink r={tile.ref} tile={tile.i} />;
  if (tile.claimable && shows(view, 'claim')) {
    tileAction = true;
    const dry = game.dryRun({ cmd: 'claim', tile: tile.i });
    text = tn('shell.bar.claim', { tile: tLink });
    const price = tile.enclave_price ?? view.claim_price;
    sub = !dry.ok && dry.error ? <ActionRefusal why={dry.error} shortfall={dry.shortfall} /> : price ? (
      <>
        {tile.enclave_price ? t('shell.bar.enclave') + ' ' : null}
        <Cost cost={price} have={view.resources} />
      </>
    ) : null;
    tone = dry.ok ? 'good' : 'warn';
    button = (
      <PrimaryKey disabled={!dry.ok} onClick={() => run({ cmd: 'claim', tile: tile.i }, t('tile.claim.done')) && !view.facilities && selectTile(null)}>
        {t('shell.bar.claim_go')}
      </PrimaryKey>
    );
  } else if (sweep && squad && !squad.running && (squad.walk || squad.at !== tile.i)) {
    // 世界地图（#447）：小队要先走到这个地点上才能进去。
    tileAction = true;
    const dry = game.dryRun({ cmd: 'travel', squad: squad.id, tile: tile.i });
    text = tn('shell.bar.travel', { squad: <RefChip r={squad.ref ?? squadRef(view, squad.id)} />, tile: tLink });
    const walking = squad.walk && squad.walk.path[squad.walk.path.length - 1] === tile.i ? squad.walk.path.length - 1 : 0;
    sub = !dry.ok && dry.error ? <ActionRefusal why={dry.error} /> : walking ? t('shell.bar.walking', { n: walking }) : t('shell.bar.travel_place', { place: sweep.name, level: sweep.level });
    tone = dry.ok ? 'good' : 'warn';
    button = (
      <PrimaryKey disabled={!dry.ok} onClick={() => run({ cmd: 'travel', squad: squad.id, tile: tile.i })}>
        {t('shell.bar.travel_go')}
      </PrimaryKey>
    );
  } else if (sweep && squad && !squad.running) {
    // 这一格写了小地图（#288）：主操作是派一支在家的小队进去逐个击破。
    tileAction = true;
    const who = <RefChip r={squad.ref ?? squadRef(view, squad.id)} />;
    text = sweep.revisit ? tn('shell.bar.place', { squad: who, place: sweep.name, tile: tLink }) : tn('shell.bar.sweep', { squad: who, tile: tLink });
    sub = view.missions?.on ? t('shell.bar.sweep_busy') : t(sweep.revisit ? 'tile.place.hint' : 'tile.sweep.hint', { place: sweep.name, level: sweep.level, n: sweep.groups });
    tone = view.missions?.on ? 'warn' : 'good';
    button = (
      <PrimaryKey disabled={!!view.missions?.on} onClick={() => {
          const potions = defaultPotions(view, game.balance.potion_carry);
          run({ cmd: 'sweep', squad: squad.id, tile: tile.i, potions, kit: defaultKit(view, game.content.kits, game.balance.bag_slots, potions) });
        }}>
        {t('shell.bar.sweep_go')}
      </PrimaryKey>
    );
  } else if (target && squad && preview) {
    const line = sortieLine(preview, view);
    const out = !!squad.running;
    text = tn('shell.bar.sortie', { squad: <RefChip r={squad.ref ?? squadRef(view, squad.id)} />, tile: tLink });
    sub = out && preview.ok ? (
      <span>
        {line.node}
        {t('shell.bar.after_trip')}
      </span>
    ) : (
      line.node
    );
    tone = line.tone === 'good' && !out ? 'good' : 'warn';
    button = (
      <>
        <PrimaryKey alt onClick={() => startPlan(setPlan, squad, tile.i)}>
          {t('plan.start')}
        </PrimaryKey>
        <PrimaryKey
          disabled={!preview.ok}
          onClick={() => run({ cmd: 'sortie', squad: squad.id, anchors: [tile.i], repeat: false }, out ? t('plan.done_queued', { squad: squad.ref.name }) : t('plan.done_once', { squad: squad.ref.name }))}
        >
          {t('shell.bar.go')}
        </PrimaryKey>
      </>
    );
  } else if (squad && !squad.running && tile.terrain !== 'barrier' && tile.terrain !== 'hq' && !tile.owned && squad.at !== tile.i && game.dryRun({ cmd: 'travel', squad: squad.id, tile: tile.i }).ok) {
    // 世界地图上随便一格（#447）：小队走过去，路上亮开周围。
    tileAction = true;
    text = tn('shell.bar.travel', { squad: <RefChip r={squad.ref ?? squadRef(view, squad.id)} />, tile: tLink });
    sub = !tile.revealed ? t('shell.bar.travel_fog') : <TileTagsBrief tile={tile.i} />;
    tone = 'good';
    button = (
      <PrimaryKey onClick={() => run({ cmd: 'travel', squad: squad.id, tile: tile.i })}>
        {t('shell.bar.travel_go')}
      </PrimaryKey>
    );
  } else if (tile.owned && tile.terrain === 'city' && view.facilities) {
    tileAction = true;
    // A building here: its name and level, and what it puts on a squad passing it (the plate's
    // card says the rest). An empty plot: it can be built on.
    const name = tile.usage_ref ? <RefChip r={tile.usage_ref} /> : tile.usage_state === 'housing' ? t('tile.build.housing') : null;
    const sep = <span className="bar-title-sep" aria-hidden="true">{t('shell.bar.separator')}</span>;
    const titleParts = { tile: tLink, sep, name: <span className="bar-title-name">{name ?? t('shell.bar.build_hint')}</span> };
    text = name && tile.upgrade && tile.upgrade.max > 1
      ? tn('shell.bar.building_lv', { ...titleParts, level: <span>{t('shell.bar.level', { level: tile.upgrade.level })}</span> })
      : tn('shell.bar.building', titleParts);
    sub = name ? <BuildingPass tile={tile.i} /> : <TileTagsBrief tile={tile.i} />;
    button = (
      <PrimaryKey onClick={onMore}>
        {t('shell.bar.open')}
      </PrimaryKey>
    );
  } else {
    text = tn('shell.bar.tile', { tile: tLink });
    sub = !tile.revealed
      ? tn('tile.overview.fog', { watchtower: <RefChip r={cardRef(g, 'facility.watchtower', view)} /> })
      : tile.terrain === 'barrier'
        ? tn('tile.overview.barrier', { special: <RefChip r={cardRef(g, 'special.courier', view)} /> })
        : tile.claimable && view.pace
          ? tn('tile.dispatch.claim_first', { scrap: <RefChip r={resRef(resWith('currency'))} /> })
          : <TileTagsBrief tile={tile.i} />;
  }
  if (more) {
    // The panel is open: the red key is the panel's main action, or nothing (the panel has none).
    button = primary ? (
      <PrimaryKey disabled={primary.disabled} onClick={primary.run}>
        {primary.label}
      </PrimaryKey>
    ) : null;
    if (primary?.disabled && primary.why) {
      sub = <ActionRefusal why={primary.why} shortfall={primary.shortfall} />;
      tone = 'warn';
    }
  }
  return (
    <div className={'actionbar ' + tone + (tileAction ? ' tile-actionbar' : '')}>
      <MoreKey open={more} label={t('shell.bar.more')} onClick={onMore} />
      <div className="bar-text">
        <div className="bar-main">
          <span className="bar-title">{text}</span>
          {target && squads.length > 1 && squad ? (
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

/** The bar's line for a building of ours: “队伍路过：” and the pass rows it sets off as plates; a
 *  building that gives nothing to a passing squad shows the tile's tags instead. */
function BuildingPass({ tile }: { tile: number }) {
  const g = useGlossary();
  const pass = g.tiles.find((x) => x.tile === tile)?.pass ?? [];
  if (!pass.length) return <TileTagsBrief tile={tile} />;
  return (
    <span className="row tile-brief" style={{ gap: 3 }}>
      <Term id="at.pass">
        <span className="tiny muted">{t('tile.tags.pass')}</span>
      </Term>
      {pass.map((r) => (
        <PassById key={r.id} term={r.term} name={r.name} />
      ))}
    </span>
  );
}

const LONG_PRESS_MS = 420;

/** The nav keys: four square keys (the open one in seal red, the rest bone). A tap goes there, a
 *  long press opens a peek of that page above the keys without leaving the map. */
function NavKeys({ items, current, onGo, badge, bars }: { items: NavItem[]; current: NavId; onGo: (id: NavId) => void; badge: (id: NavId) => ReactNode; bars: ReactNode }) {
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
  const pop = useRef<HTMLDivElement>(null);
  useLayer(peek !== null, 'popover', () => setPeek(null), () => [pop.current]);
  return (
    <>
      {peek ? (
        <>
          <div ref={pop} className="peek" data-layer="popover" role="dialog" aria-label={items.find((x) => x.id === peek)?.name}>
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
      <nav className="navkeys" aria-label={t('shell.nav')} data-lane="c">
        {items.map((x) => (
          <NavKey
            key={x.id}
            on={x.tabs.includes(current)}
            icon={x.icon}
            name={x.name}
            extra={x.id === 'squads' ? bars : null}
            badge={badge(x.id)}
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
          />
        ))}
      </nav>
    </>
  );
}

/** What a long press on a tab shows: the few lines of that tab worth a glance. */
function Peek({ id }: { id: NavId }) {
  const { view } = useCtx();
  const g = useGlossary();
  const todos = useTodos();
  if (id === 'squads')
    return (
      <div className="stack" style={{ gap: 6 }}>
        {view.squads.map((s) => (
          <div key={s.id} className="stack" style={{ gap: 3 }}>
            <div className="row">
              <RefChip r={s.ref ?? squadRef(view, s.id)} />
            </div>
            {s.members.map((m) => {
              const o = view.operatives.find((x) => x.id === m);
              return o ? (
                <div key={m} className="member-row">
                  <RefChip r={o.ref ?? opRef(view, o.id)} />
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
            <span className="ellipsis">{x.label}</span>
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
          <div key={n.ref.name} className="row" style={{ gap: 6 }}>
            <RefChip r={n.ref ?? cardRef(g, `unlock.${n.id}`, view)} />
            <span className="grow ellipsis">
              <Said text={n.cond} segs={n.cond_segs} />
            </span>
            <span className="num">
              {n.have}/{n.need}
            </span>
          </div>
        ))}
        {view.departments.map((d) => (
          <div key={d.id} className="row" style={{ gap: 6 }}>
            <span className="grow ellipsis">
              <RefChip r={d.ref ?? cardRef(g, `department.${d.id}`, view)} />
            </span>
            <span className={d.founded ? 'good' : 'muted'}>{d.founded ? t('panels.dept.founded') : d.ready ? t('panels.dept.ready') : `${d.have}/${d.need}`}</span>
          </div>
        ))}
      </div>
    );
  if (id === 'districts') return <div className="small">{t('shell.peek.districts', { n: view.districts.filter((d) => d.owned).length })}</div>;
  return <div className="small muted">{t('shell.peek.research')}</div>;
}

function findTodoKey(m: MatterView, tileIdx: number, view: View, todos: Todo[]): string | null {
  if (m.pending !== undefined && todos.some((x) => x.key === 'p' + m.pending)) return 'p' + m.pending;
  if (m.kind === 'alert' || m.kind === 'defend') {
    const fold = view.pending.findIndex((p) => p.kind === `${m.kind}_more` && p.tiles?.includes(tileIdx));
    if (fold >= 0 && todos.some((x) => x.key === 'p' + fold)) return 'p' + fold;
  }
  if (m.kind === 'wall' && m.squad !== undefined && todos.some((x) => x.key === 'w' + m.squad)) return 'w' + m.squad;
  return null;
}

function MatterPopover({
  tileIdx,
  todos,
  onLocateTodo,
  onOpenTilePanel,
}: {
  tileIdx: number;
  todos: Todo[];
  onLocateTodo: (key: string) => void;
  onOpenTilePanel: (tileIdx: number) => void;
}) {
  const { view, open, flyToTile, setMatterTile } = useCtx();
  const popRef = useRef<HTMLDivElement>(null);
  useLayer(
    true,
    'popover',
    () => setMatterTile(null),
    () => [popRef.current, ...document.querySelectorAll('[data-matter-tile], [data-todo-map]')],
  );
  const tTile = view.tiles[tileIdx];
  const matters = tTile?.matters ?? [];
  if (!tTile || !matters.length) return null;
  const onAct = (m: MatterView) => {
    setMatterTile(null);
    if (m.kind === 'policy' && m.district !== undefined) {
      open({ kind: 'district', district: m.district }, true);
      return;
    }
    if (m.kind === 'claim' || m.kind === 'wall') {
      flyToTile(tTile.i);
      return;
    }
    onOpenTilePanel(tTile.i);
  };
  return (
    <div ref={popRef} className="matter-pop" data-layer="popover" role="dialog" aria-label={`${tTile.ref.name} ${t('board.matter.title')}`}>
      <div className="matter-head">
        <TileLink r={tTile.ref} tile={tTile.i} />
        <b>{t('board.matter.title')}</b>
        {matters.length > 1 ? <span className="muted small">{t('board.matter.count', { n: matters.length })}</span> : null}
        <span className="grow" />
        <button type="button" className="btn ghost small" onClick={() => setMatterTile(null)} aria-label={t('tile.panel.close')} title={t('tile.panel.close')}>
          <Icon id="close" size={16} />
        </button>
      </div>
      <div className="matter-list">
        {matters.map((m, idx) => {
          const todoKey = findTodoKey(m, tTile.i, view, todos);
          const chipTone = m.level === 'urgent' ? 'bad' : m.level === 'warn' ? 'warn' : 'good';
          return (
            <div key={`${m.kind}:${idx}`} className="matter-item">
              <div className="row wrap" style={{ gap: 6 }}>
                <span className={'chip ' + chipTone}>
                  <Icon id={m.icon} size={14} />
                  {m.name}
                </span>
              </div>
              <div className="small">
                <Said text={m.text} segs={m.text_segs} />
              </div>
              <div className="row wrap" style={{ gap: 6, justifyContent: 'flex-end' }}>
                {todoKey ? (
                  <button type="button" className="btn small" onClick={() => onLocateTodo(todoKey)}>
                    {t('board.matter.in_todo')}
                  </button>
                ) : null}
                <button type="button" className="btn small primary" onClick={() => onAct(m)}>
                  {t('board.matter.act')}
                </button>
              </div>
            </div>
          );
        })}
      </div>
    </div>
  );
}

/** Everything under the map. While a page is open over the map (phones) only the tab pill stays. */
export function Dock({
  items,
  current,
  onGo,
  badge,
  routeEditor,
  wide,
}: {
  items: NavItem[];
  current: NavId;
  onGo: (id: NavId) => void;
  badge: (id: NavId) => ReactNode;
  routeEditor: ReactNode;
  /** 宽屏：摆在右栏底部，没有导航键（在右栏顶上），也没有那一行（在概况页里）。 */
  wide?: boolean;
}) {
  const { selectedTile, selectTile, view, plan, matterTile, setMatterTile } = useCtx();
  const todos = useScreenTodos();

  const [more, setMore] = useState(false);
  const wantMore = useRef<number | null>(null);
  useEffect(() => {
    if (wantMore.current !== null && selectedTile === wantMore.current && !plan) {
      wantMore.current = null;
      setMore(true);
      return;
    }
    wantMore.current = null;
    setMore(false);
  }, [selectedTile, plan]);
  useEffect(() => {
    if (matterTile !== null) setMore(false);
  }, [matterTile]);

  const tile = selectedTile !== null && view.tiles[selectedTile] ? selectedTile : null;
  const lens = useDistrictLens();
  const play = useRef<HTMLDivElement>(null);
  const sheet = more && tile !== null && !plan;
  // The tile's panel is a popover: a press outside the dock's column puts it away (and goes through).
  useLayer(sheet, 'popover', () => setMore(false), () => [play.current]);
  const matterOpen = matterTile !== null && !plan && !lens && !sheet && !!view.tiles[matterTile]?.matters?.length;

  const showTodo = (key: string) => {
    setMatterTile(null);
    locateTodo(key);
  };
  const openTilePanel = (tileIdx: number) => {
    if (selectedTile === tileIdx) setMore(true);
    else {
      wantMore.current = tileIdx;
      selectTile(tileIdx);
    }
  };
  // While planning (or reading the districts), the bar takes the room: the map stays in sight above it.
  return (
    <div className="dock" data-layer="bar">
      <div className="dock-play" ref={play} data-lane="lr">
        <SkirmishBackLine />
        {matterOpen && matterTile !== null ? (
          <MatterPopover tileIdx={matterTile} todos={todos} onLocateTodo={showTodo} onOpenTilePanel={openTilePanel} />
        ) : null}
        {sheet ? (
          <div className="more-sheet" data-layer="popover">
            <TilePanel key={tile} tile={tile} onClose={() => setMore(false)} />
          </div>
        ) : null}
        {/* the tile's panel open: it takes the room the lines above the bar had */}
        {/* one line over the keys: a fight going on, else the most urgent to-do; a selected tile's bar takes it */}
        {plan || lens || sheet || tile !== null || wide ? null : <SquadLines otherwise={<TodoLine todos={todos} />} />}
        {routeEditor ?? (
          <ActionBar
            more={more}
            onMore={() => {
              setMatterTile(null);
              if (tile === null) selectTile(null);
              else setMore((m) => !m);
            }}
          />
        )}
      </div>
      {wide ? null : <NavKeys items={items} current={current} onGo={onGo} badge={badge} bars={<SquadBars />} />}
    </div>
  );
}
