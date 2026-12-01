import { useMemo, useState } from 'react';
// `t` is the tile throughout this file, so the text lookup goes by `tr`.
import { t as tr } from '../i18n';
import { Icon } from '../icons';
import { adjacent as touches, board, xy } from '../board';
import type { Command, Dial, DryRun, GarrisonOption, TileView } from '../types';
import { Cost, DIAL_NAMES, DryRunView, facilityDef, fastPace, fmtIn, OUTCOME_NAMES, Section, shows, TagIO, useCtx } from './common';
import { CarryIO, TagChip, Term, useGlossary } from './Term';
import { reactionRows } from './Floats';

const TERRAIN_NAMES: Record<string, string> = {
  unknown: tr('terrain.unknown'),
  hq: tr('terrain.hq'),
  city: tr('terrain.city'),
  rift: tr('terrain.rift'),
  special: tr('terrain.special'),
  barrier: tr('terrain.barrier'),
};
const SPECIAL_NAMES: Record<string, string> = {
  landmark: tr('tile.special.landmark'),
  cache: tr('tile.special.cache'),
  clue: tr('tile.special.clue'),
  core: tr('tile.special.core'),
};

/** 曾经的用途 of a fixed map's plot, as a phrase ("曾是诊所"); empty without one. */
export function formerText(game: import('../engine/client').Game, former: string | undefined): string {
  if (!former) return '';
  if (former === 'housing') return tr('tile.former.housing');
  const def = facilityDef(game, former);
  const name = def?.name ?? former;
  if (def && Object.keys(def.output ?? {}).length > 0) {
    return tr('tile.former.bonus', { name, pct: Math.round(game.balance.former_bonus_bp / 100) });
  }
  return tr('tile.former.facility', { name });
}

/** The selected tile's actions, right under the map: claim (with its price), dispatch per squad
 *  (with the engine's preview), build, guard, the rift dial; the plain facts fold away below. */
export function TilePanel({ tile, onClose }: { tile: number; onClose: () => void }) {
  const { view } = useCtx();
  const t = view.tiles[tile]!;
  const district = t.district !== undefined ? view.districts.find((d) => d.id === t.district) : undefined;
  const icon = t.terrain === 'hq' ? 'tile-hq' : t.terrain === 'rift' ? 'tile-rift' : t.terrain === 'barrier' ? 'tile-barrier' : t.revealed ? 'tile-city' : 'fog';
  const defense = t.border && shows(view, 'garrison');
  const build = t.owned && t.terrain === 'city' && !!view.facilities;
  const dial = t.owned && t.terrain === 'rift' && !!t.rift && shows(view, 'dial');
  const claim = t.claimable && shows(view, 'claim');
  const enemies = !t.owned && t.revealed && t.enemies.length > 0;
  return (
    <section className="tile-panel" aria-label={t.label}>
      <div className="tile-panel-head">
        <Icon id={icon} size={32} />
        <div className="grow" style={{ minWidth: 0 }}>
          <h3 className="ellipsis">
            {t.label} · {t.special ? SPECIAL_NAMES[t.special] : TERRAIN_NAMES[t.terrain]}
          </h3>
          <div className="tiny muted ellipsis">
            {[district?.name, t.revealed && t.terrain !== 'barrier' && t.terrain !== 'hq' ? tr('tile.panel.warden', { n: t.warden }) : '']
              .filter(Boolean)
              .join(' · ')}
          </div>
        </div>
        <button className="btn ghost small" onClick={onClose} aria-label={tr('tile.panel.close')} title={tr('tile.panel.close')}>
          <Icon id="close" size={16} />
        </button>
      </div>
      <div className="tile-panel-body">
        {claim ? <ClaimBlock t={t} /> : null}
        {t.alert && shows(view, 'counter') ? <AlertBlock t={t} /> : null}
        {enemies ? <EnemyBlock t={t} /> : null}
        {build ? <BuildBlock t={t} /> : null}
        {t.owned && t.district !== undefined && !t.alert && shows(view, 'policy') ? <ZoneBlock t={t} /> : null}
        {defense ? <DefenseBlock t={t} /> : null}
        {dial ? <DialBlock t={t} /> : null}
        <TileTagsBlock t={t} />
        {!t.revealed && t.terrain !== 'barrier' ? <p className="muted small" style={{ margin: 0 }}>{tr('tile.overview.fog')}</p> : null}
        {t.terrain === 'barrier' ? <p className="muted small" style={{ margin: 0 }}>{tr('tile.overview.barrier')}</p> : null}
        <details className="tile-more">
          <summary>{tr('tile.overview.title')}</summary>
          <Status t={t} />
          {district ? <DistrictLink id={district.id} /> : null}
          {t.owned && t.terrain !== 'hq' && shows(view, 'counter') ? <AbandonBlock t={t} /> : null}
        </details>
      </div>
    </section>
  );
}

