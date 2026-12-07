import { useMemo, useState, type ReactNode } from 'react';
import { t, tn } from '../i18n';
import { Icon } from '../icons';
import { resKeys, resWith } from '../resources';
import type { CharSheet, Cond, DistrictView, DryRun, Gambit, GrowingView, OpView, SkillView, Target, TraitView } from '../types';
import { Bar, Cost, DryRunView, fmtIn, LapsLine, OUTCOME_NAMES, Page, Rarity, Section, shows, softDisabled, SQUAD_HEX, TagIO, useCtx } from './common';
import { HpBar, OpRow, TideRows } from './Panels';
import { RoutineMarks, useRoutine } from './Routine';
import { awayWith, HireButton, lineupNote, lineupOf, PendingLine, RefitUndo, refitSaid, squadSize } from './Team';
import { cardRef, districtRef, opRef, PassedLine, RefChip, resRef, Said, squadRef, TagChip, Term, TileLink, useGlossary } from './Term';
import { canRecall, loopAnchors, loopRoute, startPlan } from './Plan';
import { Portrait } from './Portrait';

function CondNode({ c }: { c: Cond }): ReactNode {
  switch (c.t) {
    case 'always':
      return t('sheets.cond.always');
    case 'self_hp_below':
      return t('sheets.cond.self_hp_below', { pct: c.pct });
    case 'self_hp_above':
      return t('sheets.cond.self_hp_above', { pct: c.pct });
    case 'ally_hp_below':
      return t('sheets.cond.ally_hp_below', { pct: c.pct });
    case 'enemy_has_tag':
      return tn('sheets.cond.enemy_has_tag', { tag: <TagChip tag={c.tag} /> });
    case 'self_has_tag':
      return tn('sheets.cond.self_has_tag', { tag: <TagChip tag={c.tag} /> });
    case 'enemy_tag_at_least':
      return tn('sheets.cond.enemy_tag_at_least', { tag: <TagChip tag={c.tag} />, n: c.n });
    case 'any_tag_at_least':
      return t('sheets.cond.any_tag_at_least', { n: c.n });
    case 'enemy_count_at_least':
      return t('sheets.cond.enemy_count_at_least', { n: c.n });
    case 'wave_at_least':
      return t('sheets.cond.wave_at_least', { n: c.n });
    case 'round_at_least':
      return t('sheets.cond.round_at_least', { n: c.n });
  }
}

const TARGET_NAMES: Record<Target, string> = {
  default: t('sheets.target.default'),
  front_lowest: t('sheets.target.front_lowest'),
  back_first: t('sheets.target.back_first'),
  highest_atk: t('sheets.target.highest_atk'),
  with_tag: t('sheets.target.with_tag'),
  lowest_ally: t('sheets.target.lowest_ally'),
  self: t('sheets.target.self'),
  most_tags: t('sheets.target.most_tags'),
};

type OpTab = 'stats' | 'skills' | 'traits' | 'equip';
let lastOpTab: OpTab = 'stats';

export function OpSheet({ op, onClose, hp }: { op: number; onClose: () => void; hp?: { hp: number; max: number; down: boolean } }) {
  const { view } = useCtx();
  const g = useGlossary();
  const [tab, setTab] = useState<OpTab>(lastOpTab);
  // 出门做任务的人放在一边，不在 operatives 里（小地图上点队员也打开这一页）：那时家里的安排、
  // 治疗、退役都不给，血量用小地图上现在的（`hp`）。
  const home = view.operatives.find((x) => x.id === op);
  const found = home ?? view.away?.find((x) => x.id === op);
  const o = found && hp ? { ...found, health: { ...found.health, hp: hp.hp, max: hp.max, down: hp.down, away: false, heal: undefined, up_in: undefined } } : found;
  if (!o)
    return (
      <Page title={t('sheets.op.title')} onClose={onClose}>
        <p className="muted">{t('sheets.op.missing')}</p>
      </Page>
    );
  const tabs: [OpTab, string, string][] = [
    ['stats', t('team.op.tab.stats'), 'hp'],
    ['skills', shows(view, 'gambits') ? t('team.op.tab.skills') : t('sheets.op.skills'), 'skill'],
    ['traits', t('sheets.op.traits'), 'trait'],
    ...(shows(view, 'equipment') ? [['equip', t('sheets.equip.title'), 'equip'] as [OpTab, string, string]] : []),
  ];
  const cur: OpTab = tabs.some((x) => x[0] === tab) ? tab : 'stats';
  const go = (x: OpTab) => {
    lastOpTab = x;
    setTab(x);
  };
  const origDist = view.districts.find((d) => d.ref.name === o.origin);
  return (
    <Page title={o.ref.name} noCrumbs={!home} selfTerm={o.ref?.term ?? `op.${o.id}`} onClose={onClose}>
      <div className={`op-hero rar-${o.rarity}`}>
        <div className={'op-hero-art' + (o.side === 'otherworld' ? ' otherworld' : '')}>
          <Portrait op={o} size={96} />
          {o.locked ? (
            <span className="op-card-lock">
              <Icon id="lock" size={16} />
            </span>
          ) : null}
        </div>
        <div className="op-hero-info">
          <h2 className="op-hero-name">{o.ref.name}</h2>
          <div className="row wrap" style={{ gap: 6 }}>
            <Rarity r={o.rarity} name={o.rarity_name} />
            <RefChip r={o.class_ref ?? cardRef(g, `class.${o.class}`, view)} />
          </div>
          <div className="row wrap small muted" style={{ gap: 4 }}>
            {origDist ? <RefChip r={districtRef(view, origDist.id)} /> : <span>{o.origin}</span>}
            {home ? (
              <>
                <span>·</span>
                <Said text={o.status} segs={o.status_segs} />
              </>
            ) : null}
            {o.special ? (
              <>
                <span>·</span>
                <RefChip r={o.special_ref ?? cardRef(g, `special.${o.special}`, view)} />
              </>
            ) : null}
          </div>
          <TagIO reads={o.reads} writes={o.writes} />
          <HealBlock o={o} />
        </div>
      </div>
      {home && (shows(view, 'squad') || shows(view, 'garrison')) ? <AssignBlock o={o} /> : null}
      <div className="op-tabs" role="tablist" style={{ gridTemplateColumns: `repeat(${tabs.length}, minmax(0, 1fr))` }}>
        {tabs.map(([id, name, icon]) => (
          <button key={id} role="tab" aria-selected={cur === id} onClick={() => go(id)}>
            <Icon id={icon} size={16} />
            <span>{name}</span>
          </button>
        ))}
      </div>
      <div className="op-tab-body" role="tabpanel" hidden={cur !== 'stats'}>
        <OpStats o={o} />
        {home && shows(view, 'retire') ? <OpDanger o={o} onClose={onClose} /> : null}
      </div>
      <div className="op-tab-body" role="tabpanel" hidden={cur !== 'skills'}>
        <OpSkills o={o} />
        <OpGiven o={o} />
        {shows(view, 'gambits') ? <GambitEditor o={o} /> : null}
      </div>
      <div className="op-tab-body" role="tabpanel" hidden={cur !== 'traits'}>
        <OpTraits o={o} />
        {shows(view, 'collapse') && o.carry_cap > 0 ? <CarryBlock o={o} /> : null}
      </div>
      {shows(view, 'equipment') ? (
        <div className="op-tab-body" role="tabpanel" hidden={cur !== 'equip'}>
          <EquipBlock o={o} />
        </div>
      ) : null}
    </Page>
  );
}

