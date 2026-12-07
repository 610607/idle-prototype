import { createContext, useContext, type ReactNode } from 'react';
import type { Game } from '../engine/client';
import { t, tn, type Key } from '../i18n';
import { Icon } from '../icons';
import { resKeys } from '../resources';
import type { Plan, PlanView } from './Plan';
import type { Command, Delta, DryRun, LapsPreview, Resources, Tag, UnlockSystem, View } from '../types';
import { RefChip, resRef, Said, TileLink } from './Term';

// ---------------------------------------------------------------------------
// App context: the engine, the latest view, and the few UI actions every panel needs.

export type Sheet =
  | { kind: 'tile'; tile: number }
  | { kind: 'op'; op: number }
  /** 一个角色定义的人物页（敌人、NPC 等，#378）。 */
  | { kind: 'char'; def: string }
  | { kind: 'candidate'; candidate: number }
  | { kind: 'district'; district: number }
  /** `diagnosis`: for a stored report, its diagnosis kept with the event (`game.reportDiagnosis`),
   *  shown when the replay itself is gone (after a reload, or dropped for newer ones). */
  /** `at`: open stopped at this log entry (战况条点开的，停在地图正演到的那一条). */
  | { kind: 'report'; title: string; load: () => import('../types').BattleReport | null; diagnosis?: () => import('../types').Diagnosis | null; at?: number }
  | { kind: 'squad'; squad: number }
  /** 选人: every operative as a card, to put into a squad; `replace` swaps out that member. */
  | { kind: 'pick'; squad: number; replace?: number }
  | { kind: 'tide' };

export interface Ctx {
  game: Game;
  view: View;
  now: number;
  /** Push a page onto the workspace; `reset` starts a fresh trail; null goes back to the tab. */
  open: (s: Sheet | null, reset?: boolean) => void;
  /** The workspace trail, oldest first. */
  pages: Sheet[];
  /** Pop back to trail length n (0 = the tab itself). */
  popTo: (n: number) => void;
  /** Tile outlined on the board: the one whose actions show under the map, or where the open
   *  operative stands guard. */
  selectedTile: number | null;
  /** Show a tile's actions under the map (null closes them). `open({ kind: 'tile' })` does the same. */
  selectTile: (tile: number | null) => void;
  /** Ask before something hard to undo. */
  confirm: (c: ConfirmAsk) => void;
  /** Run a command; shows the error as a toast. Returns success. */
  run: (cmd: Command, okText?: string) => boolean;
  toast: (text: string, error?: boolean) => void;
  /** 出击规划: the plan being drawn (taps on the board put anchors down), or null. */
  plan: Plan | null;
  setPlan: (p: Plan | null) => void;
  /** The engine's previews of `plan`. */
  planPreview: PlanView | null;
  /** A facility picked in the buildings tab, waiting for the player to tap the plot it goes on. */
  placing: string | null;
  setPlacing: (f: string | null) => void;
  /** What changed while the player was away (shown once, in the idle dropdown). */
  away: Away | null;
  clearAway: () => void;
  focusTile: number | null;
  setFocusTile: (t: number | null) => void;
  /** Monotonic counter bumped each time a coordinate ref flies the camera to a tile. */
  flySeq: number;
  flyToTile: (tile: number) => void;
  /** Tile whose overhead matter detail popover is currently open (null when closed). */
  matterTile: number | null;
  setMatterTile: (tile: number | null) => void;
  /** Name of the workspace tab the trail started from. */
  tabName: string;
  /** Switch the workspace to the squads or a tab (closing any open pages). */
  goTab: (t: WorkTab) => void;
  /** Close whatever is open over the map. */
  toMap: () => void;
  /** Ask, then drop this game and go back to the start screen. */
  restart: () => void;
}

/** The workspace: the squads on top, then one of the tabs below them. */
export type WorkTab = 'squads' | 'roster' | 'build' | 'districts' | 'research' | 'hq' | 'out';

export interface ConfirmAsk {
  title: string;
  body: ReactNode;
  ok: string;
  danger?: boolean;
  onOk: () => void;
}

/** What happened between leaving and coming back. */
export interface Away {
  secs: number;
  res: { key: string; n: number }[];
  /** Tiles gained (negative: lost). */
  tiles: number;
  /** New log lines. */
  events: number;
}

