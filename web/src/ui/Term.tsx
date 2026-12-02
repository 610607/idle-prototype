import { createContext, useContext, useSyncExternalStore, type ReactNode } from 'react';
import type { Game } from '../engine/client';
import { t } from '../i18n';
import { Icon } from '../icons';
import type { DefendRowView, Diagnosis, DoctrineView, Glossary, GlossaryRow, GlossaryTerm, PassedView, ReactionLinks, Tag, TagDef } from '../types';
import { useCtx } from './common';
import { useLayer } from './layers';

// ---------------------------------------------------------------------------
// 词条卡 (docs/design-v2-one-vocabulary.md): one card per tag, reaction row, occasion and
// recurring word, the same everywhere. Everything on it comes from the engine
// (`client/glossary.rs`, `Game.glossary`); the web only lays it out. Tap a word to open its card;
// words on the card open further cards and the card steps back; tapping outside closes it. On a
// phone it rises from the bottom as a small sheet, leaving the screen above it visible.

// ---- reactions seen on this device before the engine files them ----
//
// A route's fights are worked out when the squad sets off and played back on the way. The engine
// files each fight's reactions in the codex at the moment that fight is over on the trip's
// timeline (`Trip::found`, `routes::segments`, the same timeline the board plays), not at the
// departure; a fight worked out somewhere else (a tide, a counter) is filed when it is fought. The
// replay also calls `noteSeen` the moment a reaction goes off, which is a little before its fight
// is over (the glossary carries the real name and effects of an unfound row as `reveal`), so the
// name never waits for the engine. Kept per game, and on this device for the
// save it belongs to; another save or a new cycle starts empty.

const seenBy = new WeakMap<Game, Set<string>>();
let seenRev = 0;
const seenSubs = new Set<() => void>();
const SEEN_KEY = 'idle-proto/v1/rx-seen';
/** Which save (and cycle) the game in play is: what the stored ids belong to. */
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
    // not kept on this device; the names still show until the page is left
  }
}

/** The ids already seen in this save on this device, joined to the game's set once per save. */
function hydrateSeen(game: Game, save: string): boolean {
  const was = saveOf.get(game);
  if (was === save) return false;
  saveOf.set(game, save);
  const ids = readSeen(save);
  let set = seenBy.get(game);
  if (!set) seenBy.set(game, (set = new Set()));
  const before = set.size;
  // a new cycle of the same game: last cycle's table is gone
  if (was !== undefined) set.clear();
  ids.forEach((id) => set.add(id));
  // what this game already holds belongs to this save now (and replaces another save's list)
  writeSeen(save, [...set]);
  return was !== undefined || set.size !== before;
}

/** A reaction went off on screen: show it known from now on. */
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

/** A row as known: its real name and effects in place of the rumour. */
export function revealed(row: GlossaryRow): GlossaryRow {
  if (!row.reveal) return row;
  return { ...row, known: true, name: row.reveal.name, effects: row.reveal.effects, line: row.reveal.line, rumor: undefined, reveal: undefined };
}

