import { createContext, memo, useContext, useMemo, useSyncExternalStore, type CSSProperties, type KeyboardEvent, type ReactNode } from 'react';
import type { Game } from '../engine/client';
import { t, tn, type Key } from '../i18n';
import { Icon } from '../icons';
import { resIcon, resKeys, resName } from '../resources';
import type {
  DefendRowView,
  Diagnosis,
  DoctrineView,
  Glossary,
  GlossaryRow,
  PassedView,
  ReactionLinks,
  Ref,
  RefCard,
  RefKind,
  Seg,
  Tag,
  TagDef,
  View,
} from '../types';
import { useCtx, useRefCtx } from './common';
import { useLayer } from './layers';
import { Button } from './kit';

// ---------------------------------------------------------------------------
// 统一引用元件与词条卡（docs/ref-contract.md、docs/design-v2-ui.md 第八节与第十二节第 7 条）：
// 所有概念（标签、反应、建筑、敌人族、学说、资源、队员、候选人、小队、街区、格子坐标、装备、
// 特质、技能等）只走 `RefChip` 一个入口，按 `Ref.open` 决定点开行为（词条卡 / 详情面板 / 镜头飞到格子）；
// 引擎写好的句子走 `Said` 按分段表渲染。

// ---- 回放里提前见到的反应（引擎要等整趟行程结束才记入图鉴，网页当场揭晓） ----

const seenBy = new WeakMap<Game, Set<string>>();
let seenRev = 0;
const seenSubs = new Set<() => void>();
const SEEN_KEY = 'idle-proto/v1/rx-seen';
const saveOf = new WeakMap<Game, string>();

function readSeen(save: string): string[] {
  try {
    const x = JSON.parse(localStorage.getItem(SEEN_KEY) ?? 'null') as { save?: string; ids?: string[] } | null;
    return x?.save === save && Array.isArray(x.ids) ? x.ids : [];
  } catch {
    return [];
  }
}

function writeSeen(save: string, ids: string[]) {
  try {
    localStorage.setItem(SEEN_KEY, JSON.stringify({ save, ids }));
  } catch {
    // localStorage 不可用时仅当页内保持揭晓
  }
}

function hydrateSeen(game: Game, save: string): boolean {
  const was = saveOf.get(game);
  if (was === save) return false;
  saveOf.set(game, save);
  const ids = readSeen(save);
  let set = seenBy.get(game);
  if (!set) seenBy.set(game, (set = new Set()));
  const before = set.size;
  if (was !== undefined) set.clear();
  ids.forEach((id) => set.add(id));
  writeSeen(save, [...set]);
  return was !== undefined || set.size !== before;
}

export function noteSeen(game: Game, id: string) {
  let set = seenBy.get(game);
  if (!set) seenBy.set(game, (set = new Set()));
  if (set.has(id)) return;
  set.add(id);
  const save = saveOf.get(game);
  if (save) writeSeen(save, [...set]);
  seenRev++;
  seenSubs.forEach((f) => f());
}

function useSeenRev(): number {
  return useSyncExternalStore(
    (f) => {
      seenSubs.add(f);
      return () => seenSubs.delete(f);
    },
    () => seenRev,
  );
}

export function revealed(row: GlossaryRow): GlossaryRow {
  if (!row.reveal) return row;
  return {
    ...row,
    known: true,
    name: row.reveal.name,
    effects: row.reveal.effects,
    effects_segs: row.reveal.effects_segs ?? row.effects_segs,
    line: row.reveal.line,
    line_segs: row.reveal.line_segs ?? row.line_segs,
    rumor: undefined,
    reveal: undefined,
  };
}

function withSeen(g: Glossary, seen: Set<string> | undefined): Glossary {
  if (!seen?.size) return g;
  const fix = (r: GlossaryRow) => (r.reveal && seen.has(r.id) ? revealed(r) : r);
  const cardName = (id: string) => g.terms.find((x) => x.id === `reaction.${id}`)?.row?.reveal?.name;
  return {
    ...g,
    terms: g.terms.map((x) => {
      if (x.kind === 'tag' && x.family === 'reaction') {
        const id = x.id.slice('tag.'.length);
        const name = seen.has(id) ? cardName(id) : undefined;
        if (name) x = { ...x, name };
      }
      const row = x.row ? fix(x.row) : undefined;
      const groups = x.groups?.map((gr) => ({ ...gr, rows: gr.rows.map(fix) }));
      if (row && row !== x.row) return { ...x, name: row.name, text: row.effects.join(t('term.sep')), row, groups };
      return { ...x, groups };
    }),
  };
}

let raw: { game: Game; rev: number; g: Glossary } | null = null;
let cache: { game: Game; rev: number; seen: number; g: Glossary } | null = null;
export function useGlossary(): Glossary {
  const { game, view } = useRefCtx();
  const seen = useSeenRev();
  if (hydrateSeen(game, `${view.started_at}:${view.cycle}`)) cache = null;
  if (!raw || raw.game !== game || raw.rev !== view.revision) {
    raw = { game, rev: view.revision, g: game.glossary() };
  }
  if (!cache || cache.game !== game || cache.rev !== view.revision || cache.seen !== seen) {
    cache = { game, rev: view.revision, seen, g: withSeen(raw.g, seenBy.get(game)) };
  }
  return cache.g;
}

