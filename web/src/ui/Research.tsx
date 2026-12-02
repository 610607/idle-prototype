import { useMemo, useState } from 'react';
import { t, tn } from '../i18n';
import { Icon } from '../icons';
import { resWith } from '../resources';
import type { DoctrineView, ImpactView, Ref } from '../types';
import { Cost, Section, shows, softDisabled, useCtx } from './common';
import { cardRef, CarryIO, RefChip, resRef, rxRef, Said, useGlossary } from './Term';
import { RoutinePanel } from './Routine';
import { CodexPanel } from './Codex';

const RARITY = ['', t('research.rarity.common'), t('research.rarity.uncommon'), t('research.rarity.rare')];

export function ResearchPanel() {
  const { view } = useCtx();
  if (!shows(view, 'research')) {
    return (
      <div className="split">
        <div className="col">
          <RoutinePanel />
          <CodexPanel />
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
          <CodexPanel />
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
        <CodexPanel />
      </div>
    </div>
  );
}

function useImpact(): ImpactView | null {
  const { game, view } = useCtx();
  const n = view.research?.offers.length ?? 0;
  return useMemo(() => (n ? game.researchImpact() : null), [game, view.revision, n]); // eslint-disable-line react-hooks/exhaustive-deps
}

interface Gain {
  docRef: Ref | undefined;
  name: string;
  deltas: { text: string; better: boolean }[];
  lit: { id: string; name: string }[];
}

function Draw() {
  const { view, run } = useCtx();
  const g = useGlossary();
  const r = view.research;
  const impact = useImpact();
  const [gain, setGain] = useState<Gain | null>(null);
  if (!r) return null;
  const intelKey = resWith('research');
  const curKey = resWith('currency');
  const pick = (d: DoctrineView) => {
    const im = impact?.offers.find((x) => x.id === d.id);
    const docRef = d.ref ?? cardRef(g, `doctrine.${d.id}`, view);
    if (!run({ cmd: 'pick_doctrine', doctrine: d.id }, t('research.draw.picked', { name: d.name }))) return;
    setGain({
      docRef,
      name: d.name,
      deltas: (im?.lines ?? []).filter((l) => l.delta && l.change).map((l) => ({ text: l.delta!, better: l.change!.better })),
      lit: (im?.combos ?? [])
        .filter((c) => c.kind !== 'boost')
        .flatMap((c) => c.reactions.map((rx, i) => ({ id: rx, name: c.names[i] ?? rx }))),
    });
  };
  return (
    <Section
      title={t('research.draw.title')}
      icon="trait-book"
      tone="elec"
      hint={<RefChip r={resRef(intelKey)} n={view.resources[intelKey] ?? 0} />}
    >
      {gain && !r.offers.length ? <GainBar gain={gain} onClose={() => setGain(null)} /> : null}
      {r.offers.length ? (
        <>
          <div className="small muted" style={{ marginBottom: 6 }}>
            {t('research.draw.offers_note')}
          </div>
          <div className="stack" style={{ gap: 8 }}>
            {r.offers.map((d) => (
              <DoctrineCard key={d.id} d={d}>
                <button className="btn small primary" onClick={() => pick(d)}>
                  {t('research.draw.pick')}
                </button>
              </DoctrineCard>
            ))}
          </div>
          <div className="row wrap" style={{ marginTop: 8 }}>
            <button className="btn small" {...softDisabled(!r.reroll_ok, () => run({ cmd: 'reroll' }))}>
              {tn('research.draw.reroll', { cost: <Cost cost={{ [curKey]: r.reroll_cost }} have={view.resources} /> })}
            </button>
            <span className="small faint">{t('research.draw.reroll_note')}</span>
          </div>
        </>
      ) : (
        <div className="stack" style={{ gap: 6 }}>
          <div className="row wrap">
            {r.left > 0 ? (
              <button className="btn primary" {...softDisabled(!r.affordable, () => run({ cmd: 'research' }))}>
                {tn('research.draw.research', { cost: <Cost cost={{ [intelKey]: r.cost }} have={view.resources} /> })}
              </button>
            ) : null}
            <span className="small muted grow">
              {r.left === 0 ? t('research.draw.all_done') : t('research.draw.left', { n: r.left, step: r.step })}
            </span>
          </div>
          <div className="small faint">
            {tn('research.draw.intel_source', {
              intel: <RefChip r={resRef(intelKey)} />,
              archive: <RefChip r={cardRef(g, 'facility.archive', view)} />,
              prof: <RefChip r={cardRef(g, 'profession.clerk', view)} />,
            })}
          </div>
          {!r.reactions_on ? (
            <div className="small">
              <Icon id="trait-resonance" size={14} />{' '}
              {tn('research.draw.reactions_first', {
                hub: <RefChip r={cardRef(g, 'doctrine.react', view)} />,
              })}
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

function GainBar({ gain, onClose }: { gain: Gain; onClose: () => void }) {
  const g = useGlossary();
  const toRoutines = () => document.getElementById('routine-panel')?.scrollIntoView({ behavior: 'smooth', block: 'start' });
  return (
    <div className="callout gainbar">
      <div className="row">
        <Icon id="trait-book" size={16} />
        <b className="grow">{tn('research.gain.title', { name: gain.docRef ? <RefChip r={gain.docRef} /> : gain.name })}</b>
        <button className="btn small ghost" onClick={onClose}>
          {t('research.gain.close')}
        </button>
      </div>
      {gain.deltas.length ? (
        gain.deltas.map((d, i) => (
          <div key={i} className={'delta small ' + (d.better ? 'good' : 'bad')}>
            <Said text={d.text} />
          </div>
        ))
      ) : (
        <div className="small muted">{t('research.gain.none')}</div>
      )}
      {gain.lit.length ? (
        <div className="row wrap small">
          <span className="rift grow">
            {tn('research.gain.lit', {
              list: gain.lit.map((x, i) => (
                <span key={x.id}>
                  {i > 0 ? t('research.routine.sep') : null}
                  <RefChip r={rxRef(g, x.id, { name: x.name })} />
                </span>
              )),
            })}
          </span>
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

export function Archive() {
  const { game, view, run } = useCtx();
  const g = useGlossary();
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
            <span className="grow">
              <RefChip r={d.ref ?? cardRef(g, `doctrine.${d.id}`, view)} />{' '}
              <span className="muted">
                <Said text={d.desc} segs={d.desc_segs} />
              </span>
            </span>
          </label>
        ))}
      </div>
    </Section>
  );
}

function DoctrineCard({ d, compact, children }: { d: DoctrineView; compact?: boolean; children?: React.ReactNode }) {
  const { view } = useCtx();
  const g = useGlossary();
  const linked = d.links_held_refs ?? d.links_held.map((name) => {
    const found = [...rAll(view.research)].find((x) => x.name === name);
    return found ? (found.ref ?? cardRef(g, `doctrine.${found.id}`, view)) : undefined;
  });
  return (
    <div className="card flat">
      <div className="row wrap">
        <RefChip r={d.ref ?? cardRef(g, `doctrine.${d.id}`, view)} />
        <span className={`rarity r${d.rarity}`}>{RARITY[d.rarity] ?? ''}</span>
        {d.new && !d.held ? <span className="chip warn">{t('research.card.new')}</span> : null}
        <span className="grow" />
        {children}
      </div>
      <div className={compact ? 'small muted' : 'small'}>
        <Said text={d.desc} segs={d.desc_segs} />
      </div>
      <CarryIO id={'doctrine.' + d.id} />
      {d.links_held.length ? (
        <div className="row wrap small good" style={{ marginTop: 2, gap: 4 }}>
          {tn('research.card.links', {
            names: d.links_held.map((n, k) => (
              <span key={k}>{linked[k] ? <RefChip r={linked[k]} /> : t('research.card.link', { name: n })}</span>
            )),
          })}
        </div>
      ) : null}
    </div>
  );
}

function rAll(r: View['research']): DoctrineView[] {
  return r ? [...r.held, ...r.offers, ...r.archive, ...r.library] : [];
}

type View = import('../types').View;
