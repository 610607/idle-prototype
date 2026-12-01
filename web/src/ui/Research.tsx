import { useMemo, useState } from 'react';
import { t, tn } from '../i18n';
import { Icon } from '../icons';
import { resIcon, resWith } from '../resources';
import type { DoctrineView, ImpactView, OfferImpact } from '../types';
import { Section, shows, useCtx } from './common';
import { RoutinePanel } from './Routine';

const RARITY = ['', t('research.rarity.common'), t('research.rarity.uncommon'), t('research.rarity.rare')];

// ---------------------------------------------------------------------------
// 研究 tab: intel buys a draw of three doctrines; held ones join every battle this cycle; a few can
// be filed in the knowledge base for later cycles. 本局套路 (with the old reaction codex folded in)
// shows what this cycle's squads can set off.

export function ResearchPanel() {
  const { view } = useCtx();
  // The tutorial lights the codex up before research opens: then the routines alone.
  if (!shows(view, 'research')) {
    return (
      <div className="split">
        <div className="col">
          <RoutinePanel />
        </div>
      </div>
    );
  }
  if (view.phase !== 'active') {
    return (
      <div className="split">
        <div className="col">
          <Archive />
        </div>
        <div className="col">
          <RoutinePanel />
        </div>
      </div>
    );
  }
  return (
    <div className="split">
      <div className="col">
        <Draw />
        <Held />
        <Archive />
      </div>
      <div className="col">
        <RoutinePanel />
      </div>
    </div>
  );
}

/** What each offer does for the squads now (engine `client/impact.rs`), only while there are offers. */
function useImpact(): ImpactView | null {
  const { game, view } = useCtx();
  const n = view.research?.offers.length ?? 0;
  return useMemo(() => (n ? game.researchImpact() : null), [game, view.revision, n]); // eslint-disable-line react-hooks/exhaustive-deps
}

/** The gain shown once a card is picked: its before/after per squad and the reactions it lights. */
interface Gain {
  name: string;
  deltas: { text: string; better: boolean }[];
  lit: string[];
}

function Draw() {
  const { view, run } = useCtx();
  const r = view.research;
  const impact = useImpact();
  const [gain, setGain] = useState<Gain | null>(null);
  if (!r) return null;
  const pick = (d: DoctrineView) => {
    const im = impact?.offers.find((x) => x.id === d.id);
    if (!run({ cmd: 'pick_doctrine', doctrine: d.id }, t('research.draw.picked', { name: d.name }))) return;
    setGain({
      name: d.name,
      deltas: (im?.lines ?? []).filter((l) => l.delta && l.change).map((l) => ({ text: l.delta!, better: l.change!.better })),
      lit: (im?.combos ?? []).filter((c) => c.kind !== 'boost').flatMap((c) => c.names),
    });
  };
  return (
    <Section title={t('research.draw.title')} icon="trait-book" tone="elec" hint={t('research.draw.intel', { n: view.resources[resWith('research')] ?? 0 })}>
      {gain && !r.offers.length ? <GainBar g={gain} onClose={() => setGain(null)} /> : null}
      {r.offers.length ? (
        <>
          <div className="small muted" style={{ marginBottom: 6 }}>
            {t('research.draw.offers_note')}
          </div>
          <div className="stack" style={{ gap: 8 }}>
            {r.offers.map((d) => (
              <DoctrineCard key={d.id} d={d} marks={<Impact o={impact?.offers.find((x) => x.id === d.id)} none={impact?.none ?? null} />}>
                <button className="btn small primary" onClick={() => pick(d)}>
                  {t('research.draw.pick')}
                </button>
              </DoctrineCard>
            ))}
          </div>
          <div className="row" style={{ marginTop: 8 }}>
            <button className="btn small" disabled={!r.reroll_ok} onClick={() => run({ cmd: 'reroll' })}>
              <Icon id={resIcon(resWith('currency'))} size={14} /> {t('research.draw.reroll', { n: r.reroll_cost })}
            </button>
            <span className="small faint">{t('research.draw.reroll_note')}</span>
          </div>
        </>
      ) : (
        <div className="stack" style={{ gap: 6 }}>
          <div className="row">
            {r.left > 0 ? (
              <button className="btn primary" disabled={!r.affordable} onClick={() => run({ cmd: 'research' })}>
                <Icon id="res-intel" size={16} /> {t('research.draw.research', { n: r.cost })}
              </button>
            ) : null}
            <span className="small muted grow">
              {r.left === 0 ? t('research.draw.all_done') : t('research.draw.left', { n: r.left, step: r.step })}
            </span>
          </div>
          <div className="small faint">{t('research.draw.intel_source')}</div>
          {!r.reactions_on ? (
            <div className="small">
              <Icon id="trait-resonance" size={14} /> {t('research.draw.reactions_first')}
            </div>
          ) : null}
        </div>
      )}
      {r.unlock_ring !== null && r.unlock_count > 0 ? (
        <div className="callout rift" style={{ marginTop: 10 }}>
          <Icon id="lock" />
          <span>
            {tn('research.draw.unlock', {
              ring: <span className="num">{r.unlock_ring}</span>,
              n: <span className="num">{r.unlock_count}</span>,
            })}
          </span>
        </div>
      ) : null}
    </Section>
  );
}

/** Under a card: what it would do for each squad now, the routines it completes or boosts, and when it
 * does nothing, why. */