/** 按 `<kind>.<id>` 在 `terms` 与 `more` 两张表里查词条卡。 */
export function findCard(g: Glossary, id: string): RefCard | undefined {
  return (g.terms as RefCard[]).find((x) => x.id === id) ?? g.more?.find((x) => x.id === id);
}

// ---- 词条卡栈 ----

let trail: string[] = [];
const listeners = new Set<() => void>();
function emit(next: string[]) {
  trail = next;
  listeners.forEach((f) => f());
}
function subscribe(f: () => void) {
  listeners.add(f);
  return () => listeners.delete(f);
}

export function openTerm(id: string, fresh?: boolean) {
  if (trail[trail.length - 1] === id) return;
  emit(fresh ? [id] : [...trail, id]);
}

export function closeTerms() {
  emit([]);
}

const InCard = createContext(false);

// ---- 标签与引用辅助构造（给只有 id 的数据点拼标准 Ref） ----

export function tagDef(game: Game, tag: Tag): TagDef | undefined {
  return game.content.tags.find((d) => d.id === tag);
}

export function stateTags(game: Game): TagDef[] {
  return game.content.tags.filter((d) => d.family === 'state');
}

export function heldTags(game: Game): TagDef[] {
  return game.content.tags.filter((d) => d.family === 'state' || d.family === 'reaction');
}

export function shieldLike(d: TagDef): boolean {
  return !!d.backed_by;
}

export function tagColor(tag: Tag): string {
  return `var(--tag-${tag}, var(--hazard-lit))`;
}

function tagFill(tag: Tag): string {
  return `var(--tagfill-${tag}, var(--tagfill-origin))`;
}

export function resRef(k: string): Ref {
  return { kind: 'res', id: k, term: `res.${k}`, name: resName(k), icon: resIcon(k), open: 'card' };
}

export function tagRef(game: Game, g: Glossary, tag: Tag): Ref {
  const def = tagDef(game, tag);
  if (def?.family === 'reaction') {
    const row = g.terms.find((x) => x.id === `reaction.${tag}`)?.row;
    return {
      kind: 'tag',
      id: tag,
      term: `tag.${tag}`,
      name: row?.known ? row.name : t('term.rx_unknown'),
      icon: def.icon,
      open: 'card',
      family: 'reaction',
    };
  }
  return {
    kind: 'tag',
    id: tag,
    term: `tag.${tag}`,
    name: def?.name ?? tag,
    icon: def?.icon ?? `tag-${tag}`,
    open: 'card',
    family: def?.family ?? 'state',
  };
}

export function rxRef(g: Glossary, termOrId: string, opts?: { name?: string; known?: boolean }): Ref {
  const id = termOrId.startsWith('reaction.') ? termOrId.slice('reaction.'.length) : termOrId;
  const term = `reaction.${id}`;
  const card = findCard(g, term);
  const known = opts?.known ?? card?.row?.known ?? true;
  return {
    kind: 'reaction',
    id,
    term: known ? term : 'at.target',
    name: known ? (card?.row?.name ?? opts?.name ?? card?.name ?? id) : t('term.rx_unknown'),
    icon: card?.icon || undefined,
    open: 'card',
    at: card?.row?.at,
  };
}

export function tileRef(view: View, tile: number | undefined): Ref | undefined {
  if (tile === undefined) return undefined;
  return view.tiles[tile]?.ref;
}

export function opRef(view: View, id: number | undefined): Ref | undefined {
  if (id === undefined) return undefined;
  const o = view.operatives.find((x) => x.id === id);
  return o?.ref;
}

export function squadRef(view: View, id: number | undefined): Ref | undefined {
  if (id === undefined) return undefined;
  const s = view.squads.find((x) => x.id === id);
  return s?.ref;
}

export function districtRef(view: View, id: number | undefined): Ref | undefined {
  if (id === undefined) return undefined;
  const d = view.districts.find((x) => x.id === id);
  return d?.ref;
}

export function cardRef(g: Glossary, termId: string, view?: View): Ref | undefined {
  const c = findCard(g, termId);
  if (!c) return undefined;
  const id = c.id.slice(c.kind.length + 1);
  const color = c.kind === 'district' ? view?.districts.find((d) => String(d.id) === id)?.color : undefined;
  return {
    kind: c.kind,
    id,
    term: c.id,
    name: c.name,
    icon: c.icon || undefined,
    open: c.open ?? 'card',
    family: c.family,
    color,
  };
}

/** 战报沙盘与统计表里的单位只带名字：按阵营解析回队员、建筑或敌人引用（民兵等临时守军无词条则留纯文字）。 */
export function unitRef(g: Glossary, view: View, name: string, side: 'ally' | 'enemy', fixture?: boolean): Ref | undefined {
  if (fixture) {
    const f = findCardFromName(g, 'facility', name);
    return f ? cardRef(g, f.id, view) : undefined;
  }
  if (side === 'ally') {
    const o = view.operatives.find((x) => x.ref.name === name);
    if (o) return opRef(view, o.id);
    const f = findCardFromName(g, 'facility', name);
    return f ? cardRef(g, f.id, view) : undefined;
  }
  const e = findCardFromName(g, 'enemy', name);
  if (e) return cardRef(g, e.id, view);
  const f = findCardFromName(g, 'facility', name);
  return f ? cardRef(g, f.id, view) : undefined;
}

