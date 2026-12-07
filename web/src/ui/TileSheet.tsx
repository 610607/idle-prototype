import { useMemo, useState, type ReactNode } from 'react';
import { t as tr, tn } from '../i18n';
import { Icon } from '../icons';
import { board, xy } from '../board';
import { resWith } from '../resources';
import type { Command, DefendRowView, Dial, DryRun, GarrisonOption, MusterView, TileView, View } from '../types';
import { Cost, DIAL_NAMES, DryRunView, fastPace, fmtIn, Section, shows, softDisabled, TagIO, useCtx } from './common';
import {
  cardRef,
  CarryIO,
  DefendGives,
  DefendLine,
  DiagnosisLine,
  districtRef,
  opRef,
  PassById,
  ReactionChip,
  RefChip,
  resRef,
  rxRef,
  Said,
  squadRef,
  TagChip,
  tagRef,
  Term,
  TileLink,
  useGlossary,
} from './Term';
import { reactionRows } from './Floats';
import { sortieLine, sortieTarget, startPlan } from './Plan';
import { heldTiles } from './Lens';
import { PRIMARY, usePrimary } from './primary';
import { KitPicker, PotionPicker, useKit, usePotions } from './Skirmish';
import { Button, Card, Chip, ListRow } from './kit';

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

export function TilePanel({ tile, onClose }: { tile: number; onClose: () => void }) {
  const { view } = useCtx();
  const g = useGlossary();
  const t = view.tiles[tile]!;
  const district = t.district !== undefined ? view.districts.find((d) => d.id === t.district) : undefined;
  const icon = t.terrain === 'hq' ? 'tile-hq' : t.terrain === 'rift' ? 'tile-rift' : t.terrain === 'barrier' ? 'tile-barrier' : t.revealed ? 'tile-city' : 'fog';
  const defense = t.border && shows(view, 'garrison');
  const build = t.owned && t.terrain === 'city' && !!view.facilities;
  const dial = t.owned && t.terrain === 'rift' && !!t.rift && shows(view, 'dial');
  const claim = t.claimable && shows(view, 'claim');
  const enemies = !t.owned && t.revealed && t.enemies.length > 0;
  return (
    <section className="tile-panel" aria-label={t.ref.name}>
      <div className="tile-panel-head">
        <Icon id={icon} size={32} />
        <div className="grow" style={{ minWidth: 0 }}>
          <h3 className="ellipsis">
            <TileLink r={t.ref} tile={t.i} /> · {t.special ? SPECIAL_NAMES[t.special] : TERRAIN_NAMES[t.terrain]}
          </h3>
          <div className="row wrap tiny muted" style={{ gap: 4 }}>
            {district ? <RefChip r={t.district_ref ?? districtRef(view, district.id)} /> : null}
            {t.revealed && t.terrain !== 'barrier' && t.terrain !== 'hq' ? <span>{tr('tile.panel.warden', { n: t.warden })}</span> : null}
          </div>
        </div>
        <Button variant="ghost" small onClick={onClose} aria-label={tr('tile.panel.close')} title={tr('tile.panel.close')}>
          <Icon id="close" size={16} />
        </Button>
      </div>
      <div className="tile-panel-body">
        {claim ? <ClaimBlock t={t} /> : null}
        {t.alert && shows(view, 'counter') ? <AlertBlock t={t} /> : null}
        {enemies ? <EnemyBlock t={t} /> : null}
        {t.kept_for != null ? <KeptBlock t={t} /> : null}
        {t.given_marks?.length ? <MarksBlock t={t} /> : null}
        {build ? <BuildBlock t={t} /> : null}
        <UnitBlock tile={t.i} />
        {t.owned && t.district !== undefined && !t.alert && shows(view, 'district') ? <ZoneBlock t={t} /> : null}
        {defense ? (
          <DefenseBlock t={t} />
        ) : t.surge_direction || (t.border && t.owned && !t.alert) ? (
          <Section title={tr('tile.defense.title')} icon="garrison" tone="hazard">
            <MusterLine t={t} />
          </Section>
        ) : null}
        {dial ? <DialBlock t={t} /> : null}
        {t.matters?.length ? <MattersBlock t={t} /> : null}
        <TileTagsBlock t={t} />
        {!t.revealed && t.terrain !== 'barrier' ? (
          <p className="muted small" style={{ margin: 0 }}>
            {tn('tile.overview.fog', { watchtower: <RefChip r={cardRef(g, 'facility.watchtower', view)} /> })}
          </p>
        ) : null}
        {t.terrain === 'barrier' ? (
          <p className="muted small" style={{ margin: 0 }}>
            {tn('tile.overview.barrier', { special: <RefChip r={cardRef(g, 'special.courier', view)} /> })}
          </p>
        ) : null}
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

/** 范围光环: the plot marks given this tile from around, each with the building that gives it. */
function MarksBlock({ t }: { t: TileView }) {
  return (
    <Section title={tr('tile.marks.title')} icon="garrison">
      <div className="stack" style={{ gap: 4 }}>
        {t.given_marks!.map((m, k) => (
          <div key={k} className="row wrap small" style={{ gap: 4 }}>
            <Chip>{m.name}</Chip>
            <span className="tiny faint">{tn('tile.marks.from', { by: m.from ? <RefChip r={m.from} /> : '', tile: <TileLink r={m.from_tile_ref} tile={m.from_tile} /> })}</span>
            {m.rows?.length ? (
              <span className="small">
                <DefendLine rows={m.rows} label={tr('tile.marks.surge')} />
              </span>
            ) : null}
          </div>
        ))}
      </div>
    </Section>
  );
}

/** 原位留着: the building of this tile marches with a squad; nothing else goes here meanwhile. */
function KeptBlock({ t }: { t: TileView }) {
  const { view } = useCtx();
  const u = view.units?.find((x) => x.id === t.kept_for);
  const s = u?.squad != null ? view.squads.find((x) => x.id === u.squad) : undefined;
  return (
    <Section title={tr('tile.unit.kept_title')} icon="route">
      <p className="small" style={{ margin: 0 }}>
        {tr('tile.unit.kept', { name: u?.ref?.name ?? u?.name ?? '', squad: s?.ref.name ?? '' })}
      </p>
    </Section>
  );
}

/** 装备槽 of the building on this tile when it can fight and has one: what it carries, what the
 *  store could put on it, and whether it can march with a squad (the team page puts it in). */
function UnitBlock({ tile }: { tile: number }) {
  const { view, run } = useCtx();
  const u = view.units?.find((x) => x.tile === tile && x.squad == null);
  if (!u || !view.inventory) return null;
  const items = [...new Map(view.inventory.map((x) => [x.id, x])).values()];
  return (
    <Section title={tr('tile.unit.title', { name: u.ref?.name ?? u.name })} icon="equip">
      <div className="col" style={{ gap: 6 }}>
        <div className="row wrap small" style={{ gap: 6 }}>
          <span>{u.item_ref ? tr('tile.unit.carries', { item: u.item_ref.name }) : tr('tile.unit.empty')}</span>
          <span className={'chip' + (u.marches ? ' good' : '')}>{tr(u.marches ? 'tile.unit.marches' : 'tile.unit.stays')}</span>
        </div>
        {u.item ? (
          <Button small onClick={() => run({ cmd: 'equip', op: u.id, item: null }, tr('tile.unit.removed', { name: u.ref?.name ?? u.name }))}>
            {tr('tile.unit.remove')}
          </Button>
        ) : (
          <div className="row wrap" style={{ gap: 4 }}>
            {items.map((it) => (
              <button key={it.id} className="btn small" title={it.desc} onClick={() => run({ cmd: 'equip', op: u.id, item: it.id }, tr('tile.unit.fitted', { name: u.ref?.name ?? u.name, item: it.ref.name }))}>
                <Icon id={it.ref.icon ?? ''} size={16} />
                {it.ref.name}
              </button>
            ))}
            {!items.length ? <span className="tiny faint">{tr('tile.unit.none')}</span> : null}
          </div>
        )}
        {u.marches ? <span className="tiny faint">{tr('tile.unit.hint')}</span> : null}
      </div>
    </Section>
  );
}

function MattersBlock({ t }: { t: TileView }) {
  const matters = t.matters ?? [];
  const first = matters[0];
  if (!first) return null;
  const tone = first.level === 'urgent' ? 'bad' : first.level === 'warn' ? 'hazard' : 'good';
  return (
    <Section title={tr('board.matter.title')} icon={first.icon} tone={tone} hint={matters.length > 1 ? tr('board.matter.count', { n: matters.length }) : undefined}>
      <div className="stack small" style={{ gap: 4 }}>
        {matters.map((m, k) => (
          <div key={`${m.kind}:${k}`} className="row wrap" style={{ gap: 6 }}>
            <span className={'chip ' + (m.level === 'urgent' ? 'bad' : m.level === 'warn' ? 'warn' : 'good')}>
              <Icon id={m.icon} size={14} />
              {m.name}
            </span>
            <span className="grow" style={{ minWidth: '10em' }}>
              <Said text={m.text} segs={m.text_segs} />
            </span>
          </div>
        ))}
      </div>
    </Section>
  );
}

function Status({ t }: { t: TileView }) {
  const { view, now } = useCtx();
  const g = useGlossary();
  const items: [string, ReactNode, string?][] = [];
  if (view.bounds) {
    if (t.terrain !== 'hq' && t.terrain !== 'barrier') items.push([tr('tile.status.level'), tr('tile.status.level_value', { n: t.ring })]);
  } else items.push([tr('tile.status.ring'), tr('tile.status.ring_value', { n: t.ring })]);
  if (t.revealed && t.terrain !== 'barrier') {
    items.push([tr('tile.status.warden'), <span className={t.alert ? 'bad' : ''}>{t.warden} / 100{t.owned ? '' : tr('tile.status.warden_claimable')}</span>, 'word.warden']);
  }
  if (t.revealed && !t.owned && t.terrain !== 'barrier' && t.terrain !== 'hq' && t.danger_pct !== 100)
    items.push([tr('tile.status.danger'), <span className={t.danger_pct > 100 ? 'bad' : 'good'}>{tr('tile.status.danger_value', { n: t.danger_pct })}</span>]);
  if (t.revealed && t.natives) items.push([tr('tile.status.natives'), tr('tile.status.natives_value', { n: t.natives })]);
  if (t.owned && t.workers) items.push([tr('tile.status.workers'), `${t.workers[0]} / ${t.workers[1]}`]);
  if (t.frozen) {
    const fr = cardRef(g, `facility.${t.frozen}`, view);
    items.push([tr('tile.status.frozen'), fr ? <RefChip r={fr} /> : <Said text={t.frozen} />]);
  }
  if (t.rift) {
    const rr = t.rift.ref ?? cardRef(g, `rift.${t.rift.kind}`, view);
    items.push([
      tr('tile.status.rift'),
      tn('tile.status.rift_value', {
        name: rr ? <RefChip r={rr} /> : t.rift.ref.name,
        resident: <Said text={t.rift.resident} />,
        n: t.rift.residents,
      }),
    ]);
  }
  // 预报里这一格有真打的一场就读那一场；预报里没有这一格（超出预报的时长，或来潮还没解锁）时按排期算。
  const forecast = view.tide.filter((e) => e.tile === t.i);
  const attack = forecast.find((e) => !e.skipped);
  if (attack)
    items.push([
      tr('tile.status.next_surge'),
      tn('tile.status.next_surge_value', { in: fmtIn(attack.t - now), from: <TileLink r={attack.source_ref} tile={attack.source} /> }),
      'word.surge',
    ]);
  else if (t.next_surge !== undefined && !forecast.length)
    items.push([
      tr('tile.status.next_surge'),
      tn('tile.status.next_surge_value', { in: fmtIn(t.next_surge - now), from: <TileLink tile={t.surge_source ?? 0} /> }),
      'word.surge',
    ]);
  if (t.squads.length)
    items.push([
      tr('tile.status.squads'),
      t.squads.map((id, k) => (
        <span key={id}>
          {k > 0 ? tr('tile.status.squads_sep') : null}
          <RefChip r={squadRef(view, id)} />
        </span>
      )),
    ]);
  return (
    <dl className="kv">
      {items.map(([k, v, term]) => (
        <FragmentKV key={k} k={term ? <Term id={term}>{k}</Term> : k} v={v} />
      ))}
    </dl>
  );
}

export function TileTagsBrief({ tile }: { tile: number }) {
  const g = useGlossary();
  const info = g.tiles.find((x) => x.tile === tile);
  if (!info) return null;
  const tags = [...new Set(info.tags.filter((x) => x.from !== 'foe_gives').map((x) => x.tag))];
  if (!tags.length && !info.active.length) return null;
  return (
    <span className="row tile-brief">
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

function TileTagsBlock({ t }: { t: TileView }) {
  const g = useGlossary();
  const info = g.tiles.find((x) => x.tile === t.i);
  const rows = reactionRows(g);
  const housing = t.former_housing ? tr('tile.former.housing') : '';
  if (!info && !housing) return null;
  const froms = (['building', 'plot', 'foe', 'weather', 'foe_gives'] as const)
    .map((from) => ({ from, tags: info?.tags.filter((x) => x.from === from) ?? [] }))
    .filter((x) => x.tags.length);
  return (
    <Section title={tr('tile.tags.title')} icon="trait-resonance" tone="rift" hint={info?.active.length ? tr('tile.tags.active_n', { n: info.active.length }) : undefined}>
      <div className="stack" style={{ gap: 6 }}>
        {froms.map(({ from, tags }) => (
          <div key={from} className="row wrap small">
            <span className="muted">{tr(FROM_KEY[from])}</span>
            {tags.map((x, k) => (
              <span key={k} className="row">
                <TagChip tag={x.tag} />
                <span className="tiny faint">
                  <Said text={x.by} />
                </span>
              </span>
            ))}
          </div>
        ))}
        {housing ? <div className="small muted">{housing}</div> : null}
        {info?.active.length ? (
          <div className="stack" style={{ gap: 2 }}>
            <div className="tiny muted">{tr('tile.tags.active')}</div>
            {info.active.map((r, k) => (
              <div key={k} className="row wrap small tile-rx">
                <ReactionChip term={r.term} name={r.name} />
                {r.tile !== undefined ? <TileLink tile={r.tile} /> : null}
                <span className="tiny muted">
                  <Said text={r.with} />
                </span>
              </div>
            ))}
          </div>
        ) : null}
        {info?.pass?.length ? (
          <div className="row wrap small">
            <Term id="at.pass">
              <span className="tiny muted">{tr('tile.tags.pass')}</span>
            </Term>
            {info.pass.map((r) => (
              <PassById key={r.id} term={r.term} name={r.name} />
            ))}
          </div>
        ) : null}
        {info?.defend?.length ? <DefendHere t={t} rows={info.defend} /> : null}
        {info?.can.length ? (
          <div className="row wrap small">
            <span className="tiny muted">{tr('tile.tags.can')}</span>
            {info.can.map((id) => {
              const r = rows.get(id);
              return <ReactionChip key={id} term={`reaction.${id}`} name={r?.name ?? id} known={!!r?.known} />;
            })}
          </div>
        ) : null}
        {!t.usage_ref && info?.tags.some((x) => x.from === 'plot') ? <div className="tiny faint">{tr('tile.tags.empty_hint')}</div> : null}
      </div>
    </Section>
  );
}

export function borderReach(view: View, i: number): number[] {
  const { w } = board();
  const [x, y] = xy(i);
  return [i, y > 0 ? i - w : -1, x < w - 1 ? i + 1 : -1, i + w, x > 0 ? i - 1 : -1].filter((j) => {
    const n = view.tiles[j];
    return !!n && n.owned && n.border;
  });
}

function DefendHere({ t, rows }: { t: TileView; rows: { id: string; term: string; name: string }[] }) {
  const { view, game } = useCtx();
  const g = useGlossary();
  const opt = view.facilities?.find((f) => f.id === t.usage_ref?.id);
  const full: DefendRowView[] = rows.map((r) => {
    const known = opt?.defend?.find((d) => d.id === r.id);
    if (known) return known;
    const tags = g.terms.find((x) => x.id === r.term)?.row?.tags ?? [];
    const tag = tags.find((x) => game.content.tags.find((d) => d.id === x)?.family === 'origin') ?? tags[0] ?? '';
    return { id: r.id, ref: rxRef(g, r.term, { name: r.name, known: true }), tag, tag_ref: tagRef(game, g, tag), effects: [] };
  });
  const held = heldTiles(t);
  return (
    <div className="row wrap small defend-here">
      <DefendLine rows={full} label={tr('tile.tags.defend')} />
      {held.length ? (
        <span className="row wrap">
          <span className="tiny muted">{tr('tile.tags.defend_held')}</span>
          {held.map((i) => (
            <TileLink key={i} tile={i} />
          ))}
        </span>
      ) : (
        <span className="tiny faint">{tr('tile.tags.defend_idle')}</span>
      )}
    </div>
  );
}

function FragmentKV({ k, v }: { k: ReactNode; v: ReactNode }) {
  return (
    <>
      <dt>{k}</dt>
      <dd>{v}</dd>
    </>
  );
}

function Confirm({ cmd, label, danger, okText, onDone, rank }: { cmd: Command; label: string; danger?: boolean; okText?: string; onDone?: () => void; rank?: number }) {
  const { game, run } = useCtx();
  const [dry, setDry] = useState<DryRun | null>(null);
  const go = () => {
    if (run(cmd, okText)) onDone?.();
  };
  const shown = usePrimary(rank !== undefined ? { label, run: go, disabled: dry !== null && !dry.ok, why: dry && !dry.ok ? dry.error : undefined } : null, rank ?? 0);
  if (shown)
    return dry ? (
      <DryRunView dry={dry} />
    ) : (
      <div className="row wrap">
        <Button small onClick={() => setDry(game.dryRun(cmd))}>
          <Icon id="tide" size={14} /> {tr('tile.confirm.preview')}
        </Button>
      </div>
    );
  return (
    <div className="stack">
      {dry ? <DryRunView dry={dry} /> : null}
      <div className="row wrap">
        {!dry ? (
          <Button small onClick={() => setDry(game.dryRun(cmd))}>
            <Icon id="tide" size={14} /> {tr('tile.confirm.preview')}
          </Button>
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
  const dry = useMemo(() => game.dryRun({ cmd: 'claim', tile: t.i }), [game, t.i, view]);
  const line = view.pending.find((p) => p.kind === 'claim' && p.tile === t.i);
  const guard = line?.op !== undefined ? view.operatives.find((o) => o.id === line.op) : undefined;
  const claim = useClaim(t.i, guard?.id);
  const shown = usePrimary({ label: guard ? tr('tile.claim.button_guard', { name: guard.ref.name }) : tr('tile.claim.button'), run: claim, disabled: !dry.ok, why: dry.error, shortfall: dry.shortfall }, PRIMARY.claim);
  return (
    <Card striped tone="good">
      <Section title={t.terrain === 'rift' ? tr('tile.claim.title_rift') : tr('tile.claim.title')} icon="check" tone="good" hint={tr('tile.claim.hint')}>
        <div className="row wrap" style={{ gap: 8 }}>
          {guard && !shown && <ClaimButton tile={t.i} ok={dry.ok} guard={guard.id} label={tn('tile.claim.button_guard', { name: <RefChip r={opRef(view, guard.id)} /> })} />}
          {guard || !shown ? <ClaimButton tile={t.i} ok={dry.ok} label={tr('tile.claim.button')} plain={!!guard} /> : null}
          {(t.enclave_price ?? view.claim_price) ? (
            <span className="row small" style={{ gap: 6 }}>
              <span className="muted">{tr(t.enclave_price ? 'tile.claim.price_enclave' : 'tile.claim.price')}</span>
              <Cost cost={(t.enclave_price ?? view.claim_price)!} have={view.resources} />
            </span>
          ) : null}
        </div>
        {line ? (
          <p className="small muted" style={{ margin: '6px 0 0' }}>
            <Said text={line.text} segs={line.text_segs} />
          </p>
        ) : null}
        <details className="tile-more">
          <summary>{tr('tile.confirm.preview')}</summary>
          <DryRunView dry={dry} />
        </details>
      </Section>
    </Card>
  );
}

function useClaim(tile: number, guard?: number): () => void {
  const { run, view, selectTile } = useCtx();
  const cmd = guard === undefined ? { cmd: 'claim' as const, tile } : { cmd: 'claim' as const, tile, garrison: guard };
  return () => {
    if (run(cmd, tr('tile.claim.done')) && !view.facilities) selectTile(null);
  };
}

function ClaimButton({ tile, ok, guard, label, plain }: { tile: number; ok: boolean; guard?: number; label: ReactNode; plain?: boolean }) {
  const claim = useClaim(tile, guard);
  return (
    <button className={plain ? 'btn' : 'btn primary'} disabled={!ok} onClick={claim}>
      {label}
    </button>
  );
}

function AlertBlock({ t }: { t: TileView }) {
  const { game, view, open } = useCtx();
  const g = useGlossary();
  const report = useMemo(() => game.previewSurge(t.i, undefined), [game, t.i]);
  return (
    <Card striped tone="bad">
      <Section title={<Term id="word.alert">{tr('tile.alert.title')}</Term>} icon="alert" tone="bad" hint={tr('tile.alert.hint')}>
        <p className="small muted" style={{ margin: 0 }}>
          {tn('tile.alert.body', {
            n: game.balance.warden_counter_restore,
            clinic_fac: <RefChip r={cardRef(g, 'facility.clinic', view)} />,
            clinic: game.balance.warden_counter_restore_clinic,
          })}
        </p>
        {report ? (
          <div className="row small" style={{ margin: '8px 0' }}>
            <span className={report.outcome === 'victory' ? 'good' : 'bad'}>
              {report.outcome === 'victory' ? tr('tile.alert.preview_win') : tr('tile.alert.preview_lose', { wave: report.lost_wave ?? 1 })}
            </span>
            <button
              className="btn small ghost"
              onClick={() => open({ kind: 'report', title: tr('tile.alert.report_title', { tile: t.ref.name }), load: () => game.previewSurge(t.i, undefined) })}
            >
              {tr('tile.alert.replay')}
            </button>
          </div>
        ) : null}
        <Confirm cmd={{ cmd: 'counter', tile: t.i }} label={tr('tile.alert.counter')} okText={tr('tile.alert.counter_done')} rank={PRIMARY.counter} />
      </Section>
    </Card>
  );
}

function DefenseBlock({ t }: { t: TileView }) {
  const { game, view, run, open, now } = useCtx();
  const g = useGlossary();
  const [opts, setOpts] = useState<GarrisonOption[] | null>(null);
  const current = t.garrison !== undefined ? view.operatives.find((o) => o.id === t.garrison) : undefined;
  const tide = view.tide.filter((e) => e.tile === t.i);
  const load = () => setOpts(game.garrisonOptions(t.i));
  return (
    <Section
      title={tr('tile.defense.title')}
      icon="garrison"
      tone="hazard"
      hint={current ? tn('tile.defense.held_by', { name: <RefChip r={t.garrison_ref ?? opRef(view, current.id)} /> }) : tr('tile.defense.none')}
    >
      {tide.length ? (
        <div className="row wrap small" style={{ gap: 6, marginBottom: 8 }}>
          <span className="muted">
            {fastPace(view) && view.pace
              ? tr('tile.defense.tide_min', { m: Math.round(view.pace.tide_horizon / 60), s: Math.max(0, tide[0]!.t - now) })
              : tr('tile.defense.tide', { h: game.balance.tide_horizon / 3600 })}
          </span>
          {tide.map((e, k) => (
            <span key={k} className={'chip ' + (e.skipped ? '' : e.held ? 'good' : 'bad')} style={e.skipped ? { color: 'var(--ink-3)' } : undefined}>
              <Icon id="wave" size={12} />
              {e.skipped ? tr('panels.tide.skipped') : e.held ? tr('tile.defense.tide_held') : tr('tile.defense.tide_lost', { wave: e.lost_wave ?? '?' })}
            </span>
          ))}
        </div>
      ) : null}
      <MusterLine t={t} />
      {!opts ? (
        <Button onClick={load}>
          <Icon id="garrison" size={16} /> {tr('tile.defense.pick')}
        </Button>
      ) : (
        <div className="list">
          {opts.map((o) => {
            const or = o.op_ref;
            const name = o.op === null ? tr('tile.defense.militia') : or?.name ?? '';
            return (
              <ListRow key={String(o.op)}>
                <span className="op-avatar">
                  <Icon id={o.op === null ? 'militia' : or?.icon ?? ''} size={32} />
                </span>
                <div className="grow">
                  <div className="row wrap" style={{ gap: 6 }}>
                    {or ? <RefChip r={or} /> : <b>{name}</b>}
                    {o.current ? <Chip>{tr('tile.defense.current')}</Chip> : null}
                    {o.busy ? (
                      <span className="faint tiny">
                        <Said text={o.busy} segs={o.busy_segs} />
                      </span>
                    ) : null}
                  </div>
                  <div className={'small ' + (o.held ? 'good' : 'bad')}>
                    {o.held
                      ? tr('tile.defense.option_held', { hp: o.hp_left_pct, rounds: o.rounds })
                      : tr('tile.defense.option_lost', { wave: o.lost_wave!, total: o.total_waves })}
                    {o.warden_gain ? (
                      <span className="muted">
                        {tn('tile.defense.grounding', { fac: <RefChip r={cardRef(g, 'facility.grounding_grid', view)} />, n: o.warden_gain })}
                      </span>
                    ) : null}
                  </div>
                </div>
                <button
                  className="btn small ghost"
                  onClick={() => open({ kind: 'report', title: tr('tile.defense.report_title', { tile: t.ref.name, name }), load: () => game.previewSurge(t.i, o.op) })}
                >
                  {tr('tile.defense.replay')}
                </button>
                {!o.current && !o.away ? (
                  <button
                    className="btn small"
                    onClick={() => {
                      const cmd: Command = o.op === null ? { cmd: 'garrison', op: t.garrison!, tile: null } : { cmd: 'garrison', op: o.op, tile: t.i };
                      if (run(cmd, o.op === null ? tr('tile.defense.withdrawn') : tr('tile.defense.posted', { name, tile: t.ref.name }))) load();
                    }}
                  >
                    {o.op === null ? tr('tile.defense.withdraw') : tr('tile.defense.post')}
                  </button>
                ) : null}
              </ListRow>
            );
          })}
        </div>
      )}
    </Section>
  );
}

const MUSTER_GROUPS = [
  { key: 'defenders', title: 'defend.to.defenders', pick: (m: MusterView) => m.row.gives?.to === 'defenders' },
  { key: 'foes', title: 'defend.to.foes', pick: (m: MusterView) => m.row.gives?.to === 'foes' },
  { key: 'other', title: 'defend.to.other', pick: (m: MusterView) => !m.row.gives },
] as const;

function MusterLine({ t }: { t: TileView }) {
  const { view } = useCtx();
  const g = useGlossary();
  // 预报里这一格有真打的一场：写从哪边入场，名单是那一场开战时的；没有就按现在的局面（告急的格子没有）。
  const direction = t.surge_direction;
  const attack = direction ? view.tide.find((e) => e.tile === t.i && !e.skipped) : undefined;
  if (!attack && (!t.owned || t.alert)) return null;
  const muster = t.muster ?? [];
  return (
    <div className="muster" style={{ marginBottom: 8 }}>
      {direction && attack ? (
        <div className="row surge-entry small">
          <span className="muted">{tr('tile.defense.entry')}</span>
          <span>{tr(`tile.defense.entry.${direction}`)}</span>
          <TileLink r={attack.source_ref} tile={attack.source} />
        </div>
      ) : null}
      <Term id="at.defend">
        <span className="small muted">{tr('tile.defense.muster')}</span>
      </Term>
      {muster.length ? (
        MUSTER_GROUPS.map((gr) => {
          const items = muster.filter(gr.pick);
          if (!items.length) return null;
          return (
            <div key={gr.key} className="muster-group">
              <span className="tiny muted muster-head">{tr(gr.title)}</span>
              <span className="muster-items">
                {items.map((m, k) => (
                  <span key={k} className="row muster-item">
                    <TileLink r={m.tile_ref} tile={m.tile} />
                    <RefChip r={m.facility_ref ?? cardRef(g, `facility.${m.facility}`, view)} />
                    <DefendGives row={m.row} bare />
                  </span>
                ))}
              </span>
            </div>
          );
        })
      ) : (
        <div className="small faint">{tr(attack ? 'tile.defense.muster_none' : 'tile.defense.muster_none_now')}</div>
      )}
    </div>
  );
}

function ZoneBlock({ t }: { t: TileView }) {
  const { view, game, run } = useCtx();
  const { w } = board();
  const [x, y] = xy(t.i);
  const next = [x > 0 ? t.i - 1 : -1, x < w - 1 ? t.i + 1 : -1, y > 0 ? t.i - w : -1, t.i + w]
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
        <button key={d.id} className="btn small" title={tr('tile.zone.hint')} onClick={() => run({ cmd: 'zone', tile: t.i, district: d.id }, tr('tile.zone.done', { tile: t.ref.name, name: d.ref.name }))}>
          {tr('tile.zone.to', { name: d.ref.name })}
        </button>
      ))}
    </div>
  );
}

function BuildBlock({ t }: { t: TileView }) {
  const { view, game, run, setPlacing, toMap, selectTile } = useCtx();
  const g = useGlossary();
  const [pick, setPick] = useState<string | null>(null);
  const current = t.usage_ref?.id ?? t.usage_state;
  const facilities = view.facilities ?? [];
  const options = facilities.filter((f) => f.visible);
  const hiddenCount = facilities.length - options.length;
  const reach = borderReach(view, t.i);
  const dry = useMemo(() => pick ? game.dryRun({ cmd: 'build', tile: t.i, facility: pick === 'housing' ? null : pick }) : null, [game, pick, t.i, view]);
  const usageName = t.usage_state === 'housing' ? tr('tile.build.housing') : tr('tile.build.empty');
  const curFacRef = t.usage_ref;
  const build = () => {
    if (pick && run({ cmd: 'build', tile: t.i, facility: pick === 'housing' ? null : pick }, tr('tile.build.done'))) {
      setPick(null);
    }
  };
  const buildShown = usePrimary(pick && dry ? { label: tr('tile.build.confirm'), run: build, disabled: !dry.ok, why: dry.error, shortfall: dry.shortfall } : null, PRIMARY.pick);
  const up = t.upgrade && !t.alert && t.upgrade.cost && t.upgrade.needs_tier === undefined ? t.upgrade : null;
  const upgrade = () => run({ cmd: 'upgrade_building', tile: t.i }, tr('tile.upgrade.done'));
  const upDry = up && !up.affordable ? game.dryRun({ cmd: 'upgrade_building', tile: t.i }) : null;
  const upShown = usePrimary(up ? { label: tr('tile.upgrade.button', { pct: up.next_pct }), run: upgrade, disabled: !up.affordable, why: upDry?.error, shortfall: upDry?.shortfall } : null, PRIMARY.upgrade);
  return (
    <Section
      title={tr('tile.build.title')}
      icon="housing"
      tone="good"
      hint={curFacRef ? tn('tile.build.now', { name: <RefChip r={curFacRef} /> }) : tr('tile.build.now', { name: usageName })}
    >
      {curFacRef ? (
        <div style={{ marginBottom: 8 }}>
          <CarryIO id={curFacRef.term} />
        </div>
      ) : null}
      {t.upgrade && !t.alert ? (
        <div className="row wrap" style={{ gap: 8, marginBottom: 8 }}>
          <Chip>{tr('tile.upgrade.level', { level: t.upgrade.level, max: t.upgrade.max })}</Chip>
          {t.upgrade.pct ? <span className="small good">{tr('tile.upgrade.bonus', { pct: t.upgrade.pct })}</span> : null}
          {t.upgrade.cost ? (
            t.upgrade.needs_tier !== undefined ? (
              <span className="small muted">{tr('tile.upgrade.needs', { tier: t.upgrade.needs_tier })}</span>
            ) : upShown ? (
              <span className="row small" style={{ gap: 6 }} title={tr('tile.upgrade.hint', { pct: t.upgrade.next_pct })}>
                <Cost cost={t.upgrade.cost} have={view.resources} />
              </span>
            ) : (
              <Button small {...softDisabled(!t.upgrade.affordable, upgrade)} title={tr('tile.upgrade.hint', { pct: t.upgrade.next_pct })}>
                <span className="row" style={{ gap: 6 }}>
                  {tr('tile.upgrade.button', { pct: t.upgrade.next_pct })}
                  <Cost cost={t.upgrade.cost} have={view.resources} />
                </span>
              </Button>
            )
          ) : (
            <span className="small muted">{tr('tile.upgrade.maxed')}</span>
          )}
        </div>
      ) : null}
      {reach.length && options.some((f) => f.defend?.length) ? (
        <div className="row wrap small" style={{ gap: 4, marginBottom: 6 }}>
          <Term id="at.defend">
            <span className="tiny muted">{tr('tile.build.defend_reach')}</span>
          </Term>
          {reach.map((i) => (
            <TileLink key={i} tile={i} />
          ))}
        </div>
      ) : null}
      <div className="list">
        {current !== 'housing' ? (
          <button className={'list-item' + (pick === 'housing' ? ' selected' : '')} onClick={() => setPick('housing')}>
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
            <button key={f.id} className={'list-item' + (pick === f.id ? ' selected' : '')} onClick={() => setPick(f.id)}>
              <Icon id={f.ref.icon ?? ''} size={20} />
              <div className="grow build-option-copy">
                <div className="row wrap chip-row">
                  <RefChip r={f.ref ?? cardRef(g, `facility.${f.id}`, view)} />
                  {f.jobs ? <span className="faint tiny">{tr('tile.build.jobs', { n: f.jobs })}</span> : null}
                  {f.power ? <span className="faint tiny">{tr('tile.build.power', { n: f.power })}</span> : null}
                </div>
                <div className="muted build-option-desc">
                  <Said text={f.desc} segs={f.desc_segs} />
                </div>
                <CarryIO id={'facility.' + f.id} />
                {reach.length ? <DefendLine rows={f.defend} label={tr('tile.build.defend')} /> : null}
              </div>
              <Cost cost={f.cost} have={view.resources} />
            </button>
          ))}
      </div>
      {hiddenCount > 0 ? <div className="faint tiny">{tr('tile.build.hidden', { n: hiddenCount })}</div> : null}
      {curFacRef && !t.alert && shows(view, 'layout') ? (
        <div className="row wrap" style={{ gap: 8, marginTop: 8 }}>
          <Button small onClick={() => { setPlacing(`@${t.i}`); selectTile(null); toMap(); }}>{tr('tile.layout.move')}</Button>
          <Button small onClick={() => run({ cmd: 'store_building', tile: t.i }, tr('tile.layout.stored'))}>{tr('tile.layout.store')}</Button>
          <button
            className={t.pinned ? 'btn small primary' : 'btn small'}
            title={tr('tile.layout.pin_hint')}
            onClick={() => run({ cmd: 'pin_building', tile: t.i, on: !t.pinned }, tr(t.pinned ? 'tile.layout.unpinned' : 'tile.layout.pinned'))}
          >
            {tr(t.pinned ? 'tile.layout.unpin' : 'tile.layout.pin')}
          </button>
          <span className="small muted">{tr('tile.layout.store_hint')}</span>
        </div>
      ) : null}
      {current === 'housing' && !t.alert && view.depot_refs?.length && shows(view, 'layout') ? (
        <div className="row wrap" style={{ gap: 8, marginTop: 8 }}>
          <span className="small muted">{tr('tile.layout.depot')}</span>
          {[...new Map(view.depot_refs.map((r) => [r.id, r])).values()].map((r) => {
            return (
              <button key={r.id} className="btn small" onClick={() => run({ cmd: 'place_building', tile: t.i, facility: r.id }, tr('tile.layout.placed'))}>
                {tn('tile.layout.place', { name: <RefChip r={r} /> })}
              </button>
            );
          })}
        </div>
      ) : null}
      {pick && dry ? (
        <Card flat style={{ marginTop: 8 }}>
          <DryRunView dry={dry} />
          <div className="row" style={{ marginTop: 8 }}>
            {buildShown ? null : (
              <Button variant="primary" disabled={!dry.ok} onClick={build}>
                {tr('tile.build.confirm')}
              </Button>
            )}
            <Button variant="ghost" onClick={() => setPick(null)}>
              {tr('tile.build.cancel')}
            </Button>
          </div>
        </Card>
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
        {tn('tile.dial.help', { crystal: <RefChip r={resRef('crystal')} /> })}
      </p>
      <div className="seg">
        {dials.map((d) => (
          <button key={d} aria-pressed={r.dial === d} onClick={() => (r.dial === d ? null : setDry({ d, r: game.dryRun({ cmd: 'set_dial', tile: t.i, dial: d }) }))}>
            {DIAL_NAMES[d]}
          </button>
        ))}
      </div>
      {dry ? (
        <Card flat style={{ marginTop: 8 }}>
          <DryRunView dry={dry.r} />
          <div className="row" style={{ marginTop: 8 }}>
            <button
              className="btn primary"
              onClick={() => run({ cmd: 'set_dial', tile: t.i, dial: dry.d }, tr('tile.dial.done', { dial: DIAL_NAMES[dry.d] })) && setDry(null)}
            >
              {tr('tile.dial.set', { dial: DIAL_NAMES[dry.d] })}
            </button>
          </div>
        </Card>
      ) : null}
    </Section>
  );
}

function EnemyBlock({ t }: { t: TileView }) {
  const { view, game } = useCtx();
  const g = useGlossary();
  const routes = shows(view, 'routes');
  const target = sortieTarget(view, t.i);
  return (
    <Section title={tr('tile.enemy.title')} icon="wave" tone="rift" hint={tr('tile.enemy.waves', { n: t.enemies.length })}>
      {shows(view, 'dispatch') && t.claimable && view.pace ? (
        <p className="small good" style={{ margin: '0 0 8px' }}>
          {tn('tile.dispatch.claim_first', { scrap: <RefChip r={resRef(resWith('currency'))} /> })}
        </p>
      ) : null}
      <SweepRow t={t} />
      {target ? (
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
              <span key={j} className="row wrap" style={{ gap: 4 }}>
                <RefChip r={e.ref ?? cardRef(g, `enemy.${e.id}`, view)} />
                {e.kin ? <RefChip r={e.kin_ref ?? cardRef(g, `kin.${e.kin}`, view)} /> : null}
                <TagIO reads={[]} writes={e.writes} />
              </span>
            ))}
          </div>
        ))}
        {[...new Map(t.enemies.flat().filter((e) => e.rules?.length).map((e) => [e.id, e])).values()].map((e) => (
          <div key={e.id} className="stack small rule-line" style={{ gap: 2 }}>
            <span className="plan-tag">{tn('tile.enemy.rules', { name: <RefChip r={e.ref ?? cardRef(g, `enemy.${e.id}`, view)} /> })}</span>
            {e.rules!.map((r, k) => (
              <span key={k}>
                · <Said text={r} segs={e.rules_segs?.[k]} />
              </span>
            ))}
          </div>
        ))}
      </div>
      <p className="tiny faint" style={{ margin: '6px 0' }}>
        {routes ? tr('tile.enemy.help', { n: game.balance.warden_route_win, max: game.balance.warden_max }) : tr('tile.enemy.help_fight', { n: game.balance.warden_route_win, max: game.balance.warden_max })}
      </p>
    </Section>
  );
}

