import { useMemo } from 'react';
import { t } from '../i18n';
import type { RoutineEntry, RoutineMark, RoutineSide, RoutineView } from '../types';
import { Section, TagChip, useCtx } from './common';
import { Term } from './Term';

// ---------------------------------------------------------------------------
// 本局套路 (engine `mech/routine.rs`, `client/routine.rs`): the reactions this cycle's squads can
// set off, who brings each half and what boosts it; the rest as the old codex (unseen ones stay a
// rumour). What is half there and what would fill it is not shown: that would pick for the player.

/** The engine's 本局套路 (not part of the view: `Game.routine`), once per revision. */
export function useRoutine(): RoutineView | null {
  const { game, view } = useCtx();
  const shown = !!view.research;
  return useMemo(() => (shown ? game.routine() : null), [game, view.revision, shown]); // eslint-disable-line react-hooks/exhaustive-deps
}

export function RoutinePanel() {
  const r = useRoutine();
  if (!r) return null;
  const seen = [...r.formed, ...r.rest].filter((e) => e.seen).length;
  const total = r.formed.length + r.rest.length;
  return (
    <Section id="routine-panel" title={t('research.routine.title')} icon="trait-resonance" tone="rift" hint={t('research.routine.hint', { formed: r.formed.length })}>
      {!r.open ? <div className="small warn" style={{ marginBottom: 6 }}>{t('research.routine.off', { names: r.openers.join(t('research.routine.sep')) })}</div> : null}
      <div className="tiny faint" style={{ marginBottom: 8 }}>
        {t('research.routine.note')}
      </div>
      <div className="stack" style={{ gap: 8 }}>
        {r.formed.length === 0 ? <div className="empty small">{t('research.routine.none')}</div> : null}
        {r.formed.map((e) => (
          <Entry key={e.id} e={e} formed />
        ))}
      </div>
      {r.rest.length ? (
        <details style={{ marginTop: 12 }}>
          <summary className="small muted" style={{ cursor: 'pointer' }}>
            {t('research.routine.rest', { seen, total })}
          </summary>
          <div className="stack" style={{ gap: 8, marginTop: 6 }}>
            {r.rest.map((e) => (
              <Entry key={e.id} e={e} />
            ))}
          </div>
        </details>
      ) : null}
    </Section>
  );
}

function Entry({ e, formed }: { e: RoutineEntry; formed?: boolean }) {
  const sep = t('research.routine.sep');
  const sides = [e.a, e.b].filter((s) => s.givers.length || s.foes.length);
  return (
    <div className={'card flat' + (formed ? '' : ' unseen')} style={{ minWidth: 0 }}>
      <div className="row wrap" style={{ gap: 4 }}>
        <TagChip tag={e.a.tag.id} />
        <span className="faint">+</span>
        <TagChip tag={e.b.tag.id} />
        <span className="faint">→</span>
        <Term id={`reaction.${e.id}`}>
          <b className={e.seen ? '' : 'faint'}>{e.name}</b>
        </Term>
        <span className="grow" />
        {e.seen ? <span className="tiny muted num">{t('research.codex.counts', { cycle: e.this_cycle, total: e.total })}</span> : null}
      </div>
      <div className={'small ' + (e.seen ? '' : 'muted')}>{e.seen ? e.text : t('research.codex.rumor', { text: e.text })}</div>
      {sides.length ? (
        <div className="stack small" style={{ gap: 2, marginTop: 4 }}>
          {sides.map((s) => (
            <Side key={s.tag.id} s={s} sep={sep} />
          ))}
        </div>
      ) : null}
      {e.boosts.length ? <div className="small good" style={{ marginTop: 2 }}>{t('research.routine.boosts', { list: e.boosts_grouped.join(t('research.routine.lack_sep')) })}</div> : null}
      {formed && e.squads.length > 1 ? <div className="tiny faint">{t('research.routine.squads', { names: e.squads.join(sep) })}</div> : null}
    </div>
  );
}

function Side({ s, sep }: { s: RoutineSide; sep: string }) {
  // One clause per person (their things joined by the engine), then the foes that carry it.
  const who = [...s.grouped];
  if (s.foes.length) who.push(t('research.routine.foes', { names: s.foes.join(sep) }));
  return (
    <div style={{ overflowWrap: 'anywhere' }}>
      <span className="faint">{t('research.routine.gives', { tag: s.tag.name })}</span> {who.join(t('research.routine.lack_sep'))}
    </div>
  );
}

/** The small marks a candidate carries: 加强 one of this cycle's formed routines. */
export function RoutineMarks({ marks }: { marks?: RoutineMark[] }) {
  if (!marks?.length) return null;
  return (
    <span className="row wrap" style={{ gap: 4 }}>
      {marks.map((m) => (
        <span key={m.kind + m.reaction} className="chip tiny rift">
          {m.label}
        </span>
      ))}
    </span>
  );
}