function findCardFromName(g: Glossary, kind: RefKind, name: string): RefCard | undefined {
  return (g.terms as RefCard[]).find((x) => x.kind === kind && x.name === name) ?? g.more?.find((x) => x.kind === kind && x.name === name);
}

// ---- 统一点开动作（card / panel / fly） ----

export function useRefAct(r: Ref | undefined | null, forceTerm?: string) {
  const { open, flyToTile } = useRefCtx();
  const inCard = useContext(InCard);
  if (!r) return null;
  const term = forceTerm ?? r.term;
  const go = (e: { stopPropagation: () => void; preventDefault: () => void }) => {
    e.stopPropagation();
    e.preventDefault();
    if (r.open === 'fly') {
      closeTerms();
      const ti = Number(r.id);
      if (!Number.isNaN(ti)) flyToTile(ti);
      return;
    }
    if (r.open === 'panel') {
      if (inCard) closeTerms();
      const num = Number(r.id);
      if (r.kind === 'op') open({ kind: 'op', op: num });
      else if (r.kind === 'candidate') open({ kind: 'candidate', candidate: num });
      else if (r.kind === 'squad') open({ kind: 'squad', squad: num });
      else if (r.kind === 'district') open({ kind: 'district', district: num });
      return;
    }
    openTerm(term, !inCard);
  };
  return {
    'data-term': term,
    'data-open': r.open,
    role: 'button' as const,
    tabIndex: 0,
    onClick: go,
    onKeyDown: (e: KeyboardEvent) => {
      if (e.key === 'Enter' || e.key === ' ') go(e);
    },
  };
}

// ---- 统一元件 RefChip ----

export type CompactMode = boolean | 'icon' | 'dot';

/** 两个引用指的是同一样东西、长得一样（视图每次重建都给新对象，按字段比）。 */
function sameRef(a: Ref | null | undefined, b: Ref | null | undefined): boolean {
  if (a === b) return true;
  if (!a || !b) return false;
  return (
    a.kind === b.kind &&
    a.id === b.id &&
    a.term === b.term &&
    a.name === b.name &&
    a.icon === b.icon &&
    a.open === b.open &&
    a.family === b.family &&
    a.color === b.color &&
    a.at === b.at &&
    a.xy?.[0] === b.xy?.[0] &&
    a.xy?.[1] === b.xy?.[1]
  );
}

/** 词条元件的参数比较：引用按字段比，其余按值比（子节点按身份）。一样就不重画；
 *  视图、词条表换了由上下文（RefCtx）让它们重画。 */
function sameRefProps(a: Record<string, unknown>, b: Record<string, unknown>): boolean {
  const ka = Object.keys(a);
  if (ka.length !== Object.keys(b).length) return false;
  for (const k of ka) {
    if (!(k in b)) return false;
    if (k === 'r' ? !sameRef(a[k] as Ref | null | undefined, b[k] as Ref | null | undefined) : !Object.is(a[k], b[k])) return false;
  }
  return true;
}

const reactionArt = import.meta.glob('../assets/reactions/*.png', { eager: true, query: '?url', import: 'default' }) as Record<string, string>;