/** 一个角色定义的人物页（#378）：敌人、守军、NPC 和队员同一张，按定义看（属性、特质、技能、
 *  角色标签、阵营、参战条件）。 */
export function CharPage({ def, onClose }: { def: string; onClose: () => void }) {
  const { game } = useCtx();
  const c: CharSheet | null = useMemo(() => game.character(def), [game, def]);
  if (!c)
    return (
      <Page title={t('sheets.char.title')} onClose={onClose}>
        <p className="muted">{t('sheets.char.missing')}</p>
      </Page>
    );
  const kindRef = c.ref ?? undefined;
  return (
    <Page title={c.name} noCrumbs selfTerm={c.ref?.term} onClose={onClose}>
      <div className="op-hero">
        <div className="op-hero-art">
          <Icon id={c.icon} size={96} />
        </div>
        <div className="op-hero-info">
          <h2 className="op-hero-name">{c.name}</h2>
          <div className="row wrap" style={{ gap: 6 }}>
            {kindRef ? <RefChip r={kindRef} /> : null}
            <span className="chip">{t(`sheets.char.kind.${c.kind}`)}</span>
            <span className="chip">{t(c.front ? 'sheets.char.front' : 'sheets.char.back')}</span>
          </div>
          <div className="row wrap small" style={{ gap: 4 }}>
            <span className="muted">{t('sheets.char.faction')}</span>
            {c.faction ? <TagChip tag={c.faction} /> : <span>{t('sheets.char.no_faction')}</span>}
            <span className="muted">·</span>
            <span className="muted">{t('sheets.char.join')}</span>
            <span>{t(`sheets.char.join_${c.join}`)}</span>
          </div>
          {c.labels.filter((x) => x !== c.faction).length ? (
            <div className="row wrap" style={{ gap: 4 }}>
              {c.labels
                .filter((x) => x !== c.faction)
                .map((x) => (
                  <TagChip key={x} tag={x} />
                ))}
            </div>
          ) : null}
          <TagIO reads={c.reads} writes={c.writes} />
        </div>
      </div>
      <OpStats o={{ derived: c, stats: c.stats }} />
      {c.traits.length ? <OpTraits o={c} /> : null}
      <OpSkills o={c} />
      {c.recruit_as ? (
        <div className="row wrap small" style={{ gap: 6 }}>
          {tn('sheets.char.recruit', { class: <RefChip r={c.recruit_as} /> })}
        </div>
      ) : null}
    </Page>
  );
}

function HealBlock({ o }: { o: OpView }) {
  const { view, run } = useCtx();
  const h = o.health;
  const heal = o.assignment.t === 'squad' ? undefined : h.heal;
  const med = resWith('healing');
  const have = view.resources[med] ?? 0;
  return (
    <div style={{ margin: '6px 0' }}>
      <HpBar o={o} />
      {heal ? (
        <div className="row wrap small" style={{ gap: 6, marginTop: 4 }}>
          <span className="muted">{tn('sheets.heal.title', { res: <RefChip r={resRef(med)} n={have} /> })}</span>
          {heal.steps.map((s) => (
            <button
              key={s.hp}
              className="btn small"
              disabled={have <= 0}
              title={s.cost > have ? t('sheets.heal.short', { reach: heal.reach }) : ''}
              onClick={() => run({ cmd: 'heal', op: o.id, hp: s.hp }, t('sheets.heal.done', { name: o.ref.name }))}
            >
              {t('sheets.heal.to', { hp: s.hp, cost: s.cost })}
            </button>
          ))}
        </div>
      ) : null}
    </div>
  );
}

export function OpDetail({ o }: { o: OpView }) {
  const { view } = useCtx();
  const g = useGlossary();
  const origDist = view.districts.find((d) => d.ref.name === o.origin);
  return (
    <>
      <div className="row wrap small muted" style={{ gap: 4 }}>
        {origDist ? <RefChip r={districtRef(view, origDist.id)} /> : <span>{o.origin}</span>}
        <span>·</span>
        <Said text={o.status} segs={o.status_segs} />
        {o.special ? (
          <>
            <span>·</span>
            <RefChip r={o.special_ref ?? cardRef(g, `special.${o.special}`, view)} />
          </>
        ) : null}
      </div>
      <HealBlock o={o} />
      <OpStats o={o} />
      <OpTraits o={o} />
      <OpSkills o={o} />
      <OpGiven o={o} />
    </>
  );
}

/** 人物页的数值、特质、技能三块（队员和别的角色同用，#378）。 */
type StatsOf = { derived: { hp: number; atk: number; def: number; spd: number; ap: number; pp: number }; stats: number[] };

function OpStats({ o }: { o: StatsOf }) {
  const { game } = useCtx();
  const d = o.derived;
  return (
    <>
      <div className="stat-tiles">
        {(
          [
            ['hp', t('sheets.stat.hp'), d.hp],
            ['atk', t('sheets.stat.atk'), d.atk],
            ['def', t('sheets.stat.def'), d.def],
            ['spd', t('sheets.stat.spd'), d.spd],
            ['ap', t('sheets.stat.ap'), d.ap],
            ['pp', t('sheets.stat.pp'), d.pp],
          ] as const
        ).map(([id, k, v]) => (
          <div key={id} className="stat-tile">
            <span className="k">
              <Icon id={id} /> {k}
            </span>
            <span className="num">{v}</span>
          </div>
        ))}
      </div>
      <details>
        <summary className="small muted" style={{ cursor: 'pointer' }}>
          {t('sheets.op.stats')}
        </summary>
        <div className="statgrid" style={{ marginTop: 4 }}>
          {game.content.stats.map(([id, name], k) => (
            <span key={id} className="small">
              {name} <span className="num">{o.stats[k]}</span>
            </span>
          ))}
        </div>
      </details>
    </>
  );
}