function Status({ t }: { t: TileView }) {
  const { view, now } = useCtx();
  // [label, value, the label's glossary card]
  const items: [string, React.ReactNode, string?][] = [];
  // A fixed map's tiles carry their own level (档), not a ring.
  if (view.bounds) {
    if (t.terrain !== 'hq' && t.terrain !== 'barrier') items.push([tr('tile.status.level'), tr('tile.status.level_value', { n: t.ring })]);
  } else items.push([tr('tile.status.ring'), tr('tile.status.ring_value', { n: t.ring })]);
  // 旧址 and 邻格联动 are in the tags-and-reactions block (`TileTagsBlock`), not here.
  if (t.revealed && t.terrain !== 'barrier') {
    items.push([tr('tile.status.warden'), <span className={t.alert ? 'bad' : ''}>{t.warden} / 100{t.owned ? '' : tr('tile.status.warden_claimable')}</span>, 'word.warden']);
  }
  if (t.revealed && !t.owned && t.terrain !== 'barrier' && t.terrain !== 'hq' && t.danger_pct !== 100)
    items.push([tr('tile.status.danger'), <span className={t.danger_pct > 100 ? 'bad' : 'good'}>{tr('tile.status.danger_value', { n: t.danger_pct })}</span>]);
  if (t.revealed && t.natives) items.push([tr('tile.status.natives'), tr('tile.status.natives_value', { n: t.natives })]);
  if (t.owned && t.workers) items.push([tr('tile.status.workers'), `${t.workers[0]} / ${t.workers[1]}`]);
  if (t.frozen) items.push([tr('tile.status.frozen'), t.frozen]);
  if (t.rift) items.push([tr('tile.status.rift'), tr('tile.status.rift_value', { name: t.rift.name, resident: t.rift.resident, n: t.rift.residents })]);
  if (t.next_surge !== undefined)
    items.push([tr('tile.status.next_surge'), tr('tile.status.next_surge_value', { in: fmtIn(t.next_surge - now), from: view.tiles[t.surge_source ?? 0]?.label }), 'word.surge']);
  if (t.squads.length) items.push([tr('tile.status.squads'), t.squads.map((id) => view.squads.find((s) => s.id === id)?.name).join(tr('tile.status.squads_sep'))]);
  return (
    <dl className="kv">
      {items.map(([k, v, term]) => (
        <FragmentKV key={k} k={term ? <Term id={term}>{k}</Term> : k} v={v} />
      ))}
    </dl>
  );
}

/** The selected tile's tags in brief, for the bar under the map: its tags once each (the foes'
 *  put-on-the-squad ones left out) and how many reaction rows are in force on it. */
export function TileTagsBrief({ tile }: { tile: number }) {
  const g = useGlossary();
  const info = g.tiles.find((x) => x.tile === tile);
  if (!info) return null;
  const tags = [...new Set(info.tags.filter((x) => x.from !== 'foe_gives').map((x) => x.tag))];
  if (!tags.length && !info.active.length) return null;
  return (
    <span className="row tile-brief" style={{ gap: 3 }}>
      {tags.map((x) => (
        <TagChip key={x} tag={x} />
      ))}
      {info.active.length ? <span className="tiny good">{tr('tile.tags.active_n', { n: info.active.length })}</span> : null}
    </span>
  );
}

const FROM_KEY = {
  building: 'tile.tags.from.building',
  plot: 'tile.tags.from.plot',
  foe: 'tile.tags.from.foe',
  foe_gives: 'tile.tags.from.foe_gives',
  weather: 'tile.tags.from.weather',
} as const;

/** This tile's tags (the building's, the plot's old use, the foes' seen here, the weather's), the
 *  rows of the reaction table in force on it now (同格, 相邻, 叠到门槛: with whom, and what), and the
 *  reactions its tags can still take part in. From the glossary (`client/links.rs`); the plot's
 *  old use and the building's 邻格联动 live here only. No gain worked out for an empty plot. */