export const RefChip = memo(function RefChip({
  r,
  n,
  compact,
  second,
  known,
  off,
  bad,
  accessibleName,
  children,
}: {
  r: Ref | undefined | null;
  n?: number | string;
  compact?: CompactMode;
  second?: boolean;
  known?: boolean;
  off?: boolean;
  bad?: boolean;
  accessibleName?: string;
  children?: ReactNode;
}) {
  const { game, view } = useRefCtx();
  const g = useGlossary();
  const unseenWord = t('view.codex.unseen');
  const rxRow = r && (r.kind === 'reaction' || (r.kind === 'tag' && r.family === 'reaction')) ? g.terms.find((x) => x.id === `reaction.${r.id}`)?.row : undefined;
  const isRx = !!r && (r.kind === 'reaction' || (r.kind === 'tag' && r.family === 'reaction'));
  const isKnown = isRx ? (known ?? (rxRow ? rxRow.known : r.name !== unseenWord && r.name !== t('term.rx_unknown'))) : true;
  const actTerm = r && r.kind === 'reaction' && !isKnown ? 'at.target' : r?.term;
  const act = useRefAct(r, actTerm);
  if (!r || !act) return <>{children}</>;
  // 藏名字的开局里还没亮的标签和反应：只写白话，不画牌子、不开卡（#267）
  const plain = hiddenPlain(view, r);
  if (plain !== undefined) {
    return (
      <span className="plain-ref" data-hidden-ref>
        {plain}
        {typeof n === 'number' && n > 1 ? <span className="num">×{n}</span> : null}
      </span>
    );
  }

  // 反应与反应牌：深底金字 + ✦（第二段反应 ✦✦），未发现前显示“未知反应 ？”
  if (isRx) {
    const label = isKnown ? (rxRow?.name ?? r.name) : t('term.rx_unknown');
    const isSecond = second ?? !!rxRow?.by;
    const art = isKnown ? reactionArt[`../assets/reactions/react-${r.id.replaceAll('_', '-')}.png`] : undefined;
    const countNode = typeof n === 'number' ? (n > 1 ? <span className="num">×{n}</span> : null) : n !== undefined ? <span className="num">{n}</span> : null;
    return (
      <span
        className={'chip rx-chip' + (isKnown ? '' : ' unseen') + (isSecond ? ' second' : '') + (compact ? ' compact' : '') + (art ? ' rx-art' : '')}
        title={label}
        aria-label={compact ? label : undefined}
        {...act}
      >
        {art ? <img className="rx-icon" src={art} alt="" width="16" height="16" /> : null}
        {compact ? null : <span className="chip-name">{children ?? label}</span>}
        {countNode}
      </span>
    );
  }

  // 标签牌：完整档（图标 + 名字 + 层数）、紧凑图标档（只画图标）、紧凑色点档（棋盘远景的小色块）
  if (r.kind === 'tag') {
    const def = tagDef(game, r.id);
    const icon = r.icon || def?.icon || `tag-${r.id}`;
    const label = r.name || def?.name || r.id;
    const countNode = typeof n === 'number' ? (n > 1 ? <span className="num">×{n}</span> : null) : n !== undefined ? <span className="num">{n}</span> : null;
    if (compact === 'dot') {
      return <span className="chip tag dot" style={{ '--tc': tagColor(r.id) } as CSSProperties} title={label} aria-label={label} {...act} />;
    }
    if (compact) {
      return (
        <span className="chip tag compact" style={{ '--tc': tagFill(r.id) } as CSSProperties} title={label} aria-label={label} {...act}>
          <span className="chip-ico">
            <Icon id={icon} size={16} />
          </span>
          {countNode}
        </span>
      );
    }
    return (
      <span className="chip tag" style={{ '--tc': tagFill(r.id) } as CSSProperties} title={label} {...act}>
        <span className="chip-ico">
          <Icon id={icon} size={16} />
        </span>
        <span className="chip-name">{children ?? label}</span>
        {countNode}
      </span>
    );
  }

  // 敌人族：和归属标签同形的族牌
  if (r.kind === 'kin') {
    const card = findCard(g, r.term);
    const icon = r.icon || card?.icon || 'wave';
    return (
      <span className={'chip tag kin-chip' + (compact ? ' compact' : '')} title={r.name} aria-label={compact ? r.name : undefined} {...act}>
        <span className="chip-ico">
          <Icon id={icon} size={16} />
        </span>
        {compact ? null : <span className="chip-name">{children ?? r.name}</span>}
      </span>
    );
  }

  // 格子坐标：等宽坐标小牌，点一下镜头飞过去
  if (r.kind === 'tile') {
    return (
      <span className={'chip tile-chip num' + (compact ? ' compact' : '')} title={r.name} {...act}>
        <span className="chip-name">{children ?? r.name}</span>
      </span>
    );
  }

  // 街区：带街区主色方块的街区牌，点开街区面板（优先读实时视图里的色号，改色后各处同步变）
  if (r.kind === 'district') {
    const colorIdx = view.districts.find((d) => String(d.id) === r.id)?.color ?? r.color ?? 0;
    const hex = game.content.district_colors[colorIdx]?.rgb ?? 'var(--hazard)';
    return (
      <span className={'chip ref-chip dist-chip' + (compact ? ' compact' : '')} title={r.name} aria-label={compact ? r.name : undefined} {...act}>
        <i className="chip-swatch" style={{ background: hex }} aria-hidden />
        {compact ? null : <span className="chip-name">{children ?? r.name}</span>}
      </span>
    );
  }

  // 其余概念（建筑、学说、资源、队员、候选人、小队、敌人、装备、特质、技能、职阶、职业、政策、部门、解锁、规则等）
  const card = r.icon ? undefined : findCard(g, r.term);
  const icon = r.icon || card?.icon || (r.kind === 'res' ? resIcon(r.id) : '');
  return (
    <span
      className={
        'chip ref-chip' +
        (r.kind === 'doctrine' ? ' doc-chip' : '') +
        (off ? ' off' : '') +
        (bad ? ' bad' : '') +
        (compact ? ' compact' : '')
      }
      title={r.name}
      aria-label={accessibleName ?? (compact ? r.name : undefined)}
      data-inactive={off || undefined}
      {...act}
    >
      {icon ? (
        <span className="chip-ico">
          <Icon id={icon} size={14} />
        </span>
      ) : null}
      {compact ? null : <span className="chip-name">{children ?? r.name}</span>}
      {n !== undefined ? <span className="num">{n}</span> : null}
    </span>
  );
}, sameRefProps);

/** 界面用语与场合词（`word.*`、`at.*`、`family.*`）：带虚线底线的行内词条。 */
export function Term({ id, children, plain }: { id: string; children?: ReactNode; plain?: boolean }) {
  const { view } = useCtx();
  const g = useGlossary();
  const r = cardRef(g, id, view);
  const act = useRefAct(r);
  if (!r || !act) return <>{children}</>;
  return (
    <span className={'term' + (plain ? ' plain' : '')} {...act}>
      {children ?? r.name}
    </span>
  );
}