function OpTraits({ o }: { o: { traits: TraitView[]; growing?: GrowingView[] } }) {
  const { view } = useCtx();
  const g = useGlossary();
  return (
    <Section title={t('sheets.op.traits')} icon="trait" tone="hazard" hint={t('sheets.op.traits_hint')}>
      <div className="stack" style={{ gap: 6 }}>
        {o.traits.map((tr) => (
          <div key={tr.id} className={'trait' + (tr.exp ? ' exp' : '')}>
            <div className="row wrap" style={{ gap: 6 }}>
              <RefChip r={tr.ref ?? cardRef(g, `trait.${tr.id}`, view)} />
              {tr.exp ? <span className="chip warn">{t('sheets.op.exp')}</span> : null}
              <span className="grow" />
              <TagIO reads={tr.reads} writes={tr.writes} />
            </div>
            <div className="small muted">
              <Said text={tr.desc} segs={tr.desc_segs} />
            </div>
          </div>
        ))}
        {(o.growing ?? []).map((gr) => (
          <div key={gr.id} className="trait" style={{ borderStyle: 'dashed' }}>
            <div className="row wrap small" style={{ gap: 6 }}>
              <Icon id="talent" size={14} />
              <span>{tn('sheets.op.growing', { name: <RefChip r={gr.ref ?? cardRef(g, `trait.${gr.id}`, view)} /> })}</span>
              <span className="grow" />
              <span className="num faint">
                {gr.have}/{gr.need}
              </span>
            </div>
            <div className="tiny faint">
              <Said text={gr.hint} segs={gr.hint_segs} />
            </div>
            <Bar value={gr.have} max={gr.need} tone="warn" />
          </div>
        ))}
      </div>
    </Section>
  );
}

/** 别处给的：生效的标签和被动，各自从哪来（装着的东西、条令、同层的人）。 */
function OpGiven({ o }: { o: OpView }) {
  if (!o.given?.length) return null;
  return (
    <Section title={t('sheets.op.given')} icon="skill" tone="rust">
      <div className="stack" style={{ gap: 6 }}>
        {o.given.map((g, k) => (
          <div key={k} className="row wrap" style={{ gap: 6 }}>
            <span className="small muted">{t(`sheets.op.given_way.${g.way}`)}</span>
            <RefChip r={g.from} />
            {g.tag ? <TagChip tag={g.tag} n={g.n} /> : null}
            {g.cat ? <span className="chip">{g.cat_name ?? g.cat}</span> : null}
            {g.passive ? <span className="chip">{t('sheets.op.given_passive')}</span> : null}
            <span className="grow" />
            {g.passive ? <TagIO reads={g.reads ?? []} writes={g.writes ?? []} /> : null}
          </div>
        ))}
      </div>
    </Section>
  );
}

function OpSkills({ o }: { o: { skills: SkillView[] } }) {
  const { view } = useCtx();
  const g = useGlossary();
  return (
    <Section title={t('sheets.op.skills')} icon="skill" tone="rust">
      <div className="stack" style={{ gap: 6 }}>
        {o.skills.map((s) => (
          <div key={s.id} className="trait">
            <div className="row wrap" style={{ gap: 6 }}>
              <RefChip r={s.ref ?? cardRef(g, `skill.${s.id}`, view)} />
              <span className="chip">{s.passive ? t('sheets.op.skill_passive') : t('sheets.op.skill_active')}</span>
              {s.from && (
                <span className="small muted row" style={{ gap: 4 }}>
                  {t('sheets.op.skill_from')}
                  <RefChip r={s.from} />
                </span>
              )}
              <span className="grow" />
              <TagIO reads={s.reads} writes={s.writes} />
            </div>
            <div className="small muted">
              <Said text={s.desc} segs={s.desc_segs} />
            </div>
          </div>
        ))}
      </div>
    </Section>
  );
}

function AssignBlock({ o }: { o: OpView }) {
  const { game, view, run, open } = useCtx();
  const a = o.assignment;
  return (
    <Section title={t('sheets.assign.title')} icon="squad" tone="elec" hint={<Said text={o.status} segs={o.status_segs} />}>
      <div className="row wrap">
        {shows(view, 'squad') && a.t === 'squad' ? (
          <button className="btn small" onClick={() => open({ kind: 'pick', squad: a.squad, replace: o.id })}>
            <Icon id="roster" size={16} /> {t('team.op.swap')}
          </button>
        ) : null}
        {(shows(view, 'squad') ? view.squads : []).map((s, i) => {
          const base = lineupOf(s);
          const inIt = base.includes(o.id);
          const full = !inIt && base.length >= squadSize(game);
          const away = awayWith(view.squads, o.id, s.id);
          return (
            <button
              key={s.id}
              className={'btn small' + (inIt ? ' selected' : '')}
              disabled={full || !!away}
              title={away ? t('team.pick.away', { squad: away.ref.name }) : undefined}
              style={{ borderColor: SQUAD_HEX[i] }}
              onClick={() =>
                run(
                  { cmd: 'set_squad', squad: s.id, members: inIt ? base.filter((m) => m !== o.id) : [...base, o.id] },
                  lineupNote(s, inIt ? t('sheets.assign.left', { op: o.ref.name, squad: s.ref.name }) : t('sheets.assign.joined', { op: o.ref.name, squad: s.ref.name })),
                )
              }
            >
              {inIt ? t('sheets.assign.leave', { squad: s.ref.name }) : t('sheets.assign.join', { squad: s.ref.name })}
              {full ? t('sheets.assign.full') : ''}
            </button>
          );
        })}
        {!shows(view, 'garrison') ? null : a.t === 'garrison' ? (
          <>
            <span className="row small" style={{ gap: 4 }}>
              {tn('sheets.assign.goto', { tile: <TileLink tile={a.tile} /> })}
            </span>
            <button className="btn small" onClick={() => run({ cmd: 'garrison', op: o.id, tile: null }, t('sheets.assign.unguarded'))}>
              {t('sheets.assign.unguard')}
            </button>
          </>
        ) : (
          <span className="small faint">{t('sheets.assign.garrison_hint')}</span>
        )}
      </div>
    </Section>
  );
}