function TileTagsBlock({ t }: { t: TileView }) {
  const { game } = useCtx();
  const g = useGlossary();
  const info = g.tiles.find((x) => x.tile === t.i);
  const rows = reactionRows(g);
  // A plot that used to be homes carries no tag; its old use is still worth a line.
  const housing = t.former === 'housing' ? formerText(game, t.former) : '';
  if (!info && !housing) return null;
  const froms = (['building', 'plot', 'foe', 'weather', 'foe_gives'] as const)
    .map((from) => ({ from, tags: info?.tags.filter((x) => x.from === from) ?? [] }))
    .filter((x) => x.tags.length);
  return (
    <Section title={tr('tile.tags.title')} icon="trait-resonance" tone="rift" hint={info?.active.length ? tr('tile.tags.active_n', { n: info.active.length }) : undefined}>
      <div className="stack" style={{ gap: 6 }}>
        {froms.map(({ from, tags }) => (
          <div key={from} className="row wrap small" style={{ gap: 4 }}>
            <span className="muted">{tr(FROM_KEY[from])}</span>
            {tags.map((x, k) => (
              <span key={k} className="row" style={{ gap: 2 }}>
                <TagChip tag={x.tag} />
                <span className="tiny faint">{x.by}</span>
              </span>
            ))}
          </div>
        ))}
        {housing ? <div className="small muted">{housing}</div> : null}
        {info?.active.length ? (
          <div className="stack" style={{ gap: 2 }}>
            <div className="tiny muted">{tr('tile.tags.active')}</div>
            {info.active.map((r, k) => (
              <div key={k} className="small tile-rx">
                <Term id={r.term}>
                  <b>{r.name}</b>
                </Term>{' '}
                <span className="muted">{r.with}</span>{' '}
                <span className="good">→ {r.effects.join(tr('term.sep'))}</span>
              </div>
            ))}
          </div>
        ) : null}
        {info?.can.length ? (
          <div className="row wrap small" style={{ gap: 4 }}>
            <span className="tiny muted">{tr('tile.tags.can')}</span>
            {info.can.map((id) => {
              const r = rows.get(id);
              return (
                <Term key={id} id={`reaction.${id}`}>
                  <span className={'chip' + (r?.known ? '' : ' faint')}>{r?.name ?? id}</span>
                </Term>
              );
            })}
          </div>
        ) : null}
        {(!t.usage || t.usage === 'none' || t.usage === 'housing') && info?.tags.some((x) => x.from === 'plot') ? <div className="tiny faint">{tr('tile.tags.empty_hint')}</div> : null}
      </div>
    </Section>
  );
}

function FragmentKV({ k, v }: { k: React.ReactNode; v: React.ReactNode }) {
  return (
    <>
      <dt>{k}</dt>
      <dd>{v}</dd>
    </>
  );
}

/** Confirm block with a dry-run preview: the engine says what changes before the player commits. */
function Confirm({ cmd, label, danger, okText, onDone }: { cmd: Command; label: string; danger?: boolean; okText?: string; onDone?: () => void }) {
  const { game, run } = useCtx();
  const [dry, setDry] = useState<DryRun | null>(null);
  return (
    <div className="stack">
      {dry ? <DryRunView dry={dry} /> : null}
      <div className="row wrap">
        {!dry ? (
          <button className="btn small" onClick={() => setDry(game.dryRun(cmd))}>
            <Icon id="tide" size={14} /> {tr('tile.confirm.preview')}
          </button>
        ) : null}
        <button
          className={'btn ' + (danger ? 'danger' : 'primary')}
          disabled={dry !== null && !dry.ok}
          onClick={() => {
            if (run(cmd, okText)) onDone?.();
          }}
        >
          {label}
        </button>
      </div>
    </div>
  );
}