// ---- 句子渲染器 Said（按引擎分段表渲染；尚未在引擎分段的静态内容说明回退查内容词表） ----

interface ProseEntry {
  name: string;
  ref: Ref;
  bracketTagRef?: Ref;
}

function useProseEntries(): ProseEntry[] {
  const { game, view } = useRefCtx();
  const g = useGlossary();
  return useMemo(() => {
    const byName = new Map<string, ProseEntry>();
    const put = (name: string, ref: Ref) => {
      if (!name || name.length < 2 || /^[\d\s]+$/.test(name)) return;
      const cur = byName.get(name);
      if (!cur) {
        byName.set(name, { name, ref });
        return;
      }
      // 跨种类同名（“工坊”既是类别标签又是建筑）：方括号里是标签，裸写是建筑
      if (cur.ref.kind === 'tag' && ref.kind === 'facility') {
        byName.set(name, { name, ref, bracketTagRef: cur.ref });
      } else if (cur.ref.kind === 'facility' && ref.kind === 'tag') {
        cur.bracketTagRef = ref;
      }
    };
    for (const d of game.content.tags) put(d.name, tagRef(game, g, d.id));
    for (const k of resKeys()) put(resName(k), resRef(k));
    for (const c of [...(g.terms as RefCard[]), ...(g.more ?? [])]) {
      if (c.kind === 'facility' || c.kind === 'kin' || c.kind === 'doctrine') {
        const r = cardRef(g, c.id, view);
        if (r) put(c.name, r);
      } else if (c.kind === 'reaction' && c.row?.known) {
        put(c.name, rxRef(g, c.id, { name: c.name, known: true }));
      }
    }
    return [...byName.values()].sort((a, b) => b.name.length - a.name.length);
  }, [game, g, view]);
}

const OPEN_BR = new Set(['[', '\u3014', '\u300c', '\u3010']);
const CLOSE_BR: Record<string, string> = { '[': ']', '\u3014': '\u3015', '\u300c': '\u300d', '\u3010': '\u3011' };

export const Said = memo(function Said({ text, segs }: { text: string | undefined | null; segs?: Seg[] | null }) {
  const entries = useProseEntries();
  if (!text) return null;
  let parts: Seg[];
  if (segs && segs.length > 0) {
    const resources = entries.filter(({ ref }) => ref.kind === 'res');
    parts = segs.flatMap((s) => s.ref ? [s] : splitProse(s.text, resources));
  } else {
    parts = splitProse(text, entries);
  }
  // 左括号不留在行尾：紧挨着牌的开括号和牌包在一个不换行的盒子里（文字本身不改）。
  const opens = (s: Seg | undefined) => !!s && !s.ref && /[\p{Ps}\p{Pi}]$/u.test(s.text);
  return <>{parts.map(({ text, ref }, k) => {
    const prev = parts[k - 1];
    const next = parts[k + 1];
    if (!ref) return next?.ref && opens(parts[k]) ? text.slice(0, -1) : text;
    const before = prev ? (opens(prev) ? 'punctuation' : true) : undefined;
    const after = next && !next.ref ? (/^[。，、；：！？\p{Pe}\p{Pf}]/u.test(next.text) ? 'punctuation' : true) : undefined;
    const chip = (
      <span key={k} className="prose-ref" data-before={before} data-after={after}>
        <RefChip r={ref} />
      </span>
    );
    return before === 'punctuation' ? <span key={k} className="prose-keep">{prev!.text.slice(-1)}{chip}</span> : chip;
  })}</>;
}, sameRefProps);

function splitProse(text: string, entries: ProseEntry[]): Seg[] {
  if (!text) return [];
  if (!entries.length) return [{ text }];
  const out: Seg[] = [];
  let i = 0;
  let plainStart = 0;
  while (i < text.length) {
    const ch = text[i]!;
    const close = OPEN_BR.has(ch) ? CLOSE_BR[ch] : undefined;
    let matched: { len: number; ref: Ref } | null = null;
    if (close) {
      const end = text.indexOf(close, i + 1);
      if (end > i + 1) {
        const inner = text.slice(i + 1, end);
        const hit = entries.find((e) => e.name === inner);
        if (hit) matched = { len: end - i + 1, ref: hit.bracketTagRef ?? hit.ref };
      }
    }
    if (!matched) {
      for (const e of entries) {
        if (text.startsWith(e.name, i)) {
          matched = { len: e.name.length, ref: e.ref };
          break;
        }
      }
    }
    if (matched) {
      if (i > plainStart) out.push({ text: text.slice(plainStart, i) });
      out.push({ text: text.slice(i, i + matched.len), ref: matched.ref });
      i += matched.len;
      plainStart = i;
    } else {
      i++;
    }
  }
  if (plainStart < text.length) out.push({ text: text.slice(plainStart) });
  return out;
}

// ---- 词条卡弹窗 TermSheet ----

function findDoctrine(
  research: { held: DoctrineView[]; offers: DoctrineView[]; archive: DoctrineView[]; library: DoctrineView[] } | undefined,
  id: string,
): DoctrineView | undefined {
  if (!research || !id.startsWith('doctrine.')) return undefined;
  const key = id.slice('doctrine.'.length);
  for (const list of [research.held, research.offers, research.archive, research.library]) {
    const d = list.find((x) => x.id === key);
    if (d) return d;
  }
  return undefined;
}