/** Shorter absences get no summary. */
const AWAY_MIN_SECS = 300;

export function awaySummary(prev: View, next: View): Away | null {
  const secs = next.time - prev.time;
  if (secs < AWAY_MIN_SECS || prev.cycle !== next.cycle || next.pace) return null;
  const res = resKeys().map((key) => ({ key, n: (next.resources[key] ?? 0) - (prev.resources[key] ?? 0) })).filter((r) => r.n !== 0);
  const owned = (v: View) => v.tiles.filter((x) => x.owned).length;
  const seen = prev.events[0]?.id ?? -1;
  return { secs, res, tiles: owned(next) - owned(prev), events: next.events.filter((e) => e.id > seen).length };
}

export const GameCtx = createContext<Ctx | null>(null);
export function useCtx(): Ctx {
  const c = useContext(GameCtx);
  if (!c) throw new Error('no game context');
  return c;
}

/** 词条元件（RefChip、Said 等）只用到的几样：局面、视图、开页、飞格子。单独放一个上下文，
 *  选中格、时间、弹层这些变了不惊动满页的词条牌（它们只在视图换了、或自己的参数变了时重画）。 */
export type RefCtxValue = Pick<Ctx, 'game' | 'view' | 'open' | 'flyToTile'>;
export const RefCtx = createContext<RefCtxValue | null>(null);
export function useRefCtx(): RefCtxValue {
  const c = useContext(RefCtx);
  if (!c) throw new Error('no game context');
  return c;
}

// ---------------------------------------------------------------------------
// Formatting


export function fmtIn(secs: number): string {
  if (secs <= 0) return t('common.time.now');
  if (secs < 60) return t('common.time.s', { s: secs });
  const m = Math.floor(secs / 60);
  if (m < 60) return t('common.time.m', { m });
  const h = Math.floor(m / 60);
  const mm = m % 60;
  if (h < 48) return mm ? t('common.time.hm', { h, mm }) : t('common.time.h', { h });
  return t('common.time.dh', { d: Math.floor(h / 24), h: h % 24 });
}

export function fmtAgo(secs: number): string {
  if (secs < 60) return t('common.time.just_now');
  return t('common.time.ago', { t: fmtIn(secs) });
}

export function fmtClock(t: number): string {
  const d = new Date(t * 1000);
  return `${String(d.getHours()).padStart(2, '0')}:${String(d.getMinutes()).padStart(2, '0')}`;
}

export function fmtRate(v: number): string {
  // income arrives x100 per hour
  const x = v / 100;
  return (x >= 0 ? '+' : '') + (Number.isInteger(x) ? x.toFixed(0) : x.toFixed(1));
}

/** Whether a system's blocks and buttons show: not in the view's `locked` list (as the text client). */
export function shows(view: View, sys: UnlockSystem): boolean {
  return !view.locked?.includes(sys);
}

/** A fast map (home): an hour of output comes in well under an hour, so rates read per minute. */
export function fastPace(view: View): boolean {
  return !!view.pace && 3600 / Math.max(1, view.pace.output_mult) < 3600;
}

/** An income (x100 per hour) as the map counts it: per minute on a fast map, per hour otherwise. */
export function fmtIncome(view: View, v: number): string {
  if (!fastPace(view)) return t('delta.per_hour', { v: fmtRate(v) });
  const x = v / 6000;
  return t('common.rate.per_min', { v: (x >= 0 ? '+' : '') + (Number.isInteger(x) ? x.toFixed(0) : x.toFixed(1)) });
}

/** Seconds since the cycle began as m:ss (a fixed map counts in seconds). */
export function fmtElapsed(secs: number): string {
  const s = Math.max(0, Math.floor(secs));
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;
}

/** A facility's name and icon from the content (the build menu may still be locked). */
type FacilityLite = { id: string; name: string; icon: string; output?: Record<string, number> };
export function facilityDef(game: Game, id: string): FacilityLite | undefined {
  return (game.content.facilities as FacilityLite[]).find((f) => f.id === id);
}