function EquipBlock({ o }: { o: OpView }) {
  const { view, run: runNow } = useCtx();
  const g = useGlossary();
  // 在外时换装回来后生效（engine `routes::refit`）：提示也照这么说。
  const held = view.squads.flatMap((s) => s.refits ?? []).find((h) => h.host === o.id);
  const run: typeof runNow = (cmd, msg) => runNow(cmd, o.health.away && msg ? t('sheets.equip.later', { what: msg }) : msg);
  return (
    <Section title={t('sheets.equip.title')} icon="equip" tone="rust">
      {held ? (
        <div className="row wrap small squad-pending" style={{ gap: 6, marginBottom: 6 }}>
          <span className="chip warn">{t('team.later.title')}</span>
          <span>{refitSaid(held)}</span>
          <RefitUndo host={o.id} />
        </div>
      ) : null}
      {o.assignment.t === 'fitted' ? (
        <div className="row wrap small" style={{ gap: 6, marginBottom: 6 }}>
          {tn('sheets.equip.riding', { host: <RefChip r={opRef(view, o.assignment.host)} /> })}
        </div>
      ) : null}
      {o.riders?.length
        ? o.riders.map((r) => (
            <div key={r.id} className="trait">
              <div className="row wrap" style={{ gap: 6 }}>
                <span className="small muted">{t('sheets.equip.rider')}</span>
                <RefChip r={r} />
              </div>
              <button className="btn small" style={{ marginTop: 4 }} onClick={() => run({ cmd: 'equip', op: o.id, item: null }, t('sheets.equip.rider_off', { op: r.name }))}>
                {t('sheets.equip.remove')}
              </button>
            </div>
          ))
        : null}
      {o.riders?.length ? null : o.equipment ? (
        <div className="trait">
          <div className="row wrap" style={{ gap: 6 }}>
            <RefChip r={o.equipment.ref ?? cardRef(g, `equip.${o.equipment.id}`, view)} />
            <span className="grow" />
            <TagIO reads={o.equipment.reads} writes={o.equipment.writes} />
          </div>
          <div className="small muted">
            <Said text={o.equipment.desc} segs={o.equipment.desc_segs} />
          </div>
          <button className="btn small" style={{ marginTop: 4 }} onClick={() => run({ cmd: 'equip', op: o.id, item: null }, t('sheets.equip.removed'))}>
            {t('sheets.equip.remove')}
          </button>
        </div>
      ) : (
        <div className="empty">{t('sheets.equip.none')}</div>
      )}
      {o.riders?.length || o.equipment ? null : (
        <FitPicker o={o} run={run} />
      )}
      {view.inventory?.length ? (
        <div className="list" style={{ marginTop: 6 }}>
          {view.inventory.map((it, k) => (
            <div key={k} className="list-item">
              <span className="op-avatar">
                <Icon id={it.ref.icon ?? ''} size={32} />
              </span>
              <div className="grow">
                <RefChip r={it.ref ?? cardRef(g, `equip.${it.id}`, view)} />
                <div className="small muted">
                  <Said text={it.desc} segs={it.desc_segs} />
                </div>
                <TagIO reads={it.reads} writes={it.writes} />
              </div>
              <button className="btn small" onClick={() => run({ cmd: 'equip', op: o.id, item: it.id }, t('sheets.equip.equipped', { item: it.ref.name }))}>
                {t('team.equip.put_on')}
              </button>
            </div>
          ))}
        </div>
      ) : null}
    </Section>
  );
}

/** 装到这个人身上：花名册上能装配、没装在谁身上的人（在外的回来后生效）。 */
function FitPicker({ o, run }: { o: OpView; run: ReturnType<typeof useCtx>['run'] }) {
  const { view } = useCtx();
  // 在外的也列出来：回来后生效（engine `routes::refit`）。
  const can = view.operatives.filter((x) => x.fittable && x.id !== o.id && x.assignment.t !== 'fitted');
  if (!can.length) return null;
  return (
    <div className="list" style={{ marginTop: 6 }}>
      {can.map((x) => (
        <div key={x.id} className="list-item">
          <span className="op-avatar">
            <Icon id={x.ref.icon ?? ''} size={32} />
          </span>
          <div className="grow">
            <RefChip r={opRef(view, x.id)} />
            <div className="small muted">{t('sheets.equip.fit_hint')}</div>
          </div>
          <button className="btn small" onClick={() => run({ cmd: 'fit', host: o.id, op: x.id }, t('sheets.equip.fitted', { op: x.ref.name, host: o.ref.name }))}>
            {t('sheets.equip.fit')}
          </button>
        </div>
      ))}
    </div>
  );
}

function GambitEditor({ o }: { o: OpView }) {
  const { game, view, run } = useCtx();
  const g = useGlossary();
  const [list, setList] = useState<Gambit[]>(o.gambits);
  const dirty = JSON.stringify(list) !== JSON.stringify(o.gambits);
  const skillNode = (id: string) => {
    const r = cardRef(g, `skill.${id}`, view);
    return r ? <RefChip r={r} /> : (game.content.skills.find((s) => s.id === id)?.ref.name ?? id);
  };
  const on = list.filter((gm) => gm.on).length;
  const move = (k: number, d: number) => {
    const j = k + d;
    if (j < 0 || j >= list.length) return;
    const next = [...list];
    [next[k], next[j]] = [next[j]!, next[k]!];
    setList(next);
  };
  return (
    <Section title={t('sheets.gambit.title')} icon="rules" hint={t('sheets.gambit.hint', { on, slots: o.derived.tactic_slots })}>
      <div className="small faint" style={{ marginBottom: 6 }}>
        {t('sheets.gambit.order')}
      </div>
      <div className="stack" style={{ gap: 4 }}>
        {list.map((gm, k) => (
          <div key={k} className={'gambit' + (gm.on ? '' : ' off')}>
            <input
              type="checkbox"
              checked={gm.on}
              onChange={(e) => setList(list.map((x, j) => (j === k ? { ...x, on: e.target.checked } : x)))}
              aria-label={t('sheets.gambit.enable')}
            />
            <span>
              {tn('sheets.gambit.rule', {
                cond: (
                  <b>
                    <CondNode c={gm.if} />
                  </b>
                ),
                and: gm.and
                  ? tn('sheets.gambit.and', {
                      cond: (
                        <b>
                          <CondNode c={gm.and} />
                        </b>
                      ),
                    })
                  : null,
                action:
                  gm.do.t === 'skill'
                    ? tn('sheets.gambit.use_skill', { skill: skillNode(gm.do.skill), target: TARGET_NAMES[gm.target] })
                    : gm.do.t === 'retreat_planned'
                      ? t('sheets.gambit.planned')
                      : t('sheets.gambit.emergency'),
              })}
            </span>
            <span className="row" style={{ gap: 2 }}>
              <button className="btn small ghost" onClick={() => move(k, -1)} aria-label={t('sheets.gambit.up')}>
                ↑
              </button>
              <button className="btn small ghost" onClick={() => move(k, 1)} aria-label={t('sheets.gambit.down')}>
                ↓
              </button>
            </span>
          </div>
        ))}
      </div>
      {dirty ? (
        <div className="row" style={{ marginTop: 6 }}>
          <button className="btn small primary" onClick={() => run({ cmd: 'set_gambits', op: o.id, gambits: list }, t('sheets.gambit.saved'))}>
            {t('sheets.gambit.save')}
          </button>
          <button className="btn small ghost" onClick={() => setList(o.gambits)}>
            {t('sheets.gambit.revert')}
          </button>
        </div>
      ) : null}
    </Section>
  );
}