function ClaimBlock({ t }: { t: TileView }) {
  const { game, view } = useCtx();
  const dry = useMemo(() => game.dryRun({ cmd: 'claim', tile: t.i }), [game, t.i, view.revision]); // eslint-disable-line react-hooks/exhaustive-deps
  // The claim line says whether the tile holds once claimed, and who holds it if nobody stationed would.
  const line = view.pending.find((p) => p.kind === 'claim' && p.tile === t.i);
  const guard = line?.op !== undefined ? view.operatives.find((o) => o.id === line.op) : undefined;
  return (
    <div className="card striped good">
      <Section title={t.terrain === 'rift' ? tr('tile.claim.title_rift') : tr('tile.claim.title')} icon="check" tone="good" hint={tr('tile.claim.hint')}>
        <div className="row wrap" style={{ gap: 8 }}>
          {guard && <ClaimButton tile={t.i} ok={dry.ok} guard={guard.id} label={tr('tile.claim.button_guard', { name: guard.name })} />}
          <ClaimButton tile={t.i} ok={dry.ok} label={tr('tile.claim.button')} plain={!!guard} />
          {(t.enclave_price ?? view.claim_price) ? (
            <span className="row small" style={{ gap: 6 }}>
              <span className="muted">{tr(t.enclave_price ? 'tile.claim.price_enclave' : 'tile.claim.price')}</span>
              <Cost cost={(t.enclave_price ?? view.claim_price)!} have={view.resources} />
            </span>
          ) : null}
        </div>
        {line && <p className="small muted" style={{ margin: '6px 0 0' }}>{line.text}</p>}
        <details className="tile-more">
          <summary>{tr('tile.confirm.preview')}</summary>
          <DryRunView dry={dry} />
        </details>
      </Section>
    </div>
  );
}

function ClaimButton({ tile, ok, guard, label, plain }: { tile: number; ok: boolean; guard?: number; label: string; plain?: boolean }) {
  const { run, view, selectTile } = useCtx();
  const cmd = guard === undefined ? { cmd: 'claim' as const, tile } : { cmd: 'claim' as const, tile, garrison: guard };
  return (
    // Once claimed there is nothing left to do here until building opens: put the actions away
    // so the flip on the map is what the eye lands on.
    <button className={plain ? 'btn' : 'btn primary'} disabled={!ok} onClick={() => run(cmd, tr('tile.claim.done')) && !view.facilities && selectTile(null)}>
      {label}
    </button>
  );
}

function AlertBlock({ t }: { t: TileView }) {
  const { game, open } = useCtx();
  const report = useMemo(() => game.previewSurge(t.i, undefined), [game, t.i]);
  return (
    <div className="card striped bad">
      <Section title={<Term id="word.alert">{tr('tile.alert.title')}</Term>} icon="alert" tone="bad" hint={tr('tile.alert.hint')}>
        <p className="small muted" style={{ margin: 0 }}>
          {tr('tile.alert.body', { n: game.balance.warden_counter_restore, clinic: game.balance.warden_counter_restore_clinic })}
        </p>
        {report ? (
          <div className="row small" style={{ margin: '8px 0' }}>
            <span className={report.outcome === 'victory' ? 'good' : 'bad'}>
              {report.outcome === 'victory' ? tr('tile.alert.preview_win') : tr('tile.alert.preview_lose', { wave: report.lost_wave ?? 1 })}
            </span>
            <button
              className="btn small ghost"
              onClick={() => open({ kind: 'report', title: tr('tile.alert.report_title', { tile: t.label }), load: () => game.previewSurge(t.i, undefined) })}
            >
              {tr('tile.alert.replay')}
            </button>
          </div>
        ) : null}
        <Confirm cmd={{ cmd: 'counter', tile: t.i }} label={tr('tile.alert.counter')} okText={tr('tile.alert.counter_done')} />
      </Section>
    </div>
  );
}