/** 整圈连算: one line on how a standing route goes when run lap after lap. */
export function LapsLine({ laps, view }: { laps: LapsPreview | null; view: View }) {
  if (!laps || !laps.laps.length) return null;
  const n = laps.laps.length;
  const last = laps.laps[n - 1]!;
  const tile = last.tile !== undefined && view.tiles[last.tile] ? <TileLink tile={last.tile} /> : '';
  const key = last.verdict === 'clear' ? (laps.steady ? 'laps.steady' : 'laps.clear') : `laps.${last.verdict}`;
  const tone = last.verdict === 'clear' ? (laps.steady ? 'good' : 'muted') : 'warn';
  return (
    <div className={`small ${tone}`}>
      {t('laps.title')}
      {tn(key as Key, { n, hp: last.hp_pct, down: last.down, station: last.station ?? 0, tile })}
    </div>
  );
}

export const OUTCOME_NAMES: Record<string, string> = {
  victory: t('outcome.victory'),
  planned: t('outcome.planned'),
  emergency: t('outcome.emergency'),
  wipe: t('outcome.wipe'),
};

export const DIAL_NAMES: Record<string, string> = { mine: t('dial.mine'), balance: t('dial.balance'), seal: t('dial.seal') };

/** Squad colours; the values live in style.css (--squad-0, --squad-1). */
export const SQUAD_HEX = ['var(--squad-0)', 'var(--squad-1)'];

export function squadColor(view: View, squadId: number): string {
  const i = view.squads.findIndex((s) => s.id === squadId);
  return SQUAD_HEX[i % SQUAD_HEX.length] ?? 'var(--ink-2)';
}

/** Tag colours: a state tag's lives in style.css (`--tag-<id>`); an origin tag (no colour of its
 *  own) takes the brass. Any tag id works: the table is read from the content (`Term.tsx`). */
export const TAG_HEX: Record<Tag, string> = new Proxy({} as Record<Tag, string>, {
  get: (_, id) => `var(--tag-${String(id)}, var(--hazard-lit))`,
});

/** Short name of a workspace page, for breadcrumbs. */
export function pageLabel(view: View, s: Sheet): string {
  switch (s.kind) {
    case 'tile':
      return view.tiles[s.tile]?.ref.name ?? t('common.crumb.tile');
    case 'op':
      return view.operatives.find((o) => o.id === s.op)?.ref.name ?? t('common.crumb.op');
    case 'char':
      return t('sheets.char.title');
    case 'candidate':
      return view.candidates?.find((c) => c.id === s.candidate)?.op.ref.name ?? t('common.crumb.candidate');
    case 'district':
      return view.districts.find((d) => d.id === s.district)?.ref.name ?? t('common.crumb.district');
    case 'report':
      return t('common.crumb.report');
    case 'squad':
      return view.squads.find((q) => q.id === s.squad)?.ref.name ?? t('common.crumb.squad');
    case 'pick':
      return t('common.crumb.pick');
    case 'tide':
      return t('common.crumb.tide');
  }
}

// ---------------------------------------------------------------------------
// Small components

// The tag chip and the 带/读 rows live with the glossary card they open (`Term.tsx`).
export { TagChip, TagIO } from './Term';

export function Cost({ cost, have, shortfall }: { cost: Resources; have?: Resources; shortfall?: boolean }) {
  const parts = resKeys().filter((k) => (cost[k] ?? 0) > 0);
  if (!parts.length) return <span className="faint">{t('common.cost.free')}</span>;
  return (
    <span className="row wrap cost">
      {shortfall ? <span>{t('common.cost.shortfall')}</span> : null}
      {parts.map((k) => {
        const r = resRef(k);
        const n = cost[k]!;
        const accessibleName = shortfall ? t('err.shortfall', { list: t('err.shortfall_item', { n, name: r.name }) }) : undefined;
        return <RefChip key={k} r={r} n={n} compact bad={shortfall || (!!have && (have[k] ?? 0) < n)} accessibleName={accessibleName} />;
      })}
    </span>
  );
}

export function Bar({ value, max, tone }: { value: number; max: number; tone?: 'good' | 'bad' | 'warn' }) {
  const pct = Math.max(0, Math.min(100, (value / Math.max(1, max)) * 100));
  return (
    <div className={'bar ' + (tone ?? '')}>
      <i style={{ width: pct + '%' }} />
    </div>
  );
}

