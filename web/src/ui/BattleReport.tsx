import { memo, useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { t, tn } from '../i18n';
import { Icon } from '../icons';
import type { BattleReport as Report, Diagnosis, LogEntry, SnapUnit } from '../types';
import { HpShieldBar, OUTCOME_NAMES, Page, TagChip, useCtx } from './common';
import { cardRef, DiagnosisLine, heldTags, ReactionChip, RefChip, Said, shieldLike, stateTags, unitRef, useGlossary } from './Term';
import { reactionRows } from './Floats';
import { Button, Segmented } from './kit';

export function ReportSheet({
  title,
  load,
  diagnosis,
  at,
  onClose,
}: {
  title: string;
  load: () => Report | null;
  diagnosis?: () => Diagnosis | null;
  at?: number;
  onClose: () => void;
}) {
  const report = useMemo(load, [load]);
  // The replay is gone (not saved, or dropped for newer ones): the diagnosis kept with the event stays.
  const kept = useMemo(() => (report ? null : (diagnosis?.() ?? null)), [report, diagnosis]);
  return (
    <Page title={<Said text={title} />} icon="report" onClose={onClose}>
      {report ? (
        <BattleReport report={report} at={at} />
      ) : (
        <div className="col" style={{ gap: 8 }}>
          <p className="muted">{t('report.missing')}</p>
          {kept ? <DiagnosisLine d={kept} /> : null}
        </div>
      )}
    </Page>
  );
}

/** `at`: start stopped at this entry instead of playing from the top. */
export function BattleReport({ report, at }: { report: Report; at?: number }) {
  const { view } = useCtx();
  const g = useGlossary();
  const log = report.log;
  const [cursor, setCursor] = useState(() => Math.max(0, Math.min(log.length - 1, at ?? 0)));
  const [playing, setPlaying] = useState(at === undefined);
  const [speed, setSpeed] = useState(1);
  const [formulas, setFormulas] = useState(false);
  const listRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!playing) return;
    if (cursor >= log.length - 1) {
      setPlaying(false);
      return;
    }
    const e = log[cursor + 1];
    const base = e?.kind === 'wave' ? 900 : e?.kind === 'round' ? 350 : e && e.depth > 0 ? 450 : 600;
    const id = window.setTimeout(() => setCursor((c) => Math.min(log.length - 1, c + 1)), base / speed);
    return () => window.clearTimeout(id);
  }, [playing, cursor, speed, log]);

  useEffect(() => {
    const el = listRef.current?.querySelector<HTMLElement>(`[data-k="${cursor}"]`);
    // 只滚战报框自己，不带着整页一起滚（小地图整页播放时，滚整页会把双方卡片和按钮滚出屏幕）。
    const box = listRef.current;
    if (el && box) {
      const top = el.offsetTop; // .log 是 position: relative，行的 offsetTop 就从框顶算
      if (top < box.scrollTop) box.scrollTop = top;
      else if (top + el.offsetHeight > box.scrollTop + box.clientHeight) box.scrollTop = top + el.offsetHeight - box.clientHeight;
    }
  }, [cursor]);

  const cur = log[cursor];
  const snap = useMemo(() => {
    for (let k = cursor; k >= 0; k--) {
      const s = log[k]?.snap;
      if (s && s.length) return s;
    }
    return null;
  }, [cursor, log]);

  const chain = useMemo(() => {
    const set = new Set<number>();
    if (!cur) return set;
    const byId = new Map(log.map((e) => [e.id, e]));
    let c: LogEntry | undefined = cur;
    while (c?.cause !== undefined) {
      set.add(c.cause);
      c = byId.get(c.cause);
    }
    for (const e of log) if (e.cause === cur.id) set.add(e.id);
    return set;
  }, [cur, log]);

  // 点一行跳到那一条。各行只在自己的样子变了时重画（回放每走一条只动两三行）。
  const pick = useCallback((k: number) => {
    setPlaying(false);
    setCursor(k);
  }, []);

  const outcomeTone = report.outcome === 'victory' || report.outcome === 'planned' ? 'good' : 'bad';

  return (
    <div className="split">
      <div className="col" style={{ gap: 12 }}>
        <div className="row wrap" style={{ gap: 12 }}>
          <OutcomeBanner outcome={report.outcome} tone={outcomeTone} />
          <span className="small muted">
            {t('report.summary', { cleared: report.waves_cleared, total: report.total_waves, rounds: report.rounds, yield: Math.round(report.yield_bp / 100) })}
          </span>
          {report.warden_gain ? (
            <span className="small good">
              {tn('report.warden_gain', { fac: <RefChip r={cardRef(g, 'facility.grounding_grid', view)} />, n: report.warden_gain })}
            </span>
          ) : null}
        </div>
        <DiagnosisLine d={report.diagnosis} />
        {report.reactions?.length ? <ReactionLine reactions={report.reactions} /> : null}

        {snap ? <Field snap={snap} actor={cur?.actor} target={cur?.target} /> : null}

        <div className="player">
          <Button small onClick={() => setCursor(0)} aria-label={t('report.player.start')}>
            ⏮
          </Button>
          <Button small onClick={() => setCursor((c) => Math.max(0, c - 1))} aria-label={t('report.player.prev')}>
            ◀
          </Button>
          <Button variant="primary" small onClick={() => setPlaying((p) => !p)}>
            <Icon id={playing ? 'pause' : 'play'} />
            {playing ? t('report.player.pause') : t('report.player.play')}
          </Button>
          <Button small onClick={() => setCursor((c) => Math.min(log.length - 1, c + 1))} aria-label={t('report.player.next')}>
            ▶
          </Button>
          <button
            className="btn small"
            onClick={() => {
              setPlaying(false);
              setCursor(log.length - 1);
            }}
          >
            {t('report.player.end')}
          </button>
          <Segmented items={[1, 2, 4].map((s) => ({ id: String(s), name: <>{s}×</> }))} current={String(speed)} onPick={(s) => setSpeed(Number(s))} />
          <label className="switch small">
            <input type="checkbox" checked={formulas} onChange={(e) => setFormulas(e.target.checked)} />
            {t('report.player.formulas')}
          </label>
        </div>
        <input
          type="range"
          min={0}
          max={Math.max(0, log.length - 1)}
          value={cursor}
          onChange={(e) => {
            setPlaying(false);
            setCursor(Number(e.target.value));
          }}
          aria-label={t('report.player.seek')}
        />
        <Summary report={report} />
      </div>

      <div className="col">
        <div className="log" ref={listRef}>
          {log.map((e, k) => (
            <LogRow key={e.id} e={e} k={k} at={k > cursor ? 'future' : k === cursor ? 'current' : ''} chain={chain.has(e.id)} formula={formulas || k === cursor} pick={pick} />
          ))}
        </div>
      </div>
    </div>
  );
}