function DefenseBlock({ t }: { t: TileView }) {
  const { game, view, run, open, now } = useCtx();
  const [opts, setOpts] = useState<GarrisonOption[] | null>(null);
  const current = t.garrison !== undefined ? view.operatives.find((o) => o.id === t.garrison) : undefined;
  const tide = view.tide.filter((e) => e.tile === t.i);
  const load = () => setOpts(game.garrisonOptions(t.i));
  return (
    <Section title={tr('tile.defense.title')} icon="garrison" tone="hazard" hint={current ? tr('tile.defense.held_by', { name: current.name }) : tr('tile.defense.none')}>
      {tide.length ? (
        <div className="row wrap small" style={{ gap: 6, marginBottom: 8 }}>
          <span className="muted">
            {fastPace(view) && view.pace
              ? tr('tile.defense.tide_min', { m: Math.round(view.pace.tide_horizon / 60), s: Math.max(0, tide[0]!.t - now) })
              : tr('tile.defense.tide', { h: game.balance.tide_horizon / 3600 })}
          </span>
          {tide.map((e, k) => (
            // A surge on a tile already on alert is skipped (no wave is fought), so it has no lost wave.
            <span key={k} className={'chip ' + (e.skipped ? '' : e.held ? 'good' : 'bad')} style={e.skipped ? { color: 'var(--ink-3)' } : undefined}>
              <Icon id="wave" size={12} />
              {e.skipped ? tr('panels.tide.skipped') : e.held ? tr('tile.defense.tide_held') : tr('tile.defense.tide_lost', { wave: e.lost_wave ?? '?' })}
            </span>
          ))}
        </div>
      ) : null}
      {!opts ? (
        <button className="btn" onClick={load}>
          <Icon id="garrison" size={16} /> {tr('tile.defense.pick')}
        </button>
      ) : (
        <div className="list">
          {opts.map((o) => (
            <div className="list-item" key={String(o.op)}>
              <span className="op-avatar"><Icon id={o.icon} size={32} /></span>
              <div className="grow">
                <div className="row" style={{ gap: 6 }}>
                  <b>{o.name}</b>
                  {o.current ? <span className="chip">{tr('tile.defense.current')}</span> : null}
                  {o.busy ? <span className="faint tiny">{o.busy}</span> : null}
                </div>
                <div className={'small ' + (o.held ? 'good' : 'bad')}>
                  {o.held
                    ? tr('tile.defense.option_held', { hp: o.hp_left_pct, rounds: o.rounds })
                    : tr('tile.defense.option_lost', { wave: o.lost_wave!, total: o.total_waves })}
                  {o.warden_gain ? <span className="muted">{tr('tile.defense.grounding', { n: o.warden_gain })}</span> : null}
                </div>
              </div>
              <button
                className="btn small ghost"
                onClick={() =>
                  open({ kind: 'report', title: tr('tile.defense.report_title', { tile: t.label, name: o.name }), load: () => game.previewSurge(t.i, o.op) })
                }
              >
                {tr('tile.defense.replay')}
              </button>
              {!o.current ? (
                <button
                  className="btn small"
                  onClick={() => {
                    const cmd: Command = o.op === null ? { cmd: 'garrison', op: t.garrison!, tile: null } : { cmd: 'garrison', op: o.op, tile: t.i };
                    if (run(cmd, o.op === null ? tr('tile.defense.withdrawn') : tr('tile.defense.posted', { name: o.name, tile: t.label }))) load();
                  }}
                >
                  {o.op === null ? tr('tile.defense.withdraw') : tr('tile.defense.post')}
                </button>
              ) : null}
            </div>
          ))}
        </div>
      )}
    </Section>
  );
}

/** 重划: hand this tile of ours to a district next door (the engine says which moves it allows). */
function ZoneBlock({ t }: { t: TileView }) {
  const { view, game, run } = useCtx();
  const { w } = board();
  const [x, y] = xy(t.i);
  const next = [
    x > 0 ? t.i - 1 : -1,
    x < w - 1 ? t.i + 1 : -1,
    y > 0 ? t.i - w : -1,
    t.i + w,
  ]
    .map((i) => view.tiles[i])
    .filter((n): n is TileView => !!n && n.owned && n.district !== undefined && n.district !== t.district);
  const options = [...new Set(next.map((n) => n.district!))]
    .map((id) => view.districts.find((d) => d.id === id))
    .filter((d): d is NonNullable<typeof d> => !!d && game.dryRun({ cmd: 'zone', tile: t.i, district: d.id }).ok);
  if (!options.length) return null;
  return (
    <div className="row wrap" style={{ gap: 8 }}>
      <span className="small muted">{tr('tile.zone.label')}</span>
      {options.map((d) => (
        <button key={d.id} className="btn small" title={tr('tile.zone.hint')} onClick={() => run({ cmd: 'zone', tile: t.i, district: d.id }, tr('tile.zone.done', { tile: t.label, name: d.name }))}>
          {tr('tile.zone.to', { name: d.name })}
        </button>
      ))}
    </div>
  );
}