/** 这一格写了小地图（#288）：派一支在家待命的小队进去逐个击破，全部组打掉这一格就能占。 */
function SweepRow({ t }: { t: TileView }) {
  const { view, run } = useCtx();
  const sw = view.missions?.sweeps?.find((x) => x.tile === t.i);
  const busy = !!view.missions?.on;
  const idle = view.squads.filter((s) => s.members.length && !s.running);
  // 世界地图（#447）：站在这一格上的小队才能进去，别的先走过来。
  const ready = idle.filter((s) => !s.walk && s.at === t.i);
  const away = idle.filter((s) => s.walk || s.at !== t.i);
  const first = sw ? ready[0] : undefined;
  const [potions, setPotions] = usePotions();
  const [kit, setKit] = useKit(potions);
  const go = (name: string) => (sw?.revisit ? tr('tile.place.go', { name, place: sw.name }) : tr('tile.sweep.go', { name }));
  usePrimary(first ? { label: go(first.ref.name), run: () => run({ cmd: 'sweep', squad: first.id, tile: t.i, potions, kit }), disabled: busy } : null, PRIMARY.sweep);
  if (!sw) return null;
  return (
    <div className="stack" style={{ gap: 6, marginBottom: 8 }}>
      <span className="small">{tr(sw.revisit ? 'tile.place.hint' : 'tile.sweep.hint', { place: sw.name, level: sw.level, n: sw.groups })}</span>
      {sw.yields ? (
        <span className="small row wrap" style={{ gap: 4, alignItems: 'center' }}>
          {tr('tile.place.yields')} <Cost cost={sw.yields} />
        </span>
      ) : null}
      <PotionPicker n={potions} setN={setPotions} />
      <KitPicker kit={kit} setKit={setKit} potions={potions} />
      <div className="row wrap" style={{ gap: 6 }}>
        {ready.map((s) => (
          <button key={s.id} className="btn primary" disabled={busy} onClick={() => run({ cmd: 'sweep', squad: s.id, tile: t.i, potions, kit })}>
            <Icon id="route" size={14} /> {go(s.ref.name)}
          </button>
        ))}
        {away.map((s) => (
          <button key={'w' + s.id} className="btn" onClick={() => run({ cmd: 'travel', squad: s.id, tile: t.i })}>
            {tr('tile.travel.go', { name: s.ref.name })}
          </button>
        ))}
        {ready.length || away.length ? null : <span className="small faint">{tr('tile.sweep.nobody')}</span>}
      </div>
    </div>
  );
}