const LogRow = memo(function LogRow({ e, k, at, chain, formula, pick }: { e: LogEntry; k: number; at: '' | 'future' | 'current'; chain: boolean; formula: boolean; pick: (k: number) => void }) {
  return (
    <div
      data-k={k}
      className={'log-entry ' + e.kind + (at ? ' ' + at : '') + (chain ? ' chain' : '')}
      style={{ paddingLeft: 6 + e.depth * 18 }}
      onClick={() => pick(k)}
    >
      {e.kind === 'round' ? t('report.log.round', { n: e.round }) : <Said text={e.text} segs={e.text_segs} />}
      {e.kind !== 'wave' &&
        e.tags?.map((tg) => (
          <span key={tg} className="prose-ref" data-before>
            <TagChip tag={tg} />
          </span>
        ))}
      {e.formula && formula ? <div className="formula">{e.formula}</div> : null}
    </div>
  );
});

function Field({ snap, actor, target }: { snap: SnapUnit[]; actor?: string; target?: string }) {
  const allies = snap.filter((u) => u.side === 'ally');
  const enemies = snap.filter((u) => u.side === 'enemy');
  return (
    <div className="field">
      <div className="side">
        {allies.map((u, k) => (
          <UnitBox key={k} u={u} actor={actor} target={target} />
        ))}
      </div>
      <div className="vs">{t('report.field.vs')}</div>
      <div className="side">
        {enemies.map((u, k) => (
          <UnitBox key={k} u={u} actor={actor} target={target} />
        ))}
      </div>
    </div>
  );
}