function CarryBlock({ o }: { o: OpView }) {
  const { view, run } = useCtx();
  const pick = view.org.carry?.op === o.id ? view.org.carry : null;
  const [keep, setKeep] = useState<string[]>(() => pick?.traits ?? o.traits.slice(0, o.carry_cap).map((x) => x.id));
  const full = keep.length >= o.carry_cap;
  const toggle = (id: string) => setKeep((k) => (k.includes(id) ? k.filter((x) => x !== id) : k.length < o.carry_cap ? [...k, id] : k));
  const otherRef = view.org.carry && !pick ? (view.org.carry.op_ref ?? opRef(view, view.org.carry.op)) : undefined;
  return (
    <Section title={t('sheets.carry.title')} icon="collapse" hint={t('sheets.carry.hint', { n: o.carry_cap })}>
      <div className="row wrap" style={{ gap: 6 }}>
        {o.traits.map((tr) => (
          <button key={tr.id} className={'chip' + (keep.includes(tr.id) ? ' good' : '')} aria-pressed={keep.includes(tr.id)} disabled={!keep.includes(tr.id) && full} onClick={() => toggle(tr.id)}>
            {keep.includes(tr.id) ? '✓ ' : ''}
            {tr.ref.name}
          </button>
        ))}
        {o.traits.length === 0 ? <span className="small muted">{t('sheets.carry.no_traits')}</span> : null}
      </div>
      {view.org.carry && !pick ? (
        <div className="small muted">
          {tn('sheets.carry.other', { name: otherRef ? <RefChip r={otherRef} /> : view.org.carry.op_ref.name })}
        </div>
      ) : null}
      <div className="row wrap" style={{ marginTop: 6 }}>
        <button className="btn small" onClick={() => run({ cmd: 'carry', op: o.id, traits: keep }, t('sheets.carry.done', { name: o.ref.name }))}>
          {pick ? t('sheets.carry.update') : t('sheets.carry.pick')}
        </button>
        {pick ? (
          <button className="btn small ghost" onClick={() => run({ cmd: 'carry' }, t('sheets.carry.cleared'))}>
            {t('sheets.carry.clear')}
          </button>
        ) : null}
      </div>
    </Section>
  );
}

function OpDanger({ o, onClose }: { o: OpView; onClose: () => void }) {
  const { run, view } = useCtx();
  const [sure, setSure] = useState(false);
  const away = awayWith(view.squads, o.id);
  return (
    <div className="row wrap">
      {/* 防误退役的“锁定”是操作动词，不是战斗反应 lock_on */}
      <button
        className="btn small"
        data-audit-skip="verb"
        onClick={() => run({ cmd: 'lock', op: o.id, locked: !o.locked }, o.locked ? t('sheets.lock.unlocked') : t('sheets.lock.locked'))}
      >
        <Icon id={o.locked ? 'unlock' : 'lock'} size={14} /> {o.locked ? t('sheets.lock.unlock') : t('sheets.lock.lock')}
      </button>
      {!o.special && !o.locked && away ? (
        <span className="chip warn">
          <Icon id="retire" size={14} /> {tn('sheets.retire.away', { squad: <RefChip r={away.ref ?? squadRef(view, away.id)} /> })}
        </span>
      ) : !o.special && !o.locked ? (
        sure ? (
          <button className="btn small danger" onClick={() => run({ cmd: 'retire', op: o.id }, t('sheets.retire.done', { name: o.ref.name })) && onClose()}>
            {t('sheets.retire.confirm')}
          </button>
        ) : (
          <button className="btn small ghost" onClick={() => setSure(true)}>
            <Icon id="retire" size={14} /> {t('sheets.retire.ask')}
          </button>
        )
      ) : null}
    </div>
  );
}

export function CandidateSheet({ candidate, onClose }: { candidate: number; onClose: () => void }) {
  const { view, run, game } = useCtx();
  const g = useGlossary();
  const c = view.candidates?.find((x) => x.id === candidate);
  const routine = useRoutine();
  const dry = useMemo(() => (c ? game.dryRun({ cmd: 'hire', candidate }) : null), [c, game, candidate]);
  if (!c)
    return (
      <Page title={t('sheets.candidate.title')} onClose={onClose}>
        <p className="muted">{t('sheets.candidate.missing')}</p>
      </Page>
    );
  const curKey = resWith('currency');
  return (
    <Page
      selfTerm={c.ref?.term ?? `candidate.${c.id}`}
      title={
        <span className="row" style={{ gap: 8, flexWrap: 'wrap' }}>
          {c.op.ref.name} <Rarity r={c.op.rarity} name={c.op.rarity_name} />
          <RefChip r={c.op.class_ref ?? cardRef(g, `class.${c.op.class}`, view)} />
          {c.familiar ? <span className="chip tiny warn">{t('panels.candidates.familiar')}</span> : null}
          <RoutineMarks marks={routine?.candidates.find((x) => x.id === candidate)?.marks} />
        </span>
      }
      icon={c.op.ref.icon}
      onClose={onClose}
      extra={<HireButton c={c} small onHired={onClose} />}
      aside={
        <div className="card striped">
          <Section title={t('sheets.candidate.hire_title')} icon="hire" tone="good" hint={<Said text={c.source} />}>
            <DryRunView dry={dry} />
            <div className="row wrap" style={{ marginTop: 10 }}>
              <button className="btn primary" {...softDisabled(!dry?.ok, () => { if (run({ cmd: 'hire', candidate }, t('sheets.candidate.hired', { name: c.op.ref.name }))) onClose(); })}>
                {c.cost ? tn('sheets.candidate.hire_cost', { cost: <Cost cost={{ [curKey]: c.cost }} have={view.resources} /> }) : t('sheets.candidate.hire_free')}
              </button>
              <button className="btn ghost" onClick={() => run({ cmd: 'dismiss', candidate }, t('sheets.candidate.dismissed')) && onClose()}>
                {t('sheets.candidate.dismiss')}
              </button>
            </div>
          </Section>
        </div>
      }
    >
      <OpDetail o={c.op} />
    </Page>
  );
}