function DispatchRow({ squad, tile }: { squad: number; tile: TileView }) {
  const { view, game, run, setPlan } = useCtx();
  const s = view.squads.find((x) => x.id === squad)!;
  const p = useMemo(() => game.previewSortie(squad, [tile.i], false), [game, squad, tile.i, view.revision, view.time]); // eslint-disable-line react-hooks/exhaustive-deps
  const out = !!s.running;
  const line = sortieLine(p, view);
  const good = line.tone === 'good';
  const shield = p.steps.find((x) => x.tile === tile.i && (x.shield_rounds ?? 0) > 0);
  const go = () => run({ cmd: 'sortie', squad, anchors: [tile.i], repeat: false }, out ? tr('plan.done_queued', { squad: s.ref.name }) : tr('plan.done_once', { squad: s.ref.name }));
  const shown = usePrimary({ label: tr('tile.enemy.dispatch', { name: s.ref.name }), run: go, disabled: !p.ok, why: p.ok ? undefined : line.text }, PRIMARY.sortie);
  return (
    <div className="dispatch-row">
      <div className="row wrap" style={{ gap: 6 }}>
        {shown ? null : (
          <button className={'btn' + (good && !out ? ' primary' : '')} disabled={!p.ok} onClick={go}>
            <Icon id="route" size={14} /> {tr('tile.enemy.dispatch', { name: s.ref.name })}
          </button>
        )}
        <Button onClick={() => startPlan(setPlan, s, tile.i)}>
          {tr('plan.to_here')}
        </Button>
      </div>
      <span className={'small ' + line.tone}>
        {line.node}
        {out && p.ok ? tr('shell.bar.after_trip') : null}
      </span>
      {shield ? (
        <span className="small muted">
          {tn('plan.shield_rounds', { tag: <TagChip tag="shield" />, n: shield.shield_rounds!, of: Math.max(shield.rounds, shield.shield_rounds!) })}
        </span>
      ) : null}
      <DiagnosisLine d={p.diagnosis} />
    </div>
  );
}

function DistrictLink({ id }: { id: number }) {
  const { view, open } = useCtx();
  const d = view.districts.find((x) => x.id === id)!;
  return (
    <button
      className="list-item card flat"
      onClick={() => open({ kind: 'district', district: id })}
    >
      <Icon id="trust" size={20} />
      <div className="grow">
        <RefChip r={d.ref ?? districtRef(view, id)} />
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
        <Button variant="ghost" small className="faint" onClick={() => setShow(true)}>
          {tr('tile.abandon.open')}
        </Button>
      </div>
    );
  return (
    <Card flat tone="bad">
      <Section title={tr('tile.abandon.title')} icon="warn" tone="bad">
        <Confirm cmd={{ cmd: 'abandon', tile: t.i }} label={tr('tile.abandon.confirm')} danger okText={tr('tile.abandon.done')} />
      </Section>
    </Card>
  );
}