function UnitBox({ u, actor, target }: { u: SnapUnit; actor?: string; target?: string }) {
  const { game, view } = useCtx();
  const g = useGlossary();
  const ur = unitRef(g, view, u.name, u.side, u.fixture);
  if (u.fixture) {
    return (
      <div className={'unit ally fixture' + (actor === u.name ? ' actor' : '')} title={t('report.unit.fixture_title')}>
        <div className="row">
          {ur ? <RefChip r={ur} /> : <span className="grow ellipsis">{u.name}</span>}
          <span className="grow" />
          <span className="faint tiny">{t('report.unit.fixture')}</span>
        </div>
        {u.pp > 0 ? <div className="faint tiny">PP {u.pp}</div> : null}
      </div>
    );
  }
  const cls = 'unit ' + u.side + (u.alive ? '' : ' dead') + (actor === u.name ? ' actor' : '') + (target === u.name ? ' target' : '');
  const pct = Math.max(0, Math.min(100, (u.hp / Math.max(1, u.max_hp)) * 100));
  const tone = pct < 30 ? 'bad' : pct < 60 ? 'warn' : 'good';
  const shield = u.alive ? Math.max(0, u.shield) : 0;
  return (
    <div className={cls} data-inactive={u.alive ? undefined : true}>
      <div className="row">
        {ur ? (
          <RefChip r={ur} />
        ) : (
          <>
            <Icon id={u.icon} />
            <span className="grow ellipsis">{u.name}</span>
          </>
        )}
        <span className="faint tiny">{u.host ? t('report.unit.rider', { host: u.host }) : u.front ? t('row.front') : t('row.back')}</span>
        <span className="grow" />
        <span className="num tiny">
          {u.hp}/{u.max_hp}
          {shield > 0 ? <span className="shield-num">{t('report.unit.shield_num', { n: shield })}</span> : null}
        </span>
      </div>
      <HpShieldBar hp={u.hp} max={u.max_hp} shield={shield} tone={tone} />
      <div className="tags">
        {heldTags(game).map((d, k) => ((u.tags[k] ?? 0) > 0 && !shieldLike(d) ? <TagChip key={d.id} tag={d.id} n={u.tags[k]} /> : null))}
        {u.pp > 0 ? <span className="faint tiny">PP {u.pp}</span> : null}
      </div>
    </div>
  );
}

function Summary({ report }: { report: Report }) {
  const { game, view } = useCtx();
  const g = useGlossary();
  const allies = report.units.filter((u) => u.side === 'ally');
  return (
    <details open>
      <summary>{t('report.stats.title')}</summary>
      <table className="tide" style={{ marginTop: 6 }}>
        <thead>
          <tr>
            <th>{t('report.stats.ally')}</th>
            <th>{t('report.stats.dealt')}</th>
            <th>{t('report.stats.taken')}</th>
            <th>{tn('report.stats.healed', { shield: <TagChip tag="shield" compact /> })}</th>
            <th>{t('report.stats.reactions')}</th>
          </tr>
        </thead>
        <tbody>
          {allies.map((u) => {
            const ur = unitRef(g, view, u.name, 'ally');
            return (
              <tr key={u.key}>
                <td>
                  {ur ? <RefChip r={ur} /> : u.name} {u.alive ? '' : t('report.stats.down')}
                  {u.host ? (
                    <div className="faint tiny">
                      {t('report.unit.rider', { host: report.units.find((h) => h.key === u.host)?.name ?? u.host })}
                    </div>
                  ) : null}
                </td>
                <td className="num">{u.dealt}</td>
                <td className="num">{u.taken}</td>
                <td className="num">{u.healed}</td>
                <td className="num">{u.reactions}</td>
              </tr>
            );
          })}
        </tbody>
      </table>
      <div className="row wrap small" style={{ gap: 6, marginTop: 6 }}>
        <span className="muted">{t('report.stats.tags')}</span>
        {stateTags(game).map((tg, k) =>
          report.applied[k] || report.consumed[k] ? (
            <span key={tg.id} className="row" style={{ gap: 2 }}>
              <TagChip tag={tg.id} />
              <span className="num">
                {report.applied[k]}/{report.consumed[k]}
              </span>
            </span>
          ) : null,
        )}
      </div>
    </details>
  );
}

function ReactionLine({ reactions }: { reactions: [string, number][] }) {
  const rows = reactionRows(useGlossary());
  const name = (id: string) => rows.get(id)?.name ?? id;
  return (
    <div className="row wrap small" style={{ gap: 6 }}>
      <Icon id="trait-resonance" size={14} />
      <span className="muted">{t('report.reactions')}</span>
      {reactions.map(([id, n]) => (
        <ReactionChip key={id} term={'reaction.' + id} name={name(id)} n={n} known={rows.get(id)?.known ?? true} second={!!rows.get(id)?.by} />
      ))}
    </div>
  );
}

/** 胜负横幅：一条带子砸下来，赢了金色加一道反光、星星往外迸，输了红色晃两下（设计者 12-08：“胜”字换掉，要有动感）。 */
function OutcomeBanner({ outcome, tone }: { outcome: string; tone: 'good' | 'bad' }) {
  const word = outcome === 'victory' ? t('report.banner.victory') : OUTCOME_NAMES[outcome];
  return (
    <div className={'ob-banner ' + tone + (outcome === 'victory' ? ' win' : '')} role="status">
      {outcome === 'victory' ? (
        <span className="ob-stars" aria-hidden>
          {[0, 1, 2, 3, 4, 5].map((i) => (
            <i key={i} style={{ '--a': `${i * 60}deg` } as React.CSSProperties}>
              <Icon id="star" size={14} />
            </i>
          ))}
        </span>
      ) : null}
      <span className="ob-word">{word}</span>
    </div>
  );
}