function BuildBlock({ t }: { t: TileView }) {
  const { view, game, run, setPlacing, toMap, selectTile } = useCtx();
  const [pick, setPick] = useState<string | null>(null);
  const [dry, setDry] = useState<DryRun | null>(null);
  const current = t.usage;
  const facilities = view.facilities ?? [];
  const options = facilities.filter((f) => f.visible);
  const hiddenCount = facilities.length - options.length;
  const choose = (id: string | null) => {
    setPick(id ?? 'housing');
    setDry(game.dryRun({ cmd: 'build', tile: t.i, facility: id }));
  };
  const usageName =
    current === 'housing' ? tr('tile.build.housing') : current === 'none' ? tr('tile.build.empty') : facilities.find((f) => f.id === current)?.name ?? current;
  return (
    <Section title={tr('tile.build.title')} icon="housing" tone="good" hint={tr('tile.build.now', { name: usageName })}>
      {/* What the building here carries and reads (带/读), as on every other card. */}
      {current !== 'housing' && current !== 'none' ? (
        <div style={{ marginBottom: 8 }}>
          <CarryIO id={'facility.' + current} />
        </div>
      ) : null}
      {/* 建筑升级: the next level, its price, or what the district still has to reach. */}
      {t.upgrade && !t.alert ? (
        <div className="row wrap" style={{ gap: 8, marginBottom: 8 }}>
          <span className="chip">{tr('tile.upgrade.level', { level: t.upgrade.level, max: t.upgrade.max })}</span>
          {t.upgrade.pct ? <span className="small good">{tr('tile.upgrade.bonus', { pct: t.upgrade.pct })}</span> : null}
          {t.upgrade.cost ? (
            t.upgrade.needs_tier !== undefined ? (
              <span className="small muted">{tr('tile.upgrade.needs', { tier: t.upgrade.needs_tier })}</span>
            ) : (
              <button className="btn small" disabled={!t.upgrade.affordable} onClick={() => run({ cmd: 'upgrade_building', tile: t.i }, tr('tile.upgrade.done'))} title={tr('tile.upgrade.hint', { pct: t.upgrade.next_pct })}>
                <span className="row" style={{ gap: 6 }}>
                  {tr('tile.upgrade.button', { pct: t.upgrade.next_pct })}
                  <Cost cost={t.upgrade.cost} have={view.resources} />
                </span>
              </button>
            )
          ) : (
            <span className="small muted">{tr('tile.upgrade.maxed')}</span>
          )}
        </div>
      ) : null}
      <div className="list">
        {current !== 'housing' ? (
          <button className={'list-item' + (pick === 'housing' ? ' selected' : '')} onClick={() => choose(null)}>
            <Icon id="housing" size={20} />
            <div className="grow">
              <b>{tr('tile.build.revert')}</b>
              <div className="small muted">{tr('tile.build.revert_desc', { n: game.balance.housing_capacity })}</div>
            </div>
          </button>
        ) : null}
        {options
          .filter((f) => f.id !== current)
          .map((f) => (
            <button key={f.id} className={'list-item' + (pick === f.id ? ' selected' : '')} onClick={() => choose(f.id)}>
              <Icon id={f.icon} size={20} />
              <div className="grow">
                <div className="row" style={{ gap: 6 }}>
                  <b>{f.name}</b>
                  {f.jobs ? <span className="faint tiny">{tr('tile.build.jobs', { n: f.jobs })}</span> : null}
                  {f.power ? <span className="faint tiny">{tr('tile.build.power', { n: f.power })}</span> : null}
                </div>
                <div className="small muted">{f.desc}</div>
                <CarryIO id={'facility.' + f.id} />
              </div>
              <Cost cost={f.cost} have={view.resources} />
            </button>
          ))}
      </div>
      {hiddenCount > 0 ? <div className="faint tiny">{tr('tile.build.hidden', { n: hiddenCount })}</div> : null}
      {/* 重摆: a facility here can go into the depot; one from the depot can come onto homes. Free. */}
      {current !== 'housing' && current !== 'none' && !t.alert && shows(view, 'layout') ? (
        <div className="row wrap" style={{ gap: 8, marginTop: 8 }}>
          <button onClick={() => { setPlacing(`@${t.i}`); selectTile(null); toMap(); }}>{tr('tile.layout.move')}</button>
          <button onClick={() => run({ cmd: 'store_building', tile: t.i }, tr('tile.layout.stored'))}>{tr('tile.layout.store')}</button>
          <button
            className={t.pinned ? 'btn primary' : undefined}
            title={tr('tile.layout.pin_hint')}
            onClick={() => run({ cmd: 'pin_building', tile: t.i, on: !t.pinned }, tr(t.pinned ? 'tile.layout.unpinned' : 'tile.layout.pinned'))}
          >
            {tr(t.pinned ? 'tile.layout.unpin' : 'tile.layout.pin')}
          </button>
          <span className="small muted">{tr('tile.layout.store_hint')}</span>
        </div>
      ) : null}
      {current === 'housing' && !t.alert && view.depot?.length && shows(view, 'layout') ? (
        <div className="row wrap" style={{ gap: 8, marginTop: 8 }}>
          <span className="small muted">{tr('tile.layout.depot')}</span>
          {[...new Set(view.depot)].map((id) => (
            <button key={id} onClick={() => run({ cmd: 'place_building', tile: t.i, facility: id }, tr('tile.layout.placed'))}>
              {tr('tile.layout.place', { name: facilities.find((f) => f.id === id)?.name ?? id })}
            </button>
          ))}
        </div>
      ) : null}
      {pick && dry ? (
        <div className="card flat" style={{ marginTop: 8 }}>
          <DryRunView dry={dry} />
          <div className="row" style={{ marginTop: 8 }}>
            <button
              className="btn primary"
              disabled={!dry.ok}
              onClick={() => {
                if (run({ cmd: 'build', tile: t.i, facility: pick === 'housing' ? null : pick }, tr('tile.build.done'))) {
                  setPick(null);
                  setDry(null);
                }
              }}
            >
              {tr('tile.build.confirm')}
            </button>
            <button className="btn ghost" onClick={() => setPick(null)}>
              {tr('tile.build.cancel')}
            </button>
          </div>
        </div>
      ) : null}
    </Section>
  );
}