export function TermSheet() {
  const ids = useSyncExternalStore(subscribe, () => trail);
  const g = useGlossary();
  const { view } = useCtx();
  useLayer(ids.length > 0, 'dialog', closeTerms);
  if (!ids.length) return null;
  const id = ids[ids.length - 1]!;
  const card = findCard(g, id);
  const doctrine = findDoctrine(view.research, id);
  if (!card && !doctrine) return null;
  const head = card
    ? { icon: card.icon, name: card.name, kind: `ref.kind.${card.kind}` as Key }
    : { icon: doctrine!.ref.icon, name: doctrine!.ref.name, kind: 'ref.kind.doctrine' as Key };
  return (
    <div className="term-veil" data-layer="modal" onClick={closeTerms}>
      <div className="term-card" role="dialog" aria-label={head.name} onClick={(e) => e.stopPropagation()}>
        <div className="term-head">
          {ids.length > 1 ? (
            <Button variant="ghost" small onClick={() => emit(ids.slice(0, -1))} aria-label={t('term.back')} title={t('term.back')}>
              <Icon id="chevron-right" size={14} className="flip" />
            </Button>
          ) : null}
          {head.icon ? <Icon id={head.icon} size={20} /> : null}
          <b className="grow">{head.name}</b>
          <span className="term-kind">{t(head.kind)}</span>
          <Button variant="ghost" small onClick={closeTerms} aria-label={t('term.close')} title={t('term.close')}>
            <Icon id="close" size={14} />
          </Button>
        </div>
        <div className="term-body">
          <InCard.Provider value={true}>
            {card ? <Card term={card} g={g} doctrine={doctrine} /> : <DoctrineBody d={doctrine!} />}
          </InCard.Provider>
        </div>
      </div>
    </div>
  );
}

function DoctrineBody({ d }: { d: DoctrineView }) {
  return (
    <>
      <div className={'small ' + (d.held ? 'good' : 'muted')}>{t(d.held ? 'term.doctrine.held' : 'term.doctrine.not_held')}</div>
      <div className="small">
        <Said text={d.desc} segs={d.desc_segs} />
      </div>
      <CarryIO id={`doctrine.${d.id}`} />
    </>
  );
}

function Card({ term, g, doctrine }: { term: RefCard; g: Glossary; doctrine?: DoctrineView }) {
  const { game, view, open } = useCtx();
  // 职业、敌人：人物页和队员同一张（#378）。
  const charDef = term.kind === 'class' || term.kind === 'enemy' ? term.id.slice(term.kind.length + 1) : null;
  return (
    <>
      {charDef ? (
        <div className="row">
          <button
            className="btn small"
            onClick={() => {
              closeTerms();
              open({ kind: 'char', def: charDef });
            }}
          >
            <Icon id="roster" size={16} /> {t('term.char_page')}
          </button>
        </div>
      ) : null}
      {term.kind === 'tag' && term.family ? (
        <div className="row wrap" style={{ gap: 6 }}>
          <RefChip r={tagRef(game, g, term.id.slice('tag.'.length))} />
          <Term id={`family.${term.family}`} />
        </div>
      ) : null}
      {term.kind === 'doctrine' && doctrine ? (
        <div className={'small ' + (doctrine.held ? 'good' : 'muted')}>
          {t(doctrine.held ? 'term.doctrine.held' : 'term.doctrine.not_held')}
        </div>
      ) : null}
      {term.text ? (
        <div className="small">
          <Said text={term.text} segs={term.text_segs} />
        </div>
      ) : null}
      {term.lines?.length ? (
        <ul className="term-lines small">
          {term.lines.map((l, i) => (
            <li key={i}>
              <Said text={l} segs={term.lines_segs?.[i]} />
            </li>
          ))}
        </ul>
      ) : null}
      {g.carries[term.id] ? <CarryIO id={term.id} /> : null}
      {term.row ? <Row row={term.row} self /> : null}
      {term.row?.card ? (
        <div className="row wrap" style={{ gap: 6 }}>
          <span className="tiny muted">{t('term.card_left')}</span>
          <TagChip tag={term.row.card} />
        </div>
      ) : null}
      {term.links ? <LinksView links={term.links} /> : null}
      {term.groups
        ?.filter((gr) => !(term.kind === 'tag' && term.family === 'reaction' && gr.at !== 'target'))
        .map((gr) => (
          <div key={gr.at + (gr.research ? ':research' : '')} className="term-group">
            <div className="tiny muted">
              <Term id={`at.${gr.at}`}>{gr.name}</Term>
            </div>
            <div className="stack" style={{ gap: 4 }}>
              {gr.rows.map((r) => (
                <Row key={r.id} row={r} />
              ))}
            </div>
          </div>
        ))}
      {(() => {
        if (term.kind === 'tag' || term.kind === 'facility' || term.kind === 'doctrine' || term.kind === 'res' || !term.see?.length) return null;
        const inline = new Set<string>();
        for (const s of term.text_segs ?? []) if (s.ref) inline.add(s.ref.term);
        for (const ls of term.lines_segs ?? []) for (const s of ls ?? []) if (s.ref) inline.add(s.ref.term);
        const rest = term.see.filter((s) => !inline.has(s));
        if (!rest.length) return null;
        return (
          <div className="row wrap term-see" style={{ gap: 6 }}>
            {rest.map((s) => {
              const cr = cardRef(g, s, view);
              return cr ? <RefChip key={s} r={cr} /> : null;
            })}
          </div>
        );
      })()}
      {g.terms.length === 0 ? <div className="empty">{t('term.none')}</div> : null}
    </>
  );
}