export function DistrictSheet({ district, onClose }: { district: number; onClose: () => void }) {
  const { game, view } = useCtx();
  const g = useGlossary();
  const b = game.balance;
  const d = view.districts.find((x) => x.id === district)!;
  const hex = game.content.district_colors[d.color]?.rgb ?? 'var(--hazard)';
  return (
    <Page
      title={
        <span className="row" style={{ gap: 8 }}>
          <i className="lens-swatch" style={{ background: hex }} aria-hidden />
          <span>{d.ref.name}</span>
        </span>
      }
      selfTerm={d.ref?.term ?? `district.${d.id}`}
      icon="trust"
      onClose={onClose}
      aside={
        <>
          <DistrictPaint d={d} />
          {shows(view, 'priority') ? <DistrictPriority d={d} /> : null}
          {d.policy_options ? <DistrictPolicy d={d} /> : null}
          {d.customize ? <DistrictCustomize d={d} /> : null}
          <Section title={t('sheets.district.tiles')} icon="map" hint={`${d.owned}/${d.total}`}>
            <div className="row wrap" style={{ gap: 4 }}>
              {d.tiles.map((i) => (
                <TileLink key={i} tile={i} />
              ))}
            </div>
          </Section>
        </>
      }
    >
      <div className="small muted">
        {t('sheets.district.summary', {
          owned: d.owned,
          total: d.total,
          contiguous: d.contiguous ? t('sheets.district.contiguous', { output: b.contiguity_output_bp / 100, trust: b.contiguity_trust }) : '',
          population: d.population,
          housing: d.housing,
          employed: d.employed,
        })}
        {d.unhoused ? <b className="bad">{t('sheets.district.unhoused', { n: d.unhoused })}</b> : null}
      </div>
      <div className="trait">
        <div className="row wrap small" style={{ gap: 6 }}>
          {tn('sheets.district.flavor', { name: <RefChip r={d.flavor.ref ?? cardRef(g, `trait.${d.flavor.id}`, view)} /> })}
          <span className="faint">{t('sheets.district.flavor_hint')}</span>
        </div>
        <div className="tiny muted">
          <Said text={d.flavor.desc} segs={d.flavor.desc_segs} />
        </div>
      </div>

      <Section title={<Term id="word.trust">{t('sheets.district.trust', { n: d.trust })}</Term>} icon="trust" tone="good" hint={t('sheets.district.trust_hint', { n: d.trust_target })}>
        <Bar value={d.trust} max={100} tone={d.trust >= 60 ? 'good' : d.trust < 35 ? 'bad' : undefined} />
        <div className="stack" style={{ gap: 2, marginTop: 6 }}>
          {d.trust_factors.map(([k, v]) => (
            <div key={k} className="row small">
              <span className="grow">{k}</span>
              <span className={'num ' + (v > 0 ? 'good' : v < 0 ? 'bad' : '')}>{v > 0 ? `+${v}` : v}</span>
            </div>
          ))}
        </div>
        {view.threat ? (
          <div className="small muted" style={{ marginTop: 4 }}>
            {t('sheets.district.militia', { militia: d.militia, volunteers: d.volunteers })}
          </div>
        ) : null}
      </Section>

      {view.pace && d.talent.every((tl) => !tl.rate && !tl.pct) ? null : (
        <Section title={t('sheets.district.talent')} icon="talent" hint={d.training_bp ? t('sheets.district.training', { pct: d.training_bp / 100 }) : undefined}>
          <div className="stack" style={{ gap: 6 }}>
            {d.talent.map((tl) => (
              <div key={tl.prof}>
                <div className="row wrap small" style={{ gap: 6 }}>
                  <RefChip r={tl.ref ?? cardRef(g, `profession.${tl.prof}`, view)} />
                  <span className="faint tiny">
                    {t('sheets.district.jobs', { workers: tl.workers, jobs: tl.jobs })}
                    {tl.instructors ? t('sheets.district.instructors', { n: tl.instructors }) : ''}
                  </span>
                  <span className="grow" />
                  <span className="num tiny">
                    {tl.pct}%{tl.eta_hours !== null ? t('sheets.district.eta', { h: tl.eta_hours }) : ''}
                  </span>
                </div>
                <Bar value={tl.pct} max={100} tone="warn" />
              </div>
            ))}
          </div>
        </Section>
      )}
    </Page>
  );
}

function DistrictPaint({ d }: { d: DistrictView }) {
  const { game, run } = useCtx();
  const colors = game.content.district_colors;
  if (!colors.length) return null;
  const cur = colors[d.color];
  return (
    <Section title={t('sheets.district.paint')} icon="map" hint={cur?.name}>
      <div className="color-picker">
        {colors.map((c, k) => {
          const active = k === d.color;
          return (
            <button
              key={c.id}
              type="button"
              className={'color-swatch' + (active ? ' active' : '')}
              aria-label={c.name}
              aria-pressed={active}
              title={c.name}
              disabled={active}
              onClick={() => run({ cmd: 'paint_district', district: d.id, color: k }, t('sheets.district.painted', { color: c.name }))}
            >
              <i style={{ background: c.rgb }} aria-hidden />
            </button>
          );
        })}
      </div>
    </Section>
  );
}

function DistrictPriority({ d }: { d: DistrictView }) {
  const { view, run } = useCtx();
  const g = useGlossary();
  const [prio, setPrio] = useState<string[]>(d.priority);
  const prioDirty = JSON.stringify(prio) !== JSON.stringify(d.priority);
  return (
    <Section title={t('sheets.priority.title')} icon="priority" hint={t('sheets.priority.hint')}>
      <div className="stack" style={{ gap: 3 }}>
        {prio.map((p, k) => {
          const pr = d.talent.find((tl) => tl.prof === p)?.ref ?? cardRef(g, `profession.${p}`, view);
          return (
            <div key={p} className="row small">
              <span className="num faint">{k + 1}</span>
              <span className="grow">{pr ? <RefChip r={pr} /> : p}</span>
              <button
                className="btn small ghost"
                disabled={k === 0}
                onClick={() => {
                  const n = [...prio];
                  [n[k - 1], n[k]] = [n[k]!, n[k - 1]!];
                  setPrio(n);
                }}
              >
                ↑
              </button>
            </div>
          );
        })}
      </div>
      {prioDirty ? (
        <button className="btn small primary" style={{ marginTop: 6 }} onClick={() => run({ cmd: 'set_priority', district: d.id, priority: prio }, t('sheets.priority.saved'))}>
          {t('sheets.priority.save')}
        </button>
      ) : null}
    </Section>
  );
}