/** Health with the shield on its end, in the shield's colour. Past the top the bar holds health
 *  plus shield, so both squeeze to fit. */
export function HpShieldBar({ hp, max, shield, tone }: { hp: number; max: number; shield: number; tone?: 'good' | 'bad' | 'warn' }) {
  const whole = Math.max(1, max, hp + shield);
  const h = (Math.max(0, hp) / whole) * 100;
  const s = (Math.max(0, shield) / whole) * 100;
  return (
    <div className={'bar ' + (tone ?? '')} style={{ marginTop: 2 }}>
      <i style={{ width: h + '%' }} />
      {s > 0 ? <i className="shield" style={{ left: h + '%', width: s + '%' }} /> : null}
    </div>
  );
}

export function Rarity({ r, name }: { r: number; name: string }) {
  return <span className={`rarity r${r}`}>{name}</span>;
}

/** A catalog template as a pattern that matches its rendered text (`{x}` matches anything). */
function templateRe(key: Key): RegExp {
  const parts = t(key).split(/\{[A-Za-z0-9_]+\}/);
  return new RegExp('^' + parts.map((p) => p.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')).join('(.*?)') + '$');
}
const PER_HOUR = templateRe('delta.per_hour');
/** Dry-run rows about systems a map may not have open: (label pattern, shown while). */
const DELTA_GATES: [RegExp, (v: View) => boolean][] = [
  [templateRe('delta.border'), (v) => !!v.threat],
  [templateRe('delta.tide_lost'), (v) => !!v.threat],
  [templateRe('delta.lost_tiles'), (v) => !!v.threat],
  [templateRe('delta.alerts'), (v) => !!v.threat],
  [templateRe('delta.self_sufficient'), (v) => !!v.threat],
  [templateRe('delta.power'), (v) => !!v.power],
  // A fixed map's districts do not build up talent (home): its row would only mislead.
  [templateRe('delta.talent'), (v) => !v.pace],
];

/** A dry-run value as this map counts it: "x/时" (per hour of the pace) becomes per minute on a fast map. */
function deltaValue(view: View, s: string): string {
  if (!fastPace(view)) return s;
  const m = PER_HOUR.exec(s);
  const x = m ? Number(m[1]) : NaN;
  if (!m || Number.isNaN(x)) return s;
  const perMin = (x * 60) / (3600 / Math.max(1, view.pace!.output_mult));
  return t('common.rate.per_min', { v: (m[1]!.startsWith('+') ? '+' : '') + (Number.isInteger(perMin) ? perMin.toFixed(0) : perMin.toFixed(1)) });
}

export function DeltaList({ deltas: all }: { deltas: Delta[] }) {
  const { view } = useCtx();
  // Rows that do not move, and rows about a system that is not open here, say nothing.
  const deltas = all.filter((d) => d.before !== d.after && DELTA_GATES.every(([re, open]) => !re.test(d.label) || open(view)));
  if (!deltas.length) return <div className="delta-empty">{t('common.delta.empty')}</div>;
  return (
    <div className="deltas">
      {deltas.map((d, i) => (
        <DeltaRow key={i} d={{ ...d, before: deltaValue(view, d.before), after: deltaValue(view, d.after) }} />
      ))}
    </div>
  );
}

function DeltaRow({ d }: { d: Delta }) {
  return (
    <>
      <span>
        <Said text={d.label} />
      </span>
      <span className="num muted">{d.before}</span>
      <span className="arrow">→</span>
      <span className={'num after ' + (d.better ? 'good' : 'bad')}>{d.after}</span>
    </>
  );
}

/** A dry-run block: what the command would change, decided by the engine. */
export function DryRunView({ dry }: { dry: DryRun | null }) {
  if (!dry) return null;
  if (!dry.ok)
    return (
      <div className="bad small">
        <Said text={dry.error} />
      </div>
    );
  return (
    <div className="stack" style={{ gap: 6 }}>
      <DeltaList deltas={dry.deltas} />
      {dry.irreversible ? <div className="warn small">{t('common.dry.irreversible')}</div> : null}
    </div>
  );
}

/** 按钮里嵌了可点开的引用牌子（如 `<Cost>`、`<RefChip>`）时，不用原生 `disabled`
 * （禁用的 `<button>` 在浏览器里会吞掉子元素的点击，玩家缺资源时反而点不开资源说明卡），
 * 改用 `aria-disabled` 置灰并拦住按钮自己的动作。 */
export function softDisabled(off: boolean | undefined, onClick?: () => void) {
  return {
    'aria-disabled': off ? ('true' as const) : undefined,
    tabIndex: off ? -1 : undefined,
    onClick: off ? undefined : onClick,
  };
}

/** A page in the workspace. `aside` becomes a second column once the workspace is wide. */
export function Page({
  title,
  icon,
  onClose,
  children,
  aside,
  extra,
  wideRight,
  selfTerm,
  noCrumbs,
}: {
  noCrumbs?: boolean;
  title: ReactNode;
  icon?: string;
  onClose: () => void;
  children: ReactNode;
  aside?: ReactNode;
  extra?: ReactNode;
  wideRight?: boolean;
  selfTerm?: string;
}) {
  const { pages, popTo, view, tabName } = useCtx();
  return (
    <div className="page" data-self-term={selfTerm}>
      <div className="page-head">
        <button className="btn ghost small" onClick={onClose} aria-label={t('common.page.back')} title={t('common.page.back_title')}>
          <Icon id="chevron-right" className="flip" /> {t('common.page.back')}
        </button>
        {icon ? <Icon id={icon} size={32} /> : null}
        <div className="grow" style={{ minWidth: 0 }}>
          <div className="crumbs ellipsis" hidden={noCrumbs}>
            <button onClick={() => popTo(0)}>{tabName}</button>
            {pages.slice(0, -1).map((p, k) => (
              <span key={k}>
                {' › '}
                <button onClick={() => popTo(k + 1)}>{pageLabel(view, p)}</button>
              </span>
            ))}
          </div>
          <h2 className="ellipsis">{title}</h2>
        </div>
        {extra}
      </div>
      <div className="pane">
        {aside ? (
          <div className={'split' + (wideRight ? ' wide-right' : '')}>
            <div className="col">{children}</div>
            <div className="col">{aside}</div>
          </div>
        ) : (
          children
        )}
      </div>
    </div>
  );
}

export function ConfirmDialog({ ask, onDone }: { ask: ConfirmAsk; onDone: () => void }) {
  return (
    <div className="scrim" data-layer="modal" onClick={onDone}>
      <div className="dialog stack" role="dialog" aria-modal="true" onClick={(e) => e.stopPropagation()}>
        <h2 style={{ fontSize: 20 }}>{ask.title}</h2>
        <div className="small muted">{ask.body}</div>
        <div className="row" style={{ justifyContent: 'flex-end', marginTop: 6 }}>
          <button className="btn ghost" onClick={onDone}>
            {t('common.confirm.cancel')}
          </button>
          <button
            className={'btn ' + (ask.danger ? 'danger' : 'primary')}
            onClick={() => {
              ask.onOk();
              onDone();
            }}
          >
            {ask.ok}
          </button>
        </div>
      </div>
    </div>
  );
}

/** Enamel colour of a section's badge: what kind of thing the plate holds. */
export type Tone = 'hazard' | 'bad' | 'good' | 'rift' | 'elec' | 'rust' | 'steel';

/** A steel plate with a stencilled header. `tone` paints the header badge; `flush` drops the plate
 *  (for sections that sit inside a card of their own). */
export function Section({
  title,
  icon,
  hint,
  tone,
  flush,
  id,
  children,
}: {
  title: ReactNode;
  icon?: string;
  hint?: ReactNode;
  tone?: Tone;
  flush?: boolean;
  id?: string;
  children: ReactNode;
}) {
  return (
    <section id={id} className={'section tone-' + (tone ?? 'steel') + (flush ? ' flush' : '')}>
      <div className="section-title">
        {icon ? (
          <span className="section-badge">
            <Icon id={icon} size={16} />
          </span>
        ) : null}
        <h3>{title}</h3>
        {hint ? <span className="hint">{hint}</span> : null}
      </div>
      <div className="section-body">{children}</div>
    </section>
  );
}