function DialBlock({ t }: { t: TileView }) {
  const { game, run } = useCtx();
  const r = t.rift!;
  const dials: Dial[] = ['mine', 'balance', 'seal'];
  const [dry, setDry] = useState<{ d: Dial; r: DryRun } | null>(null);
  return (
    <Section title={tr('tile.dial.title')} icon={`dial-${r.dial}`} tone="elec" hint={tr('tile.dial.talent', { pct: r.talent_pct })}>
      <p className="small muted" style={{ margin: '0 0 8px' }}>
        {tr('tile.dial.help')}
      </p>
      <div className="seg">
        {dials.map((d) => (
          <button key={d} aria-pressed={r.dial === d} onClick={() => (r.dial === d ? null : setDry({ d, r: game.dryRun({ cmd: 'set_dial', tile: t.i, dial: d }) }))}>
            {DIAL_NAMES[d]}
          </button>
        ))}
      </div>
      {dry ? (
        <div className="card flat" style={{ marginTop: 8 }}>
          <DryRunView dry={dry.r} />
          <div className="row" style={{ marginTop: 8 }}>
            <button
              className="btn primary"
              onClick={() => run({ cmd: 'set_dial', tile: t.i, dial: dry.d }, tr('tile.dial.done', { dial: DIAL_NAMES[dry.d] })) && setDry(null)}
            >
              {tr('tile.dial.set', { dial: DIAL_NAMES[dry.d] })}
            </button>
          </div>
        </div>
      ) : null}
    </Section>
  );
}

function EnemyBlock({ t }: { t: TileView }) {
  const { view, setRouteEdit, selectTile, toast, game } = useCtx();
  const routes = shows(view, 'routes');
  const dispatch = shows(view, 'dispatch');
  const adjacent = t.border || view.tiles.some((x) => x.owned && touches(x.i, t.i));
  return (
    <Section title={tr('tile.enemy.title')} icon="wave" tone="rift" hint={tr('tile.enemy.waves', { n: t.enemies.length })}>
      {/* On a fixed map squads walk through a claimable tile without a fight (as the text client
          offers no dispatch there): claim it instead. */}
      {dispatch && adjacent && t.claimable && view.pace ? <p className="small good" style={{ margin: '0 0 8px' }}>{tr('tile.dispatch.claim_first')}</p> : null}
      {dispatch && adjacent && !(t.claimable && view.pace) ? (
        <div className="stack" style={{ gap: 6, marginBottom: 8 }}>
          {view.squads
            .filter((s) => s.members.length)
            .map((s) => (
              <DispatchRow key={s.id} squad={s.id} tile={t} />
            ))}
        </div>
      ) : null}
      <div className="stack" style={{ gap: 4 }}>
        {t.enemies.map((w, k) => (
          <div key={k} className="row wrap small" style={{ gap: 10 }}>
            <span className="faint num">{tr('tile.enemy.wave', { n: k + 1 })}</span>
            {w.map((e, j) => (
              <span key={j} className="row" style={{ gap: 4 }}>
                <Icon id={e.icon} size={16} />
                {e.name}
                <TagIO reads={[]} writes={e.writes} />
              </span>
            ))}
          </div>
        ))}
      </div>
      <p className="tiny faint" style={{ margin: '6px 0' }}>
        {routes ? tr('tile.enemy.help', { n: game.balance.warden_route_win, max: game.balance.warden_max }) : tr('tile.enemy.help_fight', { n: game.balance.warden_route_win, max: game.balance.warden_max })}
      </p>
      {routes ? (
        <div className="row wrap">
          {view.squads
            .filter((s) => s.members.length)
            .map((s) => (
              <button
                key={s.id}
                className="btn small"
                onClick={() => {
                  const next = s.route.includes(t.i) ? s.route : [...s.route, t.i];
                  const p = game.previewSortie(s.id, next, true);
                  if (!p.ok) {
                    toast(p.error ?? tr('tile.enemy.route_blocked'), true);
                    setRouteEdit({ squad: s.id, route: s.route });
                  } else {
                    setRouteEdit({ squad: s.id, route: next });
                  }
                  selectTile(null);
                }}
              >
                <Icon id="route" size={14} /> {tr('tile.enemy.add_route', { name: s.name })}
              </button>
            ))}
        </div>
      ) : null}
    </Section>
  );
}

