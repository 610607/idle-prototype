import { useMemo, type ReactNode } from 'react';
import { t, tn } from '../i18n';
import type { Glossary, Ref, RoutineEntry, RoutineMark, RoutineSide, RoutineSource, RoutineView, View } from '../types';
import { Section, TagChip, useCtx } from './common';
import { cardRef, opRef, ReactionChip, RefChip, Said, squadRef, unitRef, useGlossary } from './Term';
import { reactionRows } from './Floats';

export function useRoutine(): RoutineView | null {
  const { game, view } = useCtx();
  const shown = !!view.research;
  return useMemo(() => (shown ? game.routine() : null), [game, view.revision, shown]); // eslint-disable-line react-hooks/exhaustive-deps
}

export function RoutinePanel() {
  const r = useRoutine();
  if (!r) return null;
  return (
    <Section id="routine-panel" title={t('research.routine.title')} icon="trait-resonance" tone="rift" hint={t('research.routine.hint', { formed: r.formed.length })}>
      <div className="tiny faint" style={{ marginBottom: 8 }}>
        {t('research.routine.note')}
      </div>
      <div className="stack" style={{ gap: 8 }}>
        {r.formed.length === 0 ? <div className="empty small">{t('research.routine.none')}</div> : null}
        {r.formed.map((e) => (
          <Entry key={e.id} e={e} formed />
        ))}
      </div>
    </Section>
  );
}

function sourceRef(g: Glossary, view: View, src: RoutineSource): Ref | undefined {
  const kind = src.kind === 'item' ? 'equip' : src.kind === 'weather' ? 'modifier' : src.kind;
  return cardRef(g, `${kind}.${src.id}`, view);
}

function whoRef(view: View, who: string | null): Ref | undefined {
  if (!who) return undefined;
  const o = view.operatives.find((x) => x.ref.name === who);
  if (o) return opRef(view, o.id);
  const c = view.candidates?.find((x) => x.op.ref.name === who);
  return c?.ref;
}

function SourceList({ sources }: { sources: RoutineSource[] }) {
  const { view } = useCtx();
  const g = useGlossary();
  const sep = t('research.routine.sep');
  const clauseSep = t('research.routine.lack_sep');
  // 按持有者分组，和引擎 grouped 的顺序一致，每一项都画成标准 RefChip
  const groups: { who: string | null; items: RoutineSource[] }[] = [];
  for (const s of sources) {
    const last = groups[groups.length - 1];
    if (last && last.who === s.who) last.items.push(s);
    else groups.push({ who: s.who, items: [s] });
  }
  return (
    <>
      {groups.map((gr, k) => {
        const wr = whoRef(view, gr.who);
        return (
          <span key={k} className="row wrap" style={{ display: 'inline-flex', gap: 3 }}>
            {k > 0 ? <span>{clauseSep}</span> : null}
            {gr.who ? (wr ? <RefChip r={wr} /> : <span>{gr.who}</span>) : null}
            {gr.items.map((it, j) => {
              const sr = sourceRef(g, view, it);
              return (
                <span key={it.kind + it.id + j} className="row" style={{ display: 'inline-flex', gap: 2 }}>
                  {j > 0 ? <span>{sep}</span> : null}
                  {sr ? <RefChip r={sr} /> : <span>{it.name}</span>}
                </span>
              );
            })}
          </span>
        );
      })}
    </>
  );
}

function Entry({ e: engine, formed }: { e: RoutineEntry; formed?: boolean }) {
  const { view } = useCtx();
  const g = useGlossary();
  const sep = t('research.routine.sep');
  const row = reactionRows(g).get(engine.id);
  const e = row?.known && !engine.seen ? { ...engine, seen: true, name: row.name, text: row.effects.join(t('term.sep')) } : engine;
  const sides = [e.a, e.b].filter((s) => s.givers.length || s.foes.length);
  return (
    <div className={'card flat' + (formed ? '' : ' unseen')} style={{ minWidth: 0 }}>
      <div className="row wrap" style={{ gap: 4 }}>
        <TagChip r={e.a.tag.ref} tag={e.a.tag.id} />
        <span className="faint">+</span>
        <TagChip r={e.b.tag.ref} tag={e.b.tag.id} />
        <span className="faint">→</span>
        <ReactionChip term={`reaction.${e.id}`} name={e.name} known={e.seen} />
        <span className="grow" />
        {e.seen ? <span className="tiny muted num">{t('research.codex.counts', { cycle: e.this_cycle, total: e.total })}</span> : null}
      </div>
      {sides.length ? (
        <div className="stack small" style={{ gap: 4, marginTop: 4 }}>
          {sides.map((s, k) => (
            <Side key={`${s.tag.id}:${k}`} s={s} sep={sep} />
          ))}
        </div>
      ) : null}
      {e.boosts.length ? (
        <div className="row wrap small good" style={{ marginTop: 2, gap: 4 }}>
          {tn('research.routine.boosts', { list: <SourceList sources={e.boosts} /> })}
        </div>
      ) : null}
      {formed && e.squads.length > 1 ? (
        <div className="row wrap tiny faint" style={{ gap: 4 }}>
          {tn('research.routine.squads', {
            names: e.squads.map((sn, k) => {
              const sq = view.squads.find((x) => x.ref.name === sn);
              const sr = sq ? squadRef(view, sq.id) : undefined;
              return (
                <span key={sn}>
                  {k > 0 ? sep : null}
                  {sr ? <RefChip r={sr} /> : sn}
                </span>
              );
            }),
          })}
        </div>
      ) : null}
    </div>
  );
}

function Side({ s, sep }: { s: RoutineSide; sep: string }) {
  const { view } = useCtx();
  const g = useGlossary();
  const parts: ReactNode[] = [];
  if (s.givers.length) parts.push(<SourceList key="g" sources={s.givers} />);
  if (s.foes.length) {
    parts.push(
      <span key="f" className="row wrap" style={{ display: 'inline-flex', gap: 3 }}>
        {tn('research.routine.foes', {
          names: s.foes.map((fn, k) => {
            const er = unitRef(g, view, fn, 'enemy');
            return (
              <span key={fn}>
                {k > 0 ? sep : null}
                {er ? <RefChip r={er} /> : fn}
              </span>
            );
          }),
        })}
      </span>,
    );
  }
  return (
    <div className="row wrap" style={{ gap: 4, overflowWrap: 'anywhere' }}>
      <span className="faint">{tn('research.routine.gives', { tag: <TagChip r={s.tag.ref} tag={s.tag.id} /> })}</span>
      {parts.map((p, k) => (
        <span key={k} className="row wrap" style={{ display: 'inline-flex', gap: 3 }}>
          {k > 0 ? <span>{t('research.routine.lack_sep')}</span> : null}
          {p}
        </span>
      ))}
    </div>
  );
}

export function RoutineMarks({ marks }: { marks?: RoutineMark[] }) {
  if (!marks?.length) return null;
  return (
    <span className="row wrap" style={{ gap: 4 }}>
      {marks.map((m) => (
        <span key={m.kind + m.reaction} className="chip">
          <Said text={m.label} />
        </span>
      ))}
    </span>
  );
}