function DistrictPolicy({ d }: { d: DistrictView }) {
  const { game, view, run } = useCtx();
  const g = useGlossary();
  const [dry, setDry] = useState<{ id: string | null; r: DryRun } | null>(null);
  return (
    <Section title={t('sheets.policy.title')} icon="policy" tone="hazard" hint={d.policy_unlocked ? (d.policy ? t('sheets.policy.set') : t('sheets.policy.open')) : (d.policy_options?.find((p) => p.reason)?.reason ?? t('sheets.policy.locked', { n: game.balance.trust_policy }))}>
      <div className="stack" style={{ gap: 6 }}>
        {(d.policy_options ?? []).map((p) => (
          <button
            key={p.id}
            {...softDisabled(!p.available && d.policy !== p.id, () =>
              setDry({ id: d.policy === p.id ? null : p.id, r: game.dryRun({ cmd: 'set_policy', district: d.id, policy: d.policy === p.id ? null : p.id }) }),
            )}
            className={'list-item' + (d.policy === p.id ? ' selected' : '')}
          >
            <div className="grow">
              <div className="row wrap" style={{ gap: 6 }}>
                <RefChip r={p.ref ?? cardRef(g, `policy.${p.id}`, view)} />
                {d.policy === p.id ? <span className="chip good">{t('sheets.policy.active')}</span> : null}
              </div>
              <div className="small muted">
                <Said text={p.desc} />
              </div>
              {!p.available && p.reason ? <div className="tiny faint">{p.reason}</div> : null}
            </div>
          </button>
        ))}
      </div>
      {dry ? (
        <div className="card flat" style={{ marginTop: 6 }}>
          <DryRunView dry={dry.r} />
          <button className="btn small primary" style={{ marginTop: 6 }} disabled={!dry.r.ok} onClick={() => run({ cmd: 'set_policy', district: d.id, policy: dry.id }, t('sheets.policy.saved')) && setDry(null)}>
            {dry.id ? t('sheets.policy.adopt') : t('sheets.policy.cancel')}
          </button>
        </div>
      ) : null}
    </Section>
  );
}

const RARITY_FLOORS: [number | null, string][] = [
  [null, t('sheets.customize.no_floor')],
  [1, 'R'],
  [2, 'SR'],
  [3, 'SSR'],
];

function DistrictCustomize({ d }: { d: DistrictView }) {
  const { game, run, view } = useCtx();
  const g = useGlossary();
  const cz = d.customize!;
  const [prof, setProf] = useState<string | null>(null);
  const [cls, setCls] = useState<string | null>(null);
  const [lock, setLock] = useState<string | null>(null);
  const [rarity, setRarity] = useState<number | null>(null);
  const opt = cz.options.find((o) => o.prof === prof) ?? cz.options.find((o) => o.ok) ?? null;
  const klass = opt?.classes.find((c) => c.id === cls && c.ok) ?? opt?.classes[0] ?? null;
  const cost = cz.base + (klass?.mixed ? cz.class_cost : 0) + (lock ? cz.lock_cost : 0) + (rarity !== null ? cz.rarity_cost[rarity]! : 0);
  const cmd =
    opt && klass
      ? ({ cmd: 'customize', district: d.id, profession: opt.prof, class: klass.mixed ? klass.id : null, lock, rarity } as const)
      : null;
  const key = JSON.stringify(cmd);
  const dry = useMemo(
    () => (cmd && cz.unlocked && opt?.ok ? game.dryRun(cmd) : null),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [key, cz.unlocked, opt?.ok, game, view.revision, view.time],
  );
  const hint = cz.unlocked ? t('sheets.customize.hint', { n: d.population }) : t('sheets.customize.closed');
  return (
    <Section title={t('sheets.customize.title')} icon="candidate" hint={hint}>
      {!cz.unlocked ? (
        <div className="small muted">{tn('sheets.customize.locked_hint', { hint: <Said text={cz.hint} segs={cz.hint_segs} /> })}</div>
      ) : cz.options.length === 0 ? (
        <div className="small muted">{t('sheets.customize.no_workers')}</div>
      ) : (
        <div className="stack" style={{ gap: 8 }}>
          <div className="stack" style={{ gap: 4 }}>
            {cz.options.map((o) => (
              <button
                key={o.prof}
                {...softDisabled(!o.ok, () => {
                  setProf(o.prof);
                  setCls(null);
                  setLock(null);
                })}
                className={'list-item' + (opt?.prof === o.prof ? ' selected' : '')}
              >
                <div className="grow">
                  <div className="row wrap" style={{ gap: 6 }}>
                    <RefChip r={o.prof_ref ?? cardRef(g, `profession.${o.prof}`, view)} />
                    <span className="small muted">{t('sheets.customize.workers', { n: o.workers })}</span>
                  </div>
                  <div className="tiny faint">{o.reason ?? t('sheets.customize.yields', { classes: o.classes.map((c) => c.ref.name).join(' / ') })}</div>
                </div>
              </button>
            ))}
          </div>
          {opt && opt.ok && opt.classes.length > 1 ? (
            <div className="stack" style={{ gap: 4 }}>
              <div className="seg">
                {opt.classes.map((c) => (
                  <button
                    key={c.id}
                    disabled={!c.ok}
                    aria-pressed={klass?.id === c.id}
                    onClick={() => {
                      setCls(c.id);
                      setLock(null);
                    }}
                  >
                    {c.ref.name}
                    {c.mixed ? ` +${cz.class_cost}` : ''}
                  </button>
                ))}
              </div>
              {opt.classes
                .filter((c) => !c.ok && c.reason)
                .map((c) => (
                  <div key={c.id} className="tiny faint">
                    {tn('sheets.customize.class_reason', { name: <RefChip r={c.ref ?? cardRef(g, `class.${c.id}`, view)} />, reason: c.reason ?? '' })}
                  </div>
                ))}
            </div>
          ) : null}
          {opt && opt.ok && klass && klass.traits.length ? (
            <div className="stack" style={{ gap: 4 }}>
              <div className="small">
                {tn('sheets.customize.lock', { cost: <span className="faint">{t('sheets.customize.lock_cost', { n: cz.lock_cost })}</span> })}
              </div>
              <button className={'list-item' + (lock === null ? ' selected' : '')} onClick={() => setLock(null)}>
                <div className="grow small">{t('sheets.customize.any_trait')}</div>
              </button>
              {klass.traits.map((tr) => (
                <button key={tr.id} className={'list-item' + (lock === tr.id ? ' selected' : '')} onClick={() => setLock(tr.id)}>
                  <div className="grow">
                    <RefChip r={tr.ref ?? cardRef(g, `trait.${tr.id}`, view)} />
                    <div className="tiny muted">
                      <Said text={tr.desc} segs={tr.desc_segs} />
                    </div>
                  </div>
                </button>
              ))}
            </div>
          ) : null}
          {opt && opt.ok ? (
            <div className="stack" style={{ gap: 4 }}>
              <div className="small">{t('sheets.customize.floor')}</div>
              <div className="seg">
                {RARITY_FLOORS.map(([r, name]) => (
                  <button key={name} aria-pressed={rarity === r} onClick={() => setRarity(r)}>
                    {name}
                    {r !== null && cz.rarity_cost[r] ? ` +${cz.rarity_cost[r]}` : ''}
                  </button>
                ))}
              </div>
            </div>
          ) : null}
          {opt && opt.ok ? (
            <div className="card flat">
              <div className="small">{tn('sheets.customize.total', { cost: <b>{cost}</b>, have: d.population })}</div>
              <div style={{ marginTop: 6 }}>
                <DryRunView dry={dry} />
              </div>
              <button
                className="btn small primary"
                style={{ marginTop: 6 }}
                disabled={!dry?.ok}
                onClick={() => cmd && run(cmd, t('sheets.customize.ordered'))}
              >
                {t('sheets.customize.order')}
              </button>
            </div>
          ) : null}
        </div>
      )}
    </Section>
  );
}

