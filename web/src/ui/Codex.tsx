import { useState } from 'react';
import { t } from '../i18n';
import type { GlossaryRow } from '../types';
import { Section, useCtx } from './common';
import { cardRef, LinksView, ReactionChip, RefChip, RowTags, Said, Term, useGlossary } from './Term';

// ---------------------------------------------------------------------------
// 反应图鉴 (docs/design-v2-one-vocabulary.md): every row of this cycle's reaction table, grouped by
// occasion (战斗里 / 战斗里 · 研究加的 / 同格 / 相邻 / 叠到门槛 / 路过), both kinds of row (给 and 碰). A battle row nobody has set
// off yet is "？？？" with its rumour; the city's rows are known from the start. Pick a row to see
// 现有已知联动: who in this cycle carries each tag it asks for, and whether both sides are there now.
// Everything comes from the glossary (`client/glossary.rs`, `client/links.rs`), so a reaction seen
// in a replay reads known here at once. A row research added (第二段反应) reads a reaction card: its
// left side is that card, its reaction has two ✦, and it is faint while its doctrine is not held.

const KIND_KEY = { meet: 'codex.kind.meet', give: 'codex.kind.give', stack: 'codex.kind.stack' } as const;

export function CodexPanel({ open: start }: { open?: string }) {
  const g = useGlossary();
  const { view } = useCtx();
  const [open, setOpen] = useState<string | null>(start ?? null);
  const groups = g.terms.filter((x) => x.kind === 'at' && x.groups?.length);
  // The battle rows counted apart by the engine: the base table, and the rows research added.
  const f = view.research?.found;
  const base = t('codex.hint', { found: f?.found ?? 0, total: f?.total ?? 0 });
  const hint = f?.research_total ? `${base}${t('panels.sep.list')}${t('codex.hint_research', { found: f.research_found, total: f.research_total })}` : base;
  return (
    <Section id="codex-panel" title={t('codex.title')} icon="trait-book" tone="rift" hint={hint}>
      <div className="tiny faint" style={{ marginBottom: 6 }}>
        {t('codex.note')}
      </div>
      <div className="stack" style={{ gap: 10 }}>
        {groups.map((x) =>
          x.groups!.map((gr) => (
            <div key={gr.at + (gr.research ? ':research' : '')} className="codex-group">
              <div className="small muted codex-head">
                <Term id={x.id}>{gr.name}</Term>
                <span className="tiny faint num">{gr.rows.length}</span>
              </div>
              <div className="list codex-list">
                {gr.rows.map((r) => (
                  <CodexRow key={r.id} row={r} open={open === r.id} onPick={() => setOpen(open === r.id ? null : r.id)} />
                ))}
              </div>
            </div>
          )),
        )}
      </div>
    </Section>
  );
}

function CodexRow({ row, open, onPick }: { row: GlossaryRow; open: boolean; onPick: () => void }) {
  const g = useGlossary();
  const { view } = useCtx();
  const links = open ? g.terms.find((x) => x.id === row.term)?.links : undefined;
  const docRef = row.by ? (row.by.doctrine_ref ?? cardRef(g, row.by.doctrine, view)) : undefined;
  return (
    <div className={'codex-row' + (open ? ' open' : '') + (row.known ? '' : ' unseen') + (row.by && !row.by.held ? ' off' : '')}>
      <button className="list-item codex-pick" aria-expanded={open} onClick={onPick}>
        <span className="row wrap grow codex-sum" style={{ gap: 3 }}>
          <RowTags tags={row.tags} />
          <span className="faint">→</span>
          <ReactionChip term={row.term} name={row.name} known={row.known} second={!!row.by} />
        </span>
        <span className="tiny faint codex-kind">{t(KIND_KEY[row.kind])}</span>
      </button>
      {open ? (
        <div className="codex-detail">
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
          <div className="row wrap tiny" style={{ gap: 6 }}>
            {row.by && docRef ? <RefChip r={docRef} off={!row.by.held} /> : null}
            <Term id={row.term}>{t('codex.card')}</Term>
          </div>
          {links ? <LinksView links={links} /> : null}
        </div>
      ) : null}
    </div>
  );
}

/** Occasions whose count is “how many places it is in force now”, not “how many times it went off”. */
const LIVE: ReadonlySet<string> = new Set(['tile', 'adjacent', 'stacked', 'district']);
/** Rumours of unfound rows shown under the table (the rest stay as unknown plates). */
const LEDGER_RUMORS = 2;

/**
 * 整张反应表 before the tutorial's 收束 (docs/design-v2-tutorial.md “教学关之后”): every occasion of
 * this cycle's table side by side — 同一目标（战斗里）、相邻、同格、叠到门槛、路过、守城 — each row a
 * plate with how often it went off this cycle (the city's rows: in force at how many places now).
 * Rows not found yet stay “未知反应 ？”, and a rumour or two of them is written out under it. It is
 * the same glossary the codex reads; a plate opens its card.
 */
export function ReactionLedger() {
  const g = useGlossary();
  const groups = g.terms.filter((x) => x.kind === 'at' && x.groups?.length).flatMap((x) => x.groups!.map((gr) => ({ term: x.id, ...gr })));
  const rumors = groups
    .flatMap((gr) => gr.rows)
    .filter((r) => !r.known && r.rumor)
    .slice(0, LEDGER_RUMORS);
  return (
    <div className="ledger">
      <div className="small muted">{t('ledger.lead')}</div>
      <div className="ledger-grid">
        {groups.map((gr) => (
          <div key={gr.at + (gr.research ? ':research' : '')} className="ledger-col">
            <div className="small codex-head">
              <Term id={gr.term}>{gr.name}</Term>
              <span className="tiny faint">{t(LIVE.has(gr.at) ? 'ledger.live' : 'ledger.hits')}</span>
            </div>
            <div className="row wrap" style={{ gap: 3 }}>
              {gr.rows.map((r) => (
                <Term key={r.id} id={r.known ? r.term : gr.term} plain>
                  <span className={'chip rx-chip' + (r.known ? '' : ' unseen') + (r.by ? ' second' : '') + ((r.hits ?? 0) > 0 ? '' : ' ledger-idle')} data-inactive={(r.hits ?? 0) > 0 ? undefined : true}>
                    <span className="chip-name">{r.known ? r.name : t('term.rx_unknown')}</span>
                    {(r.hits ?? 0) > 0 ? <span className="num">×{r.hits}</span> : null}
                  </span>
                </Term>
              ))}
            </div>
          </div>
        ))}
      </div>
      {rumors.length ? (
        <div className="stack tiny muted" style={{ gap: 2 }}>
          {rumors.map((r) => (
            <span key={r.id}>{t('term.rumor', { text: r.rumor! })}</span>
          ))}
        </div>
      ) : null}
    </div>
  );
}