// ---- 薄包装与组合行（全部走 RefChip / Said） ----

export const TagChip = memo(function TagChip({ tag, r, n, compact }: { tag?: Tag; r?: Ref; n?: number; compact?: CompactMode }) {
  const { game } = useRefCtx();
  const g = useGlossary();
  const resolved = r ?? (tag !== undefined ? tagRef(game, g, tag) : undefined);
  return <RefChip r={resolved} n={n} compact={compact} />;
}, sameRefProps);

/** 藏名字的开局里（#267），这个引用还没亮时替它说的白话；亮了或不藏名字时为 undefined。 */
export function hiddenPlain(view: { hidden?: Record<string, string> } | undefined, r: Ref): string | undefined {
  const h = view?.hidden;
  if (!h) return undefined;
  if (r.kind === 'tag' && r.family === 'reaction') return h[`reaction:${r.id}`] ?? h[`tag:${r.id}`];
  return h[`${r.kind}:${r.id}`];
}

export function ReactionChip({
  term,
  r,
  name,
  n,
  known = true,
  second,
  plain,
}: {
  term?: string;
  r?: Ref;
  name?: string;
  n?: number;
  known?: boolean;
  second?: boolean;
  /** 没见过、名字藏着的这一行的白话（预演）：写字，不画牌子。 */
  plain?: string;
}) {
  const g = useGlossary();
  if (!known && plain) {
    return (
      <span className="plain-ref" data-hidden-ref>
        {plain}
        {typeof n === 'number' && n > 1 ? <span className="num">×{n}</span> : null}
      </span>
    );
  }
  const resolved = r ?? rxRef(g, term ?? 'unknown', { name, known });
  return <RefChip r={resolved} n={n} known={known} second={second} />;
}

export function TileLink({ tile, r }: { tile?: number; r?: Ref }) {
  const { view } = useCtx();
  return <RefChip r={r ?? tileRef(view, tile)} />;
}

export function Row({ row, self }: { row: GlossaryRow; self?: boolean }) {
  const g = useGlossary();
  const { view } = useCtx();
  const docRef = row.by ? (row.by.doctrine_ref ?? cardRef(g, row.by.doctrine, view)) : undefined;
  return (
    <div className={'term-row' + (row.known ? '' : ' unseen') + (row.by && !row.by.held ? ' off' : '')}>
      <div className="row wrap" style={{ gap: 4 }}>
        {self ? null : <ReactionChip term={row.term} name={row.name} known={row.known} second={!!row.by} />}
        <RowTags tags={row.tags} />
        {row.by && docRef ? <RefChip r={docRef} off={!row.by.held} /> : null}
      </div>
      <div className="small muted">
        <Said text={row.when} segs={row.when_segs} />
      </div>
      {row.known ? (
        <div className="small">
          →{' '}
          {row.effects.map((ef, i) => (
            <span key={i}>
              {i > 0 ? t('term.sep') : null}
              <Said text={ef} segs={row.effects_segs?.[i]} />
            </span>
          ))}
        </div>
      ) : (
        <div className="small muted">{t('term.rumor', { text: row.rumor ?? '' })}</div>
      )}
    </div>
  );
}

export function RowTags({ tags }: { tags: Tag[] }) {
  const { game } = useCtx();
  const cards = game.content.tags.filter((d) => d.family === 'reaction');
  if (tags.length > 1 && cards.length && cards.every((d) => tags.includes(d.id))) return <AnyCardChip />;
  return (
    <>
      {tags.map((x, k) => (
        <TagChip key={`${x}:${k}`} tag={x} />
      ))}
    </>
  );
}

function AnyCardChip() {
  const g = useGlossary();
  const { view } = useCtx();
  const r = cardRef(g, 'family.reaction', view);
  const act = useRefAct(r);
  if (!act) return <span className="chip rx-chip">{t('term.any_card')}</span>;
  return (
    <span className="chip rx-chip" {...act}>
      <span className="chip-name">{t('term.any_card')}</span>
    </span>
  );
}

export function LinksView({ links }: { links: ReactionLinks }) {
  const g = useGlossary();
  const { view } = useCtx();
  return (
    <div className="links">
      <div className="tiny muted">{t('term.links.title')}</div>
      <div className="links-cols">
        {links.sides.map((s, k) => (
          <div key={k} className="links-col">
            <div className="row wrap tiny" style={{ gap: 4 }}>
              {s.tag ? <TagChip tag={s.tag} /> : null}
              <span className="muted">{s.tag ? t('term.links.carry') : s.name}</span>
            </div>
            {s.who.length ? (
              <ul className="links-who small">
                {s.who.map((c, j) => {
                  const cr = c.term ? cardRef(g, c.term, view) : undefined;
                  return (
                    <li key={j} className={c.now ? '' : 'faint'}>
                      {cr ? <RefChip r={cr} /> : <Said text={c.name} />}
                      {c.detail ? <span className="tiny muted">{t('term.links.detail', { x: c.detail })}</span> : null}
                    </li>
                  );
                })}
              </ul>
            ) : (
              <div className="small faint">{t('term.links.nobody')}</div>
            )}
          </div>
        ))}
      </div>
      <div className={'small ' + (links.ready ? 'good' : 'warn')}>{links.verdict}</div>
    </div>
  );
}