/** One squad's 出击一趟 to this tile: what the engine's preview says (win, how long, or why it would
 *  turn back), and the button. */
function DispatchRow({ squad, tile }: { squad: number; tile: TileView }) {
  const { view, game, run } = useCtx();
  const s = view.squads.find((x) => x.id === squad)!;
  // view.revision changes with every state change, so the preview follows HP and stock.
  const p = useMemo(() => game.previewSortie(squad, [tile.i], false), [game, squad, tile.i, view.revision, view.time]); // eslint-disable-line react-hooks/exhaustive-deps
  const busy = !!s.running;
  const wall = p.ok && p.stopped !== undefined;
  const secs = p.seconds ?? p.minutes * 60;
  const say = !p.ok
    ? p.error
    : busy
      ? tr('tile.dispatch.busy', { name: s.name })
      : wall
        ? p.low_hp
          ? tr('tile.dispatch.wall_hp', { outcome: OUTCOME_NAMES[p.outcome ?? 'emergency'] })
          : tr('tile.dispatch.wall', { outcome: OUTCOME_NAMES[p.outcome ?? 'emergency'] })
        : tr('tile.dispatch.preview', { outcome: OUTCOME_NAMES[p.outcome ?? 'victory'], time: fmtIn(secs) });
  const good = p.ok && !wall && p.outcome === 'victory';
  return (
    <div className="dispatch-row">
      <button
        className={'btn' + (good && !busy ? ' primary' : '')}
        disabled={!p.ok || busy}
        onClick={() => {
          // The tile stays selected: the fight plays on it, and its claim shows up here after.
          run({ cmd: 'sortie', squad, anchors: [tile.i], repeat: false }, tr('tile.enemy.dispatched', { name: s.name }));
        }}
      >
        <Icon id="route" size={14} /> {tr('tile.enemy.dispatch', { name: s.name })}
      </button>
      <span className={'small ' + (good ? 'good' : p.ok && !busy ? 'warn' : 'muted')}>{say}</span>
    </div>
  );
}

function DistrictLink({ id }: { id: number }) {
  const { view, open } = useCtx();
  const d = view.districts.find((x) => x.id === id)!;
  return (
    <button className="list-item card flat" onClick={() => open({ kind: 'district', district: id })}>
      <Icon id="trust" size={20} />
      <div className="grow">
        <b>{d.name}</b>
        <div className="small muted">
          {tr('tile.district.stats', { owned: d.owned, total: d.total, trust: d.trust, target: d.trust_target, pop: d.population })}
          {d.contiguous ? tr('tile.district.contiguous') : ''}
        </div>
      </div>
      <Icon id="chevron-right" size={16} />
    </button>
  );
}

function AbandonBlock({ t }: { t: TileView }) {
  const [show, setShow] = useState(false);
  if (!show)
    return (
      <div>
        <button className="btn small ghost faint" onClick={() => setShow(true)}>
          {tr('tile.abandon.open')}
        </button>
      </div>
    );
  return (
    <div className="card flat bad">
      <Section title={tr('tile.abandon.title')} icon="warn" tone="bad">
        <Confirm cmd={{ cmd: 'abandon', tile: t.i }} label={tr('tile.abandon.confirm')} danger okText={tr('tile.abandon.done')} />
      </Section>
    </div>
  );
}