export function SquadSheet({ squad, onClose }: { squad: number; onClose: () => void }) {
  const { view, open, run, setPlan, game } = useCtx();
  const s = view.squads.find((x) => x.id === squad)!;
  const own = loopAnchors(s);
  const loop = loopRoute(s);
  const laps = useMemo(() => (own.length ? (game.previewSortie(squad, own, true).laps ?? null) : null), [game, squad, view.revision, s.trips]); // eslint-disable-line react-hooks/exhaustive-deps
  const edit = shows(view, 'squad');
  const trip = s.last ?? s.running;
  return (
    <Page
      title={s.ref.name}
      selfTerm={s.ref?.term ?? `squad.${s.id}`}
      icon="squad"
      onClose={onClose}
      aside={trip ? <TripBlock squad={squad} /> : undefined}
    >
      <Section title={t('sheets.squad.members')} icon="roster" hint={`${s.members.length}/${squadSize(game)}`}>
        <PendingLine s={s} />
        <div className="list">
          {s.members.map((id) => {
            const o = view.operatives.find((x) => x.id === id);
            return o ? (
              <OpRow
                key={id}
                o={o}
                onClick={() => open({ kind: 'op', op: id })}
                right={
                  !edit ? null : (
                    <span
                      className="btn small ghost"
                      onClick={(e) => {
                        e.stopPropagation();
                        run({ cmd: 'set_squad', squad, members: lineupOf(s).filter((m) => m !== id) }, lineupNote(s, t('sheets.assign.left', { op: o.ref.name, squad: s.ref.name })));
                      }}
                    >
                      {t('sheets.squad.remove')}
                    </span>
                  )
                }
              />
            ) : null;
          })}
        </div>
        {edit ? (
          <button className="btn small" style={{ marginTop: 6 }} onClick={() => open({ kind: 'pick', squad })}>
            <Icon id="roster" size={16} /> {t('team.squad.pick')}
          </button>
        ) : null}
      </Section>
      {shows(view, 'routes') ? (
        <Section title={t('sheets.squad.route')} icon="route" tone="elec" hint={t('sheets.squad.trips', { n: s.trips })}>
          <div className="row wrap small" style={{ gap: 4 }}>
            {loop.length
              ? loop.map((i, k) => (
                  <span key={i}>
                    {k > 0 ? ' → ' : null}
                    <TileLink tile={i} />
                  </span>
                ))
              : s.parked?.length
                ? tn('sheets.squad.parked', {
                    route: s.parked.map((i, k) => (
                      <span key={i}>
                        {k > 0 ? ' → ' : null}
                        <TileLink tile={i} />
                      </span>
                    )),
                  })
                : t('sheets.squad.no_route')}
          </div>
          <LapsLine laps={laps} view={view} />
          <div className="row wrap" style={{ gap: 6, marginTop: 6 }}>
            <button className="btn small" onClick={() => startPlan(setPlan, s)} disabled={!s.members.length}>
              {t('panels.squad.plan')}
            </button>
            {canRecall(s) ? (
              <button className="btn small" onClick={() => run({ cmd: 'recall', squad }, t('panels.squad.recalled', { squad: s.ref.name }))}>
                {t('panels.squad.recall')}
              </button>
            ) : null}
          </div>
        </Section>
      ) : null}
    </Page>
  );
}

function TripBlock({ squad }: { squad: number }) {
  const { view, now, open, game } = useCtx();
  const s = view.squads.find((x) => x.id === squad)!;
  const trip = (s.last ?? s.running)!;
  return (
    <Section title={s.running ? t('sheets.trip.current') : t('sheets.trip.last')} icon="report" hint={s.running ? t('sheets.trip.back_in', { time: fmtIn(s.running.end - now) }) : OUTCOME_NAMES[trip.outcome]}>
      <div className="list">
        {trip.results.map((r) => (
          <div key={r.tile} className="list-item small">
            <TileLink r={r.tile_ref} tile={r.tile} />
            <span className={'grow ' + (r.outcome === 'victory' ? 'good' : 'bad')}>{OUTCOME_NAMES[r.outcome]}</span>
            <button
              className="btn small ghost"
              onClick={() => open({ kind: 'report', title: `${s.ref.name} · ${r.tile_ref.name}`, load: () => game.tripBattle(squad, r.tile) ?? (r.report !== null ? game.report(r.report) : null) })}
            >
              {t('sheets.trip.replay')}
            </button>
          </div>
        ))}
        {trip.results.length === 0 ? <div className="empty">{t('sheets.trip.patrol_only')}</div> : null}
      </div>
      <PassedLine passed={trip.passed} label={t('sheets.trip.passed')} />
      <div className="row wrap small" style={{ gap: 8, marginTop: 6 }}>
        <span className="muted">{t('sheets.trip.loot')}</span>
        {resKeys()
          .filter((k) => (trip.loot[k] ?? 0) > 0)
          .map((k) => (
            <RefChip key={k} r={resRef(k)} n={trip.loot[k]} />
          ))}
        {trip.drops_refs?.map((r, k) => (
          <RefChip key={k} r={r} />
        ))}
      </div>
    </Section>
  );
}

export function TideSheet({ onClose }: { onClose: () => void }) {
  const { game, view } = useCtx();
  const b = game.balance;
  return (
    <Page title={t('sheets.tide.title', { h: b.tide_horizon / 3600 })} icon="tide" onClose={onClose}>
      <p className="small muted" style={{ margin: 0 }}>
        {t('sheets.tide.intro', { h: b.surge_interval / 3600 })}
      </p>
      <TideRows rows={view.tide} />
      {view.modifier_ref ? (
        <div className="small muted">
          {tn('sheets.tide.modifier', {
            name: <RefChip r={view.modifier_ref} />,
            desc: <Said text={view.modifier_desc} />,
          })}
        </div>
      ) : null}
    </Page>
  );
}