function Impact({ o, none }: { o?: OfferImpact; none: string | null }) {
  if (!o && !none) return null;
  return (
    <div className="impact">
      {o?.idle ? <b className="idle">{t('research.impact.idle')}</b> : <b className="muted">{t('research.impact.title')}</b>}
      {o?.combos.map((c) => (
        <span key={c.kind + c.reactions.join()} className={c.kind === 'boost' ? 'rift' : 'good'}>
          {c.text}
        </span>
      ))}
      {o?.lines.map((l, i) => (
        <span key={i} className={l.change ? (l.change.better ? 'good' : 'bad') : 'idle'}>
          {l.text}
        </span>
      ))}
      {none ? <span className="idle">{none}</span> : null}
    </div>
  );
}

/** After a pick: "某队：读数 从 A 到 B" for each squad it moved, and the reactions it lights (into 本局套路). */
function GainBar({ g, onClose }: { g: Gain; onClose: () => void }) {
  const toRoutines = () => document.getElementById('routine-panel')?.scrollIntoView({ behavior: 'smooth', block: 'start' });
  return (
    <div className="callout gainbar">
      <div className="row">
        <Icon id="trait-book" size={16} />
        <b className="grow">{t('research.gain.title', { name: g.name })}</b>
        <button className="btn small ghost" onClick={onClose}>
          {t('research.gain.close')}
        </button>
      </div>
      {g.deltas.length ? (
        g.deltas.map((d, i) => (
          <div key={i} className={'delta small ' + (d.better ? 'good' : 'bad')}>
            {d.text}
          </div>
        ))
      ) : (
        <div className="small muted">{t('research.gain.none')}</div>
      )}
      {g.lit.length ? (
        <div className="row wrap small">
          <span className="rift grow">{t('research.gain.lit', { list: g.lit.join(t('research.routine.sep')) })}</span>
          <button className="btn small" onClick={toRoutines}>
            {t('research.gain.routines')}
          </button>
        </div>
      ) : null}
    </div>
  );
}

function Held() {
  const { view, run } = useCtx();
  const r = view.research;
  if (!r) return null;
  const full = r.archive.length >= r.archive_slots;
  return (
    <Section title={t('research.held.title')} icon="rules" tone="good" hint={t('research.held.hint', { n: r.held.length, known: r.known, total: r.total })}>
      {r.held.length === 0 ? <div className="empty">{t('research.held.empty')}</div> : null}
      <div className="stack" style={{ gap: 8 }}>
        {r.held.map((d) => (
          <DoctrineCard key={d.id} d={d} compact>
            {d.archived ? (
              <span className="chip good">{t('research.held.archived')}</span>
            ) : (
              <button className="btn small ghost" disabled={full} title={full ? t('research.held.full_title', { n: r.archive_slots }) : t('research.held.archive_title')} onClick={() => run({ cmd: 'archive', doctrine: d.id, on: true }, t('research.held.archived_toast', { name: d.name }))}>
                {t('research.held.archive')}
              </button>
            )}
          </DoctrineCard>
        ))}
      </div>
    </Section>
  );
}

/** The 知识库: every doctrine ever researched; a few slots say which ones the next cycle starts with. */
export function Archive() {
  const { game, view, run } = useCtx();
  const r = view.research;
  if (!r) return null;
  const full = r.archive.length >= r.archive_slots;
  return (
    <Section title={t('research.archive.title')} icon="seal" tone="rift" hint={t('research.archive.hint', { n: r.archive.length, slots: r.archive_slots, have: r.library.length, total: r.total })}>
      {r.library.length === 0 ? (
        <div className="empty">
          {t('research.archive.empty', {
            levels: game.balance.org_perks.archive.map((n) => t('research.archive.level', { n })).join(t('research.archive.level_sep')),
          })}
        </div>
      ) : (
        <div className="small muted" style={{ marginBottom: 6 }}>
          {t('research.archive.note')}
        </div>
      )}
      <div className="stack" style={{ gap: 4 }}>
        {r.library.map((d) => (
          <label key={d.id} className="switch small" style={{ alignItems: 'flex-start' }}>
            <input
              type="checkbox"
              checked={d.archived}
              disabled={!d.archived && full}
              onChange={(e) => run({ cmd: 'archive', doctrine: d.id, on: e.target.checked })}
            />
            <Icon id={d.icon} size={16} />
            <span>
              <b>{d.name}</b> <span className="muted">{d.desc}</span>
            </span>
          </label>
        ))}
      </div>
    </Section>
  );
}

function DoctrineCard({ d, compact, marks, children }: { d: DoctrineView; compact?: boolean; marks?: React.ReactNode; children?: React.ReactNode }) {
  return (
    <div className="card flat">
      <div className="row">
        <Icon id={d.icon} size={20} />
        <b>{d.name}</b>
        <span className={`rarity r${d.rarity}`}>{RARITY[d.rarity] ?? ''}</span>
        {d.new && !d.held ? <span className="chip warn">{t('research.card.new')}</span> : null}
        <span className="grow" />
        {children}
      </div>
      <div className={compact ? 'small muted' : 'small'}>{d.desc}</div>
      {marks}
      {d.links_held.length ? (
        <div className="small good" style={{ marginTop: 2 }}>
          {t('research.card.links', { names: d.links_held.map((n) => t('research.card.link', { name: n })).join('') })}
        </div>
      ) : null}
    </div>
  );
}