export function DiagnosisLine({ d }: { d?: Diagnosis }) {
  const { game, view } = useCtx();
  const g = useGlossary();
  if (!d) return null;
  const tr = d.tag_ref ?? (d.tag ? tagRef(game, g, d.tag) : undefined);
  return (
    <div className="row wrap small warn diag-line" style={{ gap: 4 }}>
      <span className="plan-tag">{t('diag.tag')}</span>
      {d.kind === 'blocked' ? (
        <span>
          {tn('diag.text', {
            tile: <RefChip r={d.tile_ref ?? tileRef(view, d.tile)} />,
            tag: <RefChip r={tr} />,
            pct: d.pct,
          })}
        </span>
      ) : (
        <>
          {tr && !d.body_segs?.some((s) => s.ref?.term === tr.term) ? <RefChip r={tr} /> : null}
          <span>
            <Said text={d.body} segs={d.body_segs} />
          </span>
        </>
      )}
    </div>
  );
}

export function PassItem({
  term,
  r,
  name,
  gives,
}: {
  term: string;
  r?: Ref;
  name: string;
  gives?: { tag: Tag; tag_ref?: Ref; n?: number; to?: 'squad' | 'foe' }[];
}) {
  return (
    <span className="row wrap pass-item">
      <ReactionChip r={r} term={term} name={name} />
      {gives?.map((x, k) => (
        <span key={k} className="row">
          {x.to === 'foe' ? <span className="tiny muted">{t('pass.to_foe')}</span> : null}
          <TagChip r={x.tag_ref} tag={x.tag} n={x.n} />
        </span>
      ))}
    </span>
  );
}

export function PassById({ term, r, name }: { term: string; r?: Ref; name: string }) {
  const { game } = useCtx();
  const g = useGlossary();
  const tags = g.terms.find((x) => x.id === term)?.row?.tags ?? [];
  const gives = tags.filter((x) => tagDef(game, x)?.family === 'state').map((tag) => ({ tag }));
  return <PassItem r={r} term={term} name={name} gives={gives} />;
}

export function DefendGives({ row, bare }: { row: DefendRowView; bare?: boolean }) {
  // 范围光环读的一方：读地块标签的行带着那个标签的名字（“警戒”“点亮”），看得出是它起的作用。
  const mark = row.mark_name ? <span className="chip tiny">{row.mark_name}</span> : null;
  if (row.gives) {
    return (
      <span className="row defend-gives">
        {bare ? null : <span className="tiny muted">{t(row.gives.to === 'foes' ? 'defend.to.foes' : 'defend.to.defenders')}</span>}
        {mark}
        <TagChip tag={row.gives.tag} n={row.gives.n} />
      </span>
    );
  }
  return mark ? (
    <span className="row defend-gives">
      {mark}
      <ReactionChip r={row.ref} term={row.ref.term} name={row.ref.name} />
    </span>
  ) : (
    <ReactionChip r={row.ref} term={row.ref.term} name={row.ref.name} />
  );
}

export function DefendLine({ rows, label }: { rows: DefendRowView[] | undefined; label: string }) {
  if (!rows?.length) return null;
  return (
    <span className="row wrap defend-line">
      <Term id="at.defend">
        <span className="tiny muted">{label}</span>
      </Term>
      {rows.map((r) => (
        <DefendGives key={r.id} row={r} />
      ))}
    </span>
  );
}

export function PassedLine({ passed, label }: { passed: PassedView[] | undefined; label: string }) {
  const { view } = useCtx();
  if (!passed?.length) return null;
  return (
    <div className="row wrap small passed-line">
      <Term id="at.pass">
        <span className="tiny muted">{label}</span>
      </Term>
      {passed.map((x, k) => (
        <span key={k} className="row">
          <RefChip r={x.tile_ref ?? tileRef(view, x.tile)} />
          <PassById r={x.ref} term={`reaction.${x.id}`} name={x.ref.name} />
        </span>
      ))}
    </div>
  );
}

export function CarryIO({ id }: { id: string }) {
  const g = useGlossary();
  const x = g.carries[id];
  return x ? <TagIO reads={x.reads} writes={x.writes} /> : null;
}

export function TagIO({ reads, writes }: { reads: Tag[]; writes: Tag[] }) {
  if (!reads.length && !writes.length) return null;
  return (
    <span className="row wrap tag-io">
      {writes.length ? <span className="faint tiny">{t('common.tag.writes')}</span> : null}
      {writes.map((w) => (
        <TagChip key={'w' + w} tag={w} />
      ))}
      {reads.length ? <span className="faint tiny">{t('common.tag.reads')}</span> : null}
      <RowTags tags={reads} />
    </span>
  );
}