/** The glossary with the rows seen here (and not yet filed by the engine) shown known. */
function withSeen(g: Glossary, seen: Set<string> | undefined): Glossary {
  if (!seen?.size) return g;
  const fix = (r: GlossaryRow) => (r.reveal && seen.has(r.id) ? revealed(r) : r);
  // A reaction card (反应牌) is named after its reaction: known from the same moment.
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

/** The engine's glossary, once per revision (and again when a reaction is seen in a replay). */
let raw: { game: Game; rev: number; g: Glossary } | null = null;
let cache: { game: Game; rev: number; seen: number; g: Glossary } | null = null;
export function useGlossary(): Glossary {
  const { game, view } = useCtx();
  const seen = useSeenRev();
  // Names seen before a reload: back from this device's store (another save's are dropped).
  if (hydrateSeen(game, `${view.started_at}:${view.cycle}`)) cache = null;
  if (!raw || raw.game !== game || raw.rev !== view.revision) {
    raw = { game, rev: view.revision, g: game.glossary() };
  }
  if (!cache || cache.game !== game || cache.rev !== view.revision || cache.seen !== seen) {
    cache = { game, rev: view.revision, seen, g: withSeen(raw.g, seenBy.get(game)) };
  }
  return cache.g;
}

// The open cards, oldest first: a tiny store so any chip anywhere can open one.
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

/** Open a term's card on top of the ones already open (the first one opens a fresh trail when
 *  `fresh` is set). */
export function openTerm(id: string, fresh?: boolean) {
  if (trail[trail.length - 1] === id) return;
  emit(fresh ? [id] : [...trail, id]);
}

function closeTerms() {
  emit([]);
}

/** A tag definition (engine `content/tags.json`), by id. */
export function tagDef(game: Game, tag: Tag): TagDef | undefined {
  return game.content.tags.find((d) => d.id === tag);
}

/** The state tags in tag order: what a fighter's stacks are numbered by. */
export function stateTags(game: Game): TagDef[] {
  return game.content.tags.filter((d) => d.family === 'state');
}

/** The tags a fighter's stacks are numbered by (`SnapUnit.tags`): the state tags, then the
 *  reaction cards (反应牌), in tag order. */
export function heldTags(game: Game): TagDef[] {
  return game.content.tags.filter((d) => d.family === 'state' || d.family === 'reaction');
}

/** A tag that is the shadow of a gauge (the shield): its bar shows it, not a chip. */
export function shieldLike(d: TagDef): boolean {
  return !!d.backed_by;
}

/** The handlers that make an inline element open a card without setting off what it sits in. */
function opener(id: string, fresh: boolean) {
  const go = (e: { stopPropagation: () => void; preventDefault: () => void }) => {
    e.stopPropagation();
    e.preventDefault();
    openTerm(id, fresh);
  };
  return {
    // which card this opens: the audit (web/audit/) checks every named thing goes through here
    'data-term': id,
    role: 'button',
    tabIndex: 0,
    onClick: go,
    onKeyDown: (e: React.KeyboardEvent) => {
      if (e.key === 'Enter' || e.key === ' ') go(e);
    },
  };
}

/** A word that opens its card: `id` is a term id (`word.alert`, `reaction.lock_on`, `at.adjacent`…).
 *  Without children it shows the term's name. */
export function Term({ id, children, plain }: { id: string; children?: ReactNode; plain?: boolean }) {
  const g = useGlossary();
  const inCard = useContext(InCard);
  const term = g.terms.find((x) => x.id === id);
  if (!term) return <>{children}</>;
  return (
    <span className={'term' + (plain ? ' plain' : '')} {...opener(id, !inCard)}>
      {children ?? term.name}
    </span>
  );
}

/** Inside the card, words push onto the trail; elsewhere they start a fresh one. */
const InCard = createContext(false);

/** A doctrine by its card id (`doctrine.<id>`): the research view lists every one this cycle
 *  shows (held, offered, archived, the library). */
function findDoctrine(research: { held: DoctrineView[]; offers: DoctrineView[]; archive: DoctrineView[]; library: DoctrineView[] } | undefined, id: string): DoctrineView | undefined {
  if (!research || !id.startsWith('doctrine.')) return undefined;
  const key = id.slice('doctrine.'.length);
  for (const list of [research.held, research.offers, research.archive, research.library]) {
    const d = list.find((x) => x.id === key);
    if (d) return d;
  }
  return undefined;
}

/** The open card, at the bottom of the screen. Mounted once (App). */
export function TermSheet() {
  const ids = useSyncExternalStore(subscribe, () => trail);
  const g = useGlossary();
  const { view } = useCtx();
  // On the one layer stack (layers.ts): Escape closes the card and only the card.
  useLayer(ids.length > 0, 'dialog', closeTerms);
  if (!ids.length) return null;
  const id = ids[ids.length - 1]!;
  const term = g.terms.find((x) => x.id === id);
  // A doctrine has no glossary term of its own: its card is drawn from the research view.
  const doctrine = term ? undefined : findDoctrine(view.research, id);
  if (!term && !doctrine) return null;
  const head = term ? { icon: term.icon, name: term.name, kind: KIND_KEY[term.kind] } : { icon: doctrine!.icon, name: doctrine!.name, kind: 'term.kind.doctrine' as const };
  const body = <InCard.Provider value={true}>{term ? <Card term={term} g={g} /> : <DoctrineBody d={doctrine!} />}</InCard.Provider>;
  return (
    <div className="term-veil" data-layer="modal" onClick={closeTerms}>
      <div className="term-card" role="dialog" aria-label={head.name} onClick={(e) => e.stopPropagation()}>
        <div className="term-head">
          {ids.length > 1 ? (
            <button className="btn ghost small" onClick={() => emit(ids.slice(0, -1))} aria-label={t('term.back')} title={t('term.back')}>
              <Icon id="chevron-right" size={14} className="flip" />
            </button>
          ) : null}
          {head.icon ? <Icon id={head.icon} size={20} /> : null}
          <b className="grow">{head.name}</b>
          <span className="term-kind">{t(head.kind)}</span>
          <button className="btn ghost small" onClick={closeTerms} aria-label={t('term.close')} title={t('term.close')}>
            <Icon id="close" size={14} />
          </button>
        </div>
        <div className="term-body">{body}</div>
      </div>
    </div>
  );
}

/** A doctrine's card: whether it is held, its text (the tags and reactions it names open their
 *  own cards) and what it puts on and reads. */
function DoctrineBody({ d }: { d: DoctrineView }) {
  return (
    <>
      <div className={'small ' + (d.held ? 'good' : 'muted')}>{t(d.held ? 'term.doctrine.held' : 'term.doctrine.not_held')}</div>
      <div className="small">
        <TermText text={d.desc} />
      </div>
      <CarryIO id={`doctrine.${d.id}`} />
    </>
  );
}

/** A doctrine named on a row (`by`): its icon and name; opens its card. Faint while not held. */
export function DoctrineLink({ id, name, held }: { id: string; name: string; held: boolean }) {
  const { view } = useCtx();
  const inCard = useContext(InCard);
  const d = findDoctrine(view.research, id);
  if (!d) return <span className={'chip doc-chip' + (held ? '' : ' off')}><span className="chip-name">{name}</span></span>;
  return (
    <span className={'chip doc-chip' + (held ? '' : ' off')} title={name} {...opener(id, !inCard)}>
      <span className="chip-ico">
        <Icon id={d.icon} size={16} />
      </span>
      <span className="chip-name">{name}</span>
    </span>
  );
}

/**
 * A line of text whose tag and reaction names (written `[震荡]` or `〔短路〕`, as the content's
 * descriptions do) open their cards: a tag as its icon and name in its colour, a reaction card as
 * ✦ and its name. Anything else stays as written.
 */
export function TermText({ text }: { text: string }) {
  const { game } = useCtx();
  const parts: ReactNode[] = [];
  let last = 0;
  for (const m of text.matchAll(/\[([^\]]+)\]|〔([^〕]+)〕/g)) {
    const name = m[1] ?? m[2]!;
    const def = game.content.tags.find((d) => d.name === name);
    if (!def) continue;
    parts.push(text.slice(last, m.index));
    parts.push(<TagWord key={m.index} def={def} />);
    last = m.index + m[0].length;
  }
  parts.push(text.slice(last));
  return <>{parts}</>;
}

function TagWord({ def }: { def: TagDef }) {
  const inCard = useContext(InCard);
  if (def.family === 'reaction') {
    return (
      <span className="term tag-word rx-word" {...opener(`reaction.${def.id}`, !inCard)}>
        {def.name}
      </span>
    );
  }
  return (
    <span className="term tag-word" style={{ color: tagInk(def.id) }} {...opener(`tag.${def.id}`, !inCard)}>
      <Icon id={def.icon} size={14} />
      {def.name}
    </span>
  );
}

const KIND_KEY = {
  tag: 'term.kind.tag',
  reaction: 'term.kind.reaction',
  word: 'term.kind.word',
  at: 'term.kind.at',
  family: 'term.kind.family',
  facility: 'term.kind.facility',
  kin: 'term.kind.kin',
} as const;

function Card({ term, g }: { term: GlossaryTerm; g: Glossary }) {
  return (
    <>
      {term.kind === 'tag' && term.family ? (
        <div className="row wrap" style={{ gap: 6 }}>
          <TagChipFor id={term.id.slice('tag.'.length)} />
          <Term id={`family.${term.family}`} />
        </div>
      ) : null}
      {term.text ? <div className="small">{term.text}</div> : null}
      {term.lines?.length ? (
        <ul className="term-lines small">
          {term.lines.map((l, i) => (
            <li key={i}>{l}</li>
          ))}
        </ul>
      ) : null}
      {term.kind === 'facility' ? <CarryIO id={term.id} /> : null}
      {term.row ? <Row row={term.row} self /> : null}
      {term.row?.card ? (
        <div className="row wrap" style={{ gap: 6 }}>
          <span className="tiny muted">{t('term.card_left')}</span>
          <TagChip tag={term.row.card} />
        </div>
      ) : null}
      {term.links ? <LinksView links={term.links} /> : null}
      {term.groups
        // A reaction card lives only in a fight: the city's rows that read no tag in particular
        // (同格) say nothing about it.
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
      {term.kind !== 'tag' && term.kind !== 'facility' && term.see?.length ? (
        <div className="row wrap term-see" style={{ gap: 6 }}>
          {term.see.map((s) =>
            s.startsWith('tag.') ? <TagChipFor key={s} id={s.slice('tag.'.length)} /> : <Term key={s} id={s} />,
          )}
        </div>
      ) : null}
      {g.terms.length === 0 ? <div className="empty">{t('term.none')}</div> : null}
    </>
  );
}

/** One row of the reaction table: who meets whom, then what it does (or the rumour). A row
 *  research added (第二段反应) names the doctrine that opens it, faint while that is not held. */
export function Row({ row, self }: { row: GlossaryRow; self?: boolean }) {
  return (
    <div className={'term-row' + (row.known ? '' : ' unseen') + (row.by && !row.by.held ? ' off' : '')}>
      <div className="row wrap" style={{ gap: 4 }}>
        {self ? null : <ReactionChip term={row.term} name={row.name} known={row.known} second={!!row.by} />}
        <RowTags tags={row.tags} />
        {row.by ? <DoctrineLink id={row.by.doctrine} name={row.by.name} held={row.by.held} /> : null}
      </div>
      <div className="small muted">
        <TermText text={row.when} />
      </div>
      {row.known ? (
        <div className="small">→ {row.effects.join(t('term.sep'))}</div>
      ) : (
        <div className="small muted">{t('term.rumor', { text: row.rumor ?? '' })}</div>
      )}
    </div>
  );
}

/** The tags a row reads, as plates. A row that reads every reaction card (叠浪: any card) shows
 *  one plate for the whole family instead of each card. */
export function RowTags({ tags }: { tags: Tag[] }) {
  const { game } = useCtx();
  const cards = game.content.tags.filter((d) => d.family === 'reaction');
  if (tags.length > 1 && cards.length && cards.every((d) => tags.includes(d.id))) return <AnyCardChip />;
  return (
    <>
      {/* a row can read the same tag twice (two neighbours of one kind) */}
      {tags.map((x, k) => (
        <TagChip key={`${x}:${k}`} tag={x} />
      ))}
    </>
  );
}

/** Any reaction card: the plate of the 反应牌 family; opens the family's card. */
function AnyCardChip() {
  const inCard = useContext(InCard);
  return (
    <span className="chip rx-chip" {...opener('family.reaction', !inCard)}>
      <span className="chip-name">{t('term.any_card')}</span>
    </span>
  );
}

/** 现有已知联动: who carries each tag the reaction asks for, side by side, then whether both are
 *  there now. Only facts the player already has; no numbers worked out for them. */
export function LinksView({ links }: { links: ReactionLinks }) {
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
                {s.who.map((c, j) => (
                  <li key={j} className={c.now ? '' : 'faint'}>
                    {c.term ? <Term id={c.term}>{c.name}</Term> : c.name}
                    {c.detail ? <span className="tiny muted">{t('term.links.detail', { x: c.detail })}</span> : null}
                  </li>
                ))}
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

function TagChipFor({ id }: { id: string }) {
  return <TagChip tag={id} />;
}

/** Tag colours: a state tag has its own (`--tag-<id>` in style.css), an origin tag the brass. The
 *  board and the fight draw with these. */
export function tagColor(tag: Tag): string {
  return `var(--tag-${tag}, var(--hazard-lit))`;
}

/** A tag plate's fill: the tag's colour, darkened for light lettering (`--tagfill-<id>`). */
function tagFill(tag: Tag): string {
  return `var(--tagfill-${tag}, var(--tagfill-origin))`;
}

/** A tag's name written in a sentence: its colour pulled toward the surface's ink (docs/design-v2-ui.md
 *  第十三节), darker on paper and lighter on stone, so it reads on either. */
function tagInk(tag: Tag): string {
  return `color-mix(in srgb, ${tagFill(tag)} 70%, var(--ink))`;
}

/**
 * 标签牌 (docs/design-v2-ui.md §八): a tag, the same everywhere — a solid hard-edged plate in the
 * tag's colour, its icon in a dark well, its name, and the stack count when there is one. Origin
 * and state tags share the shape; what kind it is, and what it does, is on the card a tap opens.
 */
export function TagChip({ tag, n }: { tag: Tag; n?: number }) {
  const { game } = useCtx();
  const inCard = useContext(InCard);
  const def = tagDef(game, tag);
  if (def?.family === 'reaction') return <CardChip tag={tag} />;
  return (
    <span className="chip tag" style={{ '--tc': tagFill(tag) } as React.CSSProperties} title={def?.name ?? tag} {...opener(`tag.${tag}`, !inCard)}>
      <span className="chip-ico">
        <Icon id={def?.icon ?? `tag-${tag}`} size={16} />
      </span>
      <span className="chip-name">{def?.name ?? tag}</span>
      {n !== undefined && n > 1 ? <span className="num">×{n}</span> : null}
    </span>
  );
}

/** 敌人的族 (玻璃族…): a plate like a tag's, its icon and name; it opens the kin's card (惯用的标签、
 *  第一层的行为规则、这一族有谁). */
export function KinChip({ kin, name }: { kin: string; name: string }) {
  const g = useGlossary();
  const icon = g.terms.find((x) => x.id === `kin.${kin}`)?.icon ?? 'wave';
  return (
    <Term id={`kin.${kin}`} plain>
      <span className="chip tag kin-chip">
        <span className="chip-ico">
          <Icon id={icon} size={16} />
        </span>
        <span className="chip-name">{name}</span>
      </span>
    </Term>
  );
}

/** 战报诊断: what the fight a trip stops at, loses or wins the hard way mostly ran into (a shield
 *  nobody answered, a reaction the foes set off on us, a tag of ours that never met its match) —
 *  the plate it is about and the engine's sentence. Only the fact; what to do is the player's. */
export function DiagnosisLine({ d, report }: { d?: Diagnosis; report?: boolean }) {
  if (!d) return null;
  return (
    <div className="row wrap small warn diag-line" style={{ gap: 4 }}>
      <span className="plan-tag">{t('diag.tag')}</span>
      {d.tag ? <TagChip tag={d.tag} /> : null}
      <span>{report ? <TermText text={d.body} /> : d.kind === 'blocked' ? t('diag.text', { tile: d.label, pct: d.pct }) : d.body}</span>
    </div>
  );
}

/** A reaction card (反应牌) on someone: drawn as its reaction, ✦ and the name in gold on dark; one
 *  whose reaction has not been found yet reads as the unknown reaction and does not give its name
 *  away. It opens the card's own card (named "？？？" until then too). */
function CardChip({ tag }: { tag: Tag }) {
  const g = useGlossary();
  const inCard = useContext(InCard);
  const row = g.terms.find((x) => x.id === `reaction.${tag}`)?.row;
  const name = row?.known ? row.name : t('term.rx_unknown');
  return (
    <span className={'chip rx-chip' + (row?.known ? '' : ' unseen')} title={name} {...opener(`tag.${tag}`, !inCard)}>
      <span className="chip-name">{name}</span>
    </span>
  );
}

/** 反应牌: a reaction, the same shape as a tag plate, dark with gold lettering and a ✦ before it
 *  (style.css); `n` counts how many times it goes off; a second-stage one (a row research added,
 *  `second`) has two ✦. One not found yet (`known` false) reads
 *  as the unknown reaction and opens the battle occasion's card, which lists the rows still
 *  unfound, not which one this is. `icon` (a pass row: its building's origin) sits in a well. */
export function ReactionChip({ term, name, n, known = true, icon, second }: { term?: string; name: string; n?: number; known?: boolean; icon?: string; second?: boolean }) {
  return (
    <Term id={known && term ? term : 'at.target'} plain>
      <span className={'chip rx-chip' + (known ? '' : ' unseen') + (second ? ' second' : '')}>
        {icon ? (
          <span className="chip-ico">
            <Icon id={icon} size={16} />
          </span>
        ) : null}
        <span className="chip-name">{known ? name : t('term.rx_unknown')}</span>
        {n !== undefined && n > 1 ? <span className="num">×{n}</span> : null}
      </span>
    </Term>
  );
}

/** 路过: one pass row, the same everywhere — the row as a chip (the building's origin tag's icon
 *  and the row's name; opens its card), then the state tag it puts on as a tag chip (`to: foe`:
 *  on a foe of the next fight). What it does in words is on the card. */
export function PassItem({ term, name, origin, gives }: { term: string; name: string; origin?: Tag; gives?: { tag: Tag; n?: number; to?: 'squad' | 'foe' }[] }) {
  const { game } = useCtx();
  const icon = (origin && tagDef(game, origin)?.icon) || 'route';
  return (
    <span className="row wrap pass-item" style={{ gap: 3 }}>
      <ReactionChip term={term} name={name} icon={icon} />
      {gives?.map((x, k) => (
        <span key={k} className="row" style={{ gap: 3 }}>
          {x.to === 'foe' ? <span className="tiny muted">{t('pass.to_foe')}</span> : null}
          <TagChip tag={x.tag} n={x.n} />
        </span>
      ))}
    </span>
  );
}

/** A pass row known by its card id only (a tile's 路过 line, a trip's passes): its building tag
 *  and the state tags it gives come from its row in the glossary. */
export function PassById({ term, name }: { term: string; name: string }) {
  const { game } = useCtx();
  const g = useGlossary();
  const tags = g.terms.find((x) => x.id === term)?.row?.tags ?? [];
  const origin = tags.find((x) => tagDef(game, x)?.family === 'origin');
  const gives = tags.filter((x) => tagDef(game, x)?.family === 'state').map((tag) => ({ tag }));
  return <PassItem term={term} name={name} origin={origin} gives={gives} />;
}

/** A building named in a line (守城时入场, a report's source): its icon and name as a plate;
 *  opens the building's card. */
export function FacilityChip({ id, name, icon }: { id: string; name: string; icon?: string }) {
  const inCard = useContext(InCard);
  const g = useGlossary();
  const term = `facility.${id}`;
  const has = g.terms.some((x) => x.id === term);
  return (
    <span className="chip fac-chip" title={name} {...(has ? opener(term, !inCard) : {})}>
      {icon ? (
        <span className="chip-ico">
          <Icon id={icon} size={16} />
        </span>
      ) : null}
      <span className="chip-name">{name}</span>
    </span>
  );
}

/** 守城: what one defend row puts on the field — the state tag it gives as a plate (`to` words it
 *  as for the defenders or for the foes unless `bare`), or, for a row that only does something
 *  (医疗, 市集), the row as a reaction plate with its building tag's icon; what it does is on the
 *  card either opens. */
export function DefendGives({ row, bare }: { row: DefendRowView; bare?: boolean }) {
  const { game } = useCtx();
  if (row.gives) {
    return (
      <span className="row defend-gives" style={{ gap: 3 }}>
        {bare ? null : <span className="tiny muted">{t(row.gives.to === 'foes' ? 'defend.to.foes' : 'defend.to.defenders')}</span>}
        <TagChip tag={row.gives.tag} n={row.gives.n} />
      </span>
    );
  }
  return <ReactionChip term={row.term} name={row.name} icon={tagDef(game, row.tag)?.icon} />;
}

/** 守城时: a building's defend rows in a line, `label` (opens the occasion's card) first. */
export function DefendLine({ rows, label }: { rows: DefendRowView[] | undefined; label: string }) {
  if (!rows?.length) return null;
  return (
    <span className="row wrap defend-line" style={{ gap: 4 }}>
      <Term id="at.defend">
        <span className="tiny muted">{label}</span>
      </Term>
      {rows.map((r) => (
        <DefendGives key={r.id} row={r} />
      ))}
    </span>
  );
}

/** A tile named in a line: its label; selects it on the map. */
export function TileLink({ tile }: { tile: number }) {
  const { view, selectTile, setFocusTile } = useCtx();
  const x = view.tiles[tile];
  if (!x) return null;
  return (
    <button
      className="tile-link num"
      onClick={(e) => {
        e.stopPropagation();
        selectTile(tile);
        setFocusTile(tile);
      }}
    >
      {x.label}
    </button>
  );
}

/** 路过 on a trip (`TripView.passed`): `label` first, then each pass row where it went off. */
export function PassedLine({ passed, label }: { passed: PassedView[] | undefined; label: string }) {
  if (!passed?.length) return null;
  return (
    <div className="row wrap small passed-line" style={{ gap: 4 }}>
      <Term id="at.pass">
        <span className="tiny muted">{label}</span>
      </Term>
      {passed.map((x, k) => (
        <span key={k} className="row" style={{ gap: 3 }}>
          <span className="tiny faint">{x.label}</span>
          <PassById term={`reaction.${x.id}`} name={x.name} />
        </span>
      ))}
    </div>
  );
}

/** What a doctrine or a building puts on and plays off (`doctrine.<id>` / `facility.<id>`), from the glossary. */
export function CarryIO({ id }: { id: string }) {
  const g = useGlossary();
  const x = g.carries[id];
  return x ? <TagIO reads={x.reads} writes={x.writes} /> : null;
}

/** What a skill, trait, item, doctrine or building puts on and what it plays off: two short
 *  lists of tag plates, a word before each; how is on each tag's card. */
export function TagIO({ reads, writes }: { reads: Tag[]; writes: Tag[] }) {
  if (!reads.length && !writes.length) return null;
  return (
    <span className="row wrap tag-io" style={{ gap: 4 }}>
      {writes.length ? <span className="faint tiny">{t('common.tag.writes')}</span> : null}
      {writes.map((w) => (
        <TagChip key={'w' + w} tag={w} />
      ))}
      {reads.length ? <span className="faint tiny">{t('common.tag.reads')}</span> : null}
      <RowTags tags={reads} />
    </span>
  );
}
