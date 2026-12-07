// Mirrors engine/src/client/view.rs, api.rs and mech/battle.rs. The client renders these; it never decides rules.

/** A tag id (engine `content/tags.json`). Which tags there are, and their family, is
 *  `ContentView.tags`; nothing here names one. */
export type Tag = string;

/** An amount of each resource by id (engine `data::Resources`; a resource marked `omit_zero` is
 *  absent while 0). Which resources there are is `ContentView.resources`. */
export type Resources = Record<string, number | undefined>;

/** What a rule needs one particular resource for (engine `data::ResRole`). */
export type ResRole = 'currency' | 'research' | 'healing' | 'rift' | 'potion';

// ---------------------------------------------------------------- 引用契约（docs/ref-contract.md）

/** 能被引用的东西的种类（engine `data::refs::RefKind`，封闭的）。 */
export type RefKind =
  | 'tag' | 'reaction' | 'facility' | 'kin' | 'enemy' | 'doctrine' | 'res'
  | 'op' | 'candidate' | 'squad' | 'district' | 'tile'
  | 'equip' | 'trait' | 'skill' | 'class' | 'profession' | 'policy' | 'special' | 'rule' | 'task'
  | 'armory' | 'modifier' | 'department' | 'unlock' | 'map' | 'mission' | 'rift'
  | 'word' | 'at' | 'family';

/** 点了以后做什么：弹词条卡 / 跳到它自己的面板 / 镜头飞到那一格。 */
export type RefOpen = 'card' | 'panel' | 'fly';

/** 一个引用（engine `client::refs::Ref`）：界面上凡是指向一样东西的地方都给这个，客户端用同一个
 *  元件画它、按 `open` 打开。`term` 是词条表（`Glossary.terms`）里那张卡的 id。 */
export interface Ref {
  kind: RefKind;
  id: string;
  term: string;
  name: string;
  icon?: string;
  open: RefOpen;
  /** 标签：族（牌子的颜色类别）。 */
  family?: 'state' | 'reaction' | 'origin';
  /** 街区：色板编号（`ContentView.district_colors`）。 */
  color?: number;
  /** 格子：列、行。 */
  xy?: [number, number];
  /** 反应：场合。 */
  at?: 'target' | 'tile' | 'adjacent' | 'stacked' | 'pass' | 'defend' | 'district';
}

/** 句子的一段：纯文字，或提到了一样东西。一个句子字段 `x` 旁边的 `x_segs` 是它的分段表，
 *  各段 `text` 拼起来就是 `x`；字符串数组 `xs` 旁边的 `xs_segs` 和它对齐（没提到东西的那一项为
 *  null）。提到的东西若写在括号里（〔〕「」[]【】），括号算在这一段的 `text` 里。 */
export interface Seg {
  text: string;
  ref?: Ref;
}

/** One line of the resource table (engine `content/resources.json`). */
export interface ResourceDef {
  id: string;
  icon: string;
  roles?: ResRole[];
  /** Has a line of its own, shown once this system is open. */
  aside?: UnlockSystem;
  omit_zero?: boolean;
  name: string;
}

export type Outcome = 'victory' | 'planned' | 'emergency' | 'wipe';
export type Dial = 'mine' | 'balance' | 'seal';
export type Phase = 'choosing_map' | 'active';

export interface TraitView {
  /** 引用（docs/ref-contract.md）：特质。 */
  ref: Ref;
  desc_segs?: Seg[];
  id: string;
  desc: string;
  reads: Tag[];
  writes: Tag[];
  exp: boolean;
}

export interface SkillView {
  /** 引用：技能。 */
  ref: Ref;
  desc_segs?: Seg[];
  id: string;
  passive: boolean;
  desc: string;
  reads: Tag[];
  writes: Tag[];
  trigger?: string;
  /** 引用：给这个技能的那样装进来的东西；自己的技能没有。 */
  from?: Ref;
}

export interface GrowingView {
  /** 引用：正在长的特质。 */
  ref: Ref;
  hint_segs?: Seg[];
  id: string;
  hint: string;
  have: number;
  need: number;
}

export interface ItemView {
  /** 引用：装备。 */
  ref: Ref;
  desc_segs?: Seg[];
  id: string;
  rarity: number;
  desc: string;
  reads: Tag[];
  writes: Tag[];
}

/** 一个角色定义的人物页（引擎 `view::char_sheet`，#378）：职业、敌人、守军、NPC 同一张。 */
export interface CharSheet {
  /** 角色定义的编号。 */
  id: string;
  name: string;
  /** 引用（职业、敌人有）。 */
  ref?: Ref;
  kind: 'class' | 'enemy' | 'defender' | 'npc';
  icon: string;
  front: boolean;
  stats: number[];
  hp: number;
  atk: number;
  def: number;
  spd: number;
  ap: number;
  pp: number;
  traits: TraitView[];
  skills: SkillView[];
  labels: Tag[];
  faction?: Tag;
  join: 'hostile_near' | 'in_party' | 'attacked' | 'never';
  /** 引用：救出来进家当的职业。 */
  recruit_as?: Ref;
  reads: Tag[];
  writes: Tag[];
}

export interface Derived {
  hp: number;
  atk: number;
  def: number;
  spd: number;
  ap: number;
  pp: number;
  tactic_slots: number;
}

export type Cond =
  | { t: 'always' }
  | { t: 'self_hp_below'; pct: number }
  | { t: 'self_hp_above'; pct: number }
  | { t: 'ally_hp_below'; pct: number }
  | { t: 'enemy_has_tag'; tag: Tag }
  | { t: 'self_has_tag'; tag: Tag }
  | { t: 'enemy_tag_at_least'; tag: Tag; n: number }
  | { t: 'any_tag_at_least'; n: number }
  | { t: 'enemy_count_at_least'; n: number }
  | { t: 'wave_at_least'; n: number }
  | { t: 'round_at_least'; n: number };

export type Act = { t: 'skill'; skill: string } | { t: 'retreat_planned' } | { t: 'retreat_emergency' };

export type Target =
  | 'default'
  | 'front_lowest'
  | 'back_first'
  | 'highest_atk'
  | 'with_tag'
  | 'lowest_ally'
  | 'self'
  | 'most_tags';

export interface Gambit {
  if: Cond;
  and?: Cond | null;
  do: Act;
  target: Target;
  on: boolean;
}

export type Assignment = { t: 'idle' } | { t: 'squad'; squad: number } | { t: 'garrison'; tile: number } | { t: 'fitted'; host: number };

export interface OpView {
  /** 引用：这名队员；职阶；特别队员（是的话）。 */
  ref: Ref;
  class_ref: Ref;
  special_ref?: Ref;
  status_segs?: Seg[];
  id: number;
  class: string;
  side: string;
  front: boolean;
  rarity: number;
  rarity_name: string;
  origin: string;
  stats: number[];
  derived: Derived;
  traits: TraitView[];
  growing: GrowingView[];
  skills: SkillView[];
  gambits: Gambit[];
  assignment: Assignment;
  status: string;
  health: HealthView;
  equipment?: ItemView;
  special?: string;
  locked: boolean;
  carry_cap: number;
  reads: Tag[];
  writes: Tag[];
  /** 别处给的、实际带着的（engine/src/client/view.rs GivenView），各带来源。 */
  given?: GivenView[];
  /** 装在它槽里的人。 */
  riders?: Ref[];
  /** 它能装到别人身上。 */
  fittable?: boolean;
}

/** engine/src/client/view.rs GivenView: one thing given from elsewhere, and where it comes from. */
export interface GivenView {
  from: Ref;
  way: 'below' | 'above' | 'beside' | 'foes';
  cat?: string;
  cat_name?: string;
  tag?: Tag;
  n?: number;
  passive?: boolean;
  reads?: Tag[];
  writes?: Tag[];
}

/** engine/src/client/view.rs HealthView: current health, and the heal preview once healing is open. */
export interface HealthView {
  hp: number;
  max: number;
  down: boolean;
  /** Seconds until a downed operative stands up by themselves. */
  up_in?: number;
  /** Out on a trip: `hp` is their health when it is back. */
  away: boolean;
  heal?: { full: number; reach: number; steps: { hp: number; cost: number }[] };
  /** Tags they carry into the next route fight (maps that carry tags): a medical building on the
   *  route or a heal clears them. */
  carried?: { ref: Ref; id: string;   n: number }[];
}

export interface MedLineView {
  on: boolean;
  below_pct: number;
  reserve: number;
  short: boolean;
  /** 在家休养: HP back each hour at home, basis points of max HP (0: no rest). */
  rest_bp: number;
}

export interface CandidateView {
  /** 引用：这名候选人。 */
  ref?: Ref;
  id: number;
  source: string;
  arrived: number;
  op: OpView;
  cost: number;
  /** 旧人重逢: someone left behind in an earlier cycle. */
  familiar?: boolean;
}

export interface RiftView {
  /** 引用：裂隙的种类。 */
  ref: Ref;
  kind: string;
  resident: string;
  /** 住户的分段：提到了它的类别（见 `Seg`）。 */
  resident_segs?: Seg[];
  dial: Dial;
  residents: number;
  talent_pct: number;
}

export interface EnemyBrief {
  /** 引用：这种敌人；它的族。 */
  ref: Ref;
  kin_ref?: Ref;
  rules_segs?: (Seg[] | null)[];
  id: string;
  writes: Tag[];
  /** 敌人的族（词条 `kin.<id>`）和族名。 */
  kin?: string;
  /** 自己独有的规则（核心的），一条一句，带现在的数；族的规则在族的词条卡上。 */
  rules?: string[];
}

/** 战报诊断 (engine `client/api.rs` `Diagnosis`): what the fight a trip stopped at, lost or won
 *  the hard way mostly ran into. `kind`: `blocked` (the foes' shield took `pct`% of the damage;
 *  `tag` is the shield), `foe_reaction` (the foes set off a reaction on us `n` times; `tag` is its
 *  reaction card), `unused` (a tag we put on foes `n` times never reacted; `tag` is it). `body` is
 *  the sentence without the 诊断 lead, `text` with it. */
export interface Diagnosis {
  /** 引用：格子；标签。`text`、`body` 的分段。 */
  tile_ref: Ref;
  tag_ref?: Ref;
  text_segs?: Seg[];
  body_segs?: Seg[];
  tile: number;
  kind: 'blocked' | 'foe_reaction' | 'unused';
  tag: Tag;
  pct: number;
  n?: number;
  text: string;
  body: string;
}

/** 工坊 (engine `CraftsView`): what a workshop of ours makes, and what taking an item apart gives. */
export interface CraftsView {
  recipes: { item: ItemView;  facility_ref: Ref; cost: Resources; affordable: boolean }[];
  salvage?: Resources;
}

export type SpecialKind = 'landmark' | 'cache' | 'clue' | 'core';

export type SurgeDirection = 'north' | 'east' | 'south' | 'west' | 'here';

/** 不是人、能出战的我们的一样东西（能随队的建筑），引擎的 `UnitView`。 */
export interface UnitView {
  id: number;
  ref?: Ref;
  def: string;
  name: string;
  /** 名字的分段：名字本身是一样东西时（比如塔）提到它（见 `Seg`）。 */
  name_segs?: Seg[];
  icon: string;
  /** 站在哪一格（在小队里时是给它留着的原位）。 */
  tile?: number;
  squad?: number;
  item?: string;
  item_ref?: Ref;
  /** 能摆进小队（有可出战块，标签里有“可行进”）。 */
  marches: boolean;
  health: HealthView;
  given?: GivenView[];
}

export interface TileView {
  /** 引用：这一格；所在街区；上面的建筑；驻守的队员；曾经的用途（是建筑时）。 */
  ref: Ref;
  district_ref?: Ref;
  usage_ref?: Ref;
  garrison_ref?: Ref;
  former_ref?: Ref;
  i: number;
  terrain: 'unknown' | 'hq' | 'city' | 'rift' | 'special' | 'barrier';
  ring: number;
  revealed: boolean;
  owned: boolean;
  warden: number;
  alert: boolean;
  claimable: boolean;
  /** 飞地: claimable with no ground of ours next to it; the price with the distance surcharge. */
  enclave_price?: Resources;
  border: boolean;
  district?: number;
  usage_state?: 'housing' | 'none';
  frozen?: string;
  garrison?: number;
  rift?: RiftView;
  special?: SpecialKind;
  special_done: boolean;
  natives: number;
  /** 巢穴强度 in percent (100 = as the ring says). */
  danger_pct: number;
  next_surge?: number;
  surge_source?: number;
  surge_direction?: SurgeDirection;
  /** Buildings entering in the first attack from the tide forecast. */
  muster?: MusterView[];
  /** 守城时撑: the border tiles the building on this tile enters for when a surge hits them, and
   * the row it meets there (`muster` read the other way round; engine `HoldView`). */
  holds?: HoldView[];
  enemies: EnemyBrief[][];
  squads: number[];
  workers?: [number, number];
  former_housing?: boolean;
  /** 邻格联动 this tile's building gets from its neighbours (output change in percent). */
  links?: { near: number; near_ref: Ref;  category_ref: Ref; pct: number }[];
  /** 钉子: auto layout leaves the building on this tile where it is. */
  pinned?: boolean;
  /** 原位留着：这一格的建筑在小队里（`View.units` 里的编号）。 */
  kept_for?: number;
  /** 别处给这一格的地块标签（范围光环），各带谁给的。 */
  given_marks?: { id: string; name: string; from_tile: number; from_tile_ref: Ref; from?: Ref; rows?: DefendRowView[] }[];
  /** 有事要管：这一格眼下要玩家管的事（和待办条同一份来源）；没有时不写。 */
  matters?: MatterView[];
  /** 建筑升级: where the building on this tile of ours stands (absent when it has no levels). */
  upgrade?: { level: number; max: number; cost?: Resources; affordable: boolean; needs_tier?: number; pct: number; next_pct: number };
}

export interface TalentView {
  /** 引用：职业。 */
  ref: Ref;
  prof: string;
  workers: number;
  jobs: number;
  pct: number;
  rate: number;
  eta_hours: number | null;
  instructors: number;
}

export interface PolicyOption {
  /** 引用：政策。 */
  ref: Ref;
  id: string;
  desc: string;
  available: boolean;
  reason?: string;
}

export interface DistrictView {
  /** 引用：这个街区；定下的政策。 */
  ref: Ref;
  policy_ref?: Ref;
  id: number;
  tiles: number[];
  owned: number;
  total: number;
  contiguous: boolean;
  /** 正式街区; false: 边街 (no policy, no talent). */
  formal: boolean;
  /** 主色：`content.district_colors` 里的编号（docs/design-v2-ui.md 第十二节第 4 条）；改色是 `paint_district`。 */
  color: number;
  specialty?: { id: string; ref: Ref;  count: number; tier: number; next: number | null; output_bp: number; trust: number; militia_pct: number }[];
  trust: number;
  trust_target: number;
  trust_factors: [string, number][];
  population: number;
  housing: number;
  unhoused: number;
  employed: number;
  militia: number;
  volunteers: number;
  talent: TalentView[];
  training_bp: number;
  policy: string | null;
  policy_unlocked: boolean;
  /** Absent while the policy system is locked (`locked`). */
  policy_options?: PolicyOption[];
  priority: string[];
  flavor: TraitView;
  /** Residents gained per hour x100 (0 when housing is full). */
  growth_x100: number;
  /** Absent while custom recruiting is locked. */
  customize?: CustomizeView;
}

/** 定制招募 for one district: what can be ordered here and what it costs (in residents). */
export interface CustomizeView {
  unlocked: boolean;
  hint: string;
  hint_segs?: Seg[];
  base: number;
  class_cost: number;
  lock_cost: number;
  rarity_cost: [number, number, number, number];
  options: CustomizeOption[];
}

export interface CustomizeOption {
  /** 引用：职业。 */
  prof_ref: Ref;
  prof: string;
  workers: number;
  ok: boolean;
  reason: string | null;
  classes: CustomizeClass[];
}

export interface CustomizeClass {
  /** 引用：职阶。 */
  ref: Ref;
  id: string;
  mixed: boolean;
  ok: boolean;
  reason: string | null;
  traits: TraitView[];
}

export interface TileResultView {
  /** 引用：格子。 */
  tile_ref: Ref;
  tile: number;
  outcome: Outcome;
  report: number | null;
}

/** One stretch of a trip on its timeline (engine `mech/routes.rs` `Segment`): a walk to a tile (to
 *  its edge when `half`), a fight at the edge of `to` (`fight`, the position stays), or the way home
 *  (no `to`). Game seconds with a fraction. */
export interface TripSegment {
  t0: number;
  t1: number;
  to?: number;
  half?: boolean;
  fight?: boolean;
}

export interface TripView {
  /** 引用：掉落的装备，和 `drops` 对齐。 */
  drops_refs: Ref[];
  /** The trip as walks and fights in time: the engine's timeline, which the codex files each
   *  fight's reactions by (at the end of its fight). */
  segments: TripSegment[];
  start: number;
  end: number;
  outcome: Outcome;
  walked: number[];
  results: TileResultView[];
  loot: Resources;
  /** Where the squad turned back: the next fight is not a sure win. */
  stopped: { tile: number; tile_ref: Ref;  outcome: Outcome | null; report: number | null; low_hp: boolean } | null;
  forced: boolean;
  patrol: boolean;
  /** Owned medical buildings passed that healed the squad. */
  healed_at?: number[];
  /** 路过: the pass rows of the reaction table that went off on the way, in walking order
   *  (`id` is the row: its card is `reaction.<id>`). */
  passed?: PassedView[];
  /** 暗轨调防：这一趟为了进驻飞地多走的秒数。 */
  deploy_secs?: number;
  /** This trip is a one-off (出击一趟), not a lap of the standing route. */
  once?: boolean;
  /** 战报诊断 of the fight it stopped at or lost. */
  diagnosis?: Diagnosis;
}

/** 路过: one pass row that went off on a trip, and where (engine `client/view.rs` `PassedView`). */
export interface PassedView {
  /** 引用：格子；这一行反应。 */
  tile_ref: Ref;
  ref: Ref;
  tile: number;
  id: string;
}

export interface SquadView {
  /** 引用：这支小队。 */
  ref: Ref;
  id: number;
  members: number[];
  /** The six lineup places, slot by slot (`column × 2 + row`, front row 0), with who stands there. */
  cells: (number | null)[];
  /** 回来后生效: the lineup set while the squad is out, taken up when it is back (`members` is
   *  the lineup it is out with). */
  pending?: number[];
  /** The six places of the lineup held for when it is back, as `cells`. */
  pending_cells?: (number | null)[];
  /** 回来后生效的换装: changes to what someone carries held for when the squad is back, in order. */
  refits?: HeldRefitView[];
  /** 别处给这支小队、它实际带着的，各带来源。 */
  given?: GivenView[];
  route: number[];
  running: TripView | null;
  last: TripView | null;
  trips: number;
  deepest: number;
  force: boolean;
  /** A hard fight can be ordered now: none ordered yet, a route for the next trip and someone to go
   *  on it (engine `squads::assault_ready`). */
  assault: boolean;
  /** `route` is a one-off (出击一趟): waiting to go, or the trip under way. The standing route, if
   *  any, is `loop_route` and is taken up again when it is back. */
  once?: boolean;
  /** The anchors `route` was set by (`sortie`); the tiles between were filled in by the engine. */
  anchors?: number[];
  /** The standing route (循环出击) and its anchors, when `route` is a one-off. */
  loop_route?: number[];
  loop_anchors?: number[];
  /** 出击一趟 waiting for the trip under way to be back: its route. */
  queued?: number[];
  /** 收起的环线：依托的地告急，小队撤回待命。 */
  parked?: number[];
  /** 世界地图上站的格（没走过是总部格，#447）。 */
  at: number;
  /** 在世界地图上走：还要走的路（第一格是现在站的）、走进下一格的时刻、每格几秒。 */
  walk?: { path: number[]; next: number; step_secs: number };
  /** 在家等: why the squad stays at home with a route to walk (it sets out by itself after). */
  wait?: WaitView;
  /** 每小时净产出 of the standing route (its laps run ahead, medicine spent between laps taken off,
   *  waits for the downed counted in), x100 per resource (scrap, parts, intel, crystal, medicine).
   *  Absent without a standing route. */
  net_per_hour?: number[];
  /** 整圈耗药超标: the medicine above the 用药线 reserve pays for only this many more laps. */
  med_laps_left?: number;
}

/** One change to what someone carries held for when a squad is back (engine `HeldRefitView`):
 *  `equip` puts on `item_ref`, `off` takes off what it carries, `fit` puts `op` in the slot. */
export interface HeldRefitView {
  host: number;
  host_ref: Ref;
  kind: 'equip' | 'off' | 'fit';
  item_ref?: Ref;
  op?: number;
  op_ref?: Ref;
}

/** Why a squad stays at home (`Squad::wait`): `hurt` someone is below the 用药线 and cannot be
 *  healed now; `down` everybody is down. */
export interface WaitView {
  /** 引用：在等的队员。`text` 的分段。 */
  op_ref?: Ref;
  text_segs?: Seg[];
  kind: 'hurt' | 'down';
  op?: number;
  text: string;
}

/** A department (engine/content/departments.json): founded or how far along its condition is. */
export interface DepartmentView {
  /** 引用：部门。 */
  ref: Ref;
  desc_segs?: Seg[];
  cond_segs?: Seg[];
  id: string;
  desc: string;
  founded: boolean;
  ready: boolean;
  can_found: boolean;
  cond: string;
  have: number;
  need: number;
  cost: Resources;
  /** False while what it stands for is not built yet (it grants nothing). */
  wired: boolean;
}

export interface FacilityOption {
  /** 引用：建筑；类别标签；上工的职业。 */
  ref: Ref;
  category_ref?: Ref;
  profession_ref?: Ref;
  desc_segs?: Seg[];
  id: string;
  kind: 'production' | 'defense' | 'service' | 'training';
  profession: string | null;
  jobs: number;
  power: number;
  /** What the next one costs (grows with each one already standing). */
  cost: Resources;
  /** How many stand on owned tiles. */
  built: number;
  desc: string;
  visible: boolean;
  affordable: boolean;
  /** 守城时: what it gives when a surge hits the border tile it stands on or next to. */
  defend?: DefendRowView[];
}

/** A defend row of the reaction table (engine `client/view.rs` `DefendRowView`). */
export interface DefendRowView {
  /** 引用：这一行反应；入场的标签。`effects` 的分段（对齐，没提到东西的为 null）。 */
  ref: Ref;
  tag_ref?: Ref;
  effects_segs?: (Seg[] | null)[];
  /** Reaction id; its glossary card is `term`. */
  id: string;
  /** The building's origin tag that meets the row (absent for a row reading a plot mark). */
  tag?: Tag;
  /** 范围光环读的一方: the plot mark the struck tile carries for this row, and its name. */
  mark?: string;
  mark_name?: string;
  /** State tag given at the start, stacks, to whom (`defenders`: each defender; `foes`: each
   * enemy as its wave comes in); absent for a row that only does something. */
  gives?: { tag: Tag; n: number; to: 'defenders' | 'foes' };
  /** Effects with today's numbers. */
  effects: string[];
}

/** 守城时入场: one building entering a surge and the row it meets (engine `MusterView`). */
export interface MusterView {
  /** 引用：建筑所在的格子；建筑。 */
  tile_ref: Ref;
  facility_ref: Ref;
  /** The tile the building stands on. */
  tile: number;
  facility: string;
  row: DefendRowView;
}

/** 守城时撑: one border tile a building enters for, and the row it meets (engine `HoldView`). */
export interface HoldView {
  /** 引用：撑住的格子。 */
  tile_ref: Ref;
  /** The tile struck. */
  tile: number;
  row: DefendRowView;
}

export interface TideView {
  /** 引用：格子；来潮从哪一格来。 */
  tile_ref: Ref;
  source_ref: Ref;
  t: number;
  tile: number;
  held: boolean;
  lost_wave: number | null;
  total_waves: number;
  warden_before: number;
  warden_after: number;
  source: number;
  skipped: boolean;
}

export interface PendingView {
  /** 引用：格子、队员、候选人、街区（有哪个给哪个）。`text` 的分段。 */
  tile_ref?: Ref;
  op_ref?: Ref;
  candidate_ref?: Ref;
  district_ref?: Ref;
  text_segs?: Seg[];
  kind: 'map' | 'alert' | 'alert_more' | 'claim' | 'candidate' | 'policy' | 'route' | 'defend' | 'defend_more' | 'research' | 'equip';
  text: string;
  tile?: number;
  op?: number;
  candidate?: number;
  district?: number;
  /** 折叠行（alert_more、defend_more）：这一种的全部格子，连同另列出来的前几件。 */
  tiles?: number[];
}

/** 一格上的一件事（docs/design-v2-ui.md 第十二节第 6 条，引擎 `client/matters.rs`）：和待办条同一份来源。 */
export interface MatterView {
  /** 引用：队员、候选人、街区、小队、建筑（有哪个给哪个）。`text` 的分段。 */
  op_ref?: Ref;
  candidate_ref?: Ref;
  district_ref?: Ref;
  squad_ref?: Ref;
  facility_ref?: Ref;
  text_segs?: Seg[];
  kind: 'alert' | 'claim' | 'candidate' | 'policy' | 'defend' | 'parked' | 'route' | 'research' | 'equip' | 'idle' | 'wall';
  /** 短名（紧凑档卡片的标题）。 */
  name: string;
  level: 'urgent' | 'warn' | 'chance';
  /** 图标 id（icons/pixel/<id>.txt）。 */
  icon: string;
  /** 详情的一句话（和待办条上的同一句）。 */
  text: string;
  op?: number;
  candidate?: number;
  district?: number;
  squad?: number;
  /** 停工的那座建筑（设施 id）。 */
  facility?: string;
  /** 它在 view.pending 里的下标；不进待办条的种类（idle、wall）或折进折叠行的没有。 */
  pending?: number;
}

export interface GameEvent {
  /** `text` 的分段（docs/ref-contract.md）。 */
  text_segs?: Seg[];
  id: number;
  t: number;
  kind: string;
  /** 记下的文字的 key：这一条是什么时刻（网页按它查爽点级别，`ui/payoff.ts`）。 */
  key: string;
  text: string;
  tile?: number;
  op?: number;
  report?: number;
}

export interface SpecialView {
  /** 引用：特别队员。 */
  ref: Ref;
  rule_segs?: Seg[];
  hint_segs?: Seg[];
  id: string;
  side: string;
  rule: string;
  hint: string;
  have: number;
  need: number;
  met: boolean;
  recruited: boolean;
  icon: string;
}

export interface OrgView {
  level: number;
  exp: number;
  next: number | null;
  cycles: number;
  /** Absent while the rules system is locked. */
  rules?: { id: string; ref: Ref; desc_segs?: Seg[];  desc: string; on: boolean }[];
  specials: SpecialView[];
  /** Absent while the organisation level is locked (`org_level`). */
  perks?: { level: number; text: string; unlocked: boolean }[];
  history: {
    number: number;
    modifier: string;
    /** 引用：那一轮的局面修正。 */
    modifier_ref?: Ref;
    exp: number;
    management: number;
    defense: number;
    exploration: number;
    ended_at: number;
  }[];
  /** 并成一行的更早几轮（`history` 只留最近几轮）。 */
  earlier?: { cycles: number; exp: number; management: number; defense: number; exploration: number; best_exp: number };
  sealed_slots: number;
  carry?: { op: number; op_ref: Ref;  traits: string[];  trait_refs: Ref[] };
  carried?: number;
}

export interface PreviewView {
  /** 引用：局面修正。 */
  modifier_ref?: Ref;
  modifier_desc_segs?: Seg[];
  index: number;
  modifier: string;
  modifier_desc: string;
  barriers: number[];
  rifts: number;
  specials: number;
  districts: number;
}

export interface CycleResults {
  management: number;
  defense: number;
  exploration: number;
  total: number;
  lines: [string, number][];
}

export interface View {
  /** 引用：这一轮的局面修正；库房里的建筑（和 `depot` 对齐）。 */
  modifier_ref?: Ref;
  modifier_desc?: string;
  depot_refs?: Ref[];
  /** 调试局: built from a debug scene or touched by a debug command (docs/debug.md). */
  debug?: boolean;
  /** 这张图的棋盘（#245）：格子按它画；没写就是 `balance.board` 那块。 */
  board?: BoardSize;
  time: number;
  revision: number;
  phase: Phase;
  cycle: number;
  started_at: number;
  previews: PreviewView[];
  resources: Resources;
  /** 仓库上限（按已占最深的环扩容，#197）。 */
  storage_cap: Resources;
  income: [number, number, number, number, number];
  /** Absent while `power` is locked. */
  power?: [number, number, number];
  /** Absent while `threat` is locked. */
  threat?: { value: number; level_bp: number; strength_bp: number; next: number };
  self_sufficient: boolean;
  /** 这张图在运行、暂停还是逐步（引擎 `MapMode`）；运行时不写。 */
  mode?: 'running' | 'paused';
  /** 这一局在家（#263）；不是家不写。 */
  home?: boolean;
  /** 家的信箱（#260）：带回来、等点收的东西；空的不写。 */
  mailbox?: ParcelView[];
  /** 任务板（#259）；任务板没开时不写。 */
  missions?: MissionsView;
  border_count: number;
  tiles: TileView[];
  districts: DistrictView[];
  squads: SquadView[];
  operatives: OpView[];
  /** 出门做任务、放在一边的人（不在 `operatives` 里；小地图上的人物页读它）。 */
  away?: OpView[];
  /** 不是人、能出战的我们的东西（能随队的建筑）：小队里的，和格子上有装备槽的。 */
  units?: UnitView[];
  /** Blocks marked optional are absent while their system is locked (see `locked`). */
  candidates?: CandidateView[];
  queue: number;
  roster_cap: number;
  inventory?: ItemView[];
  sealed?: ItemView[];
  /** 工坊造装备、拆装备; absent while `craft` is locked. */
  crafts?: CraftsView;
  facilities?: FacilityOption[];
  /** The 来潮 forecast. Absent in the engine's JSON while `threat` is locked; the client fills []. */
  tide: TideView[];
  /** 预报还在算（#354）：`tide` 是上一次的，新的分几帧算完再补一张视图。 */
  tide_pending?: boolean;
  pending: PendingView[];
  events: GameEvent[];
  org: OrgView;
  /** 本轮成果; absent while `score` is locked. */
  results?: CycleResults;
  hire_cost: number;
  research?: ResearchView;
  armory?: ArmoryView[];
  tasks?: TasksView;
  /** 用药线 (absent while locked). */
  med_line?: MedLineView;
  /** Systems still locked (absent when everything is open: random-map games). */
  locked?: UnlockSystem[];
  /** The next one or two unlocks and how far along they are (absent when everything is open). */
  next?: NextUnlock[];
  /** Departments the player can see. */
  departments: DepartmentView[];
  /** What the next claim costs (grows with every tile claimed this cycle); absent between cycles. */
  claim_price?: Resources;
  /** 库房: buildings packed up, by facility id. */
  /** The part of the board a fixed map uses (absent: the whole board). */
  bounds?: Bounds;
  /** A fixed map's pace (absent on random maps). */
  pace?: Pace;
  /** A fixed map's current one-line hint (`mech::script`); absent when there is none. */
  hint?: HintView;
  /** A fixed map's current goal (`mech::script::goal`): one line; `stalled` once it has been open
   *  too long, then the board marks `tile`. Absent when there is none. */
  goal?: GoalView;
  /** 藏名字的开局里还没亮的标签、反应（"tag:<id>"、"reaction:<id>"）和替它们说的白话（#267）。 */
  hidden?: Record<string, string>;
}

/** The scripted hint shown now and when it came up. */
export interface HintView {
  text_segs?: Seg[];
  text: string;
  t: number;
}

/** The scripted goal now: its line, the tile it points at, since when it is open. */
export interface GoalView {
  text_segs?: Seg[];
  text: string;
  tile?: number;
  since: number;
  stalled?: boolean;
  /** 目标格这个目标开着以后最近一次没打下来：诊断一句，和能补上的那一半谁带着。 */
  why?: GoalWhy;
}

export interface GoalWhy {
  text_segs?: Seg[];
  text: string;
  fix_segs?: Seg[];
  fix?: string;
}

/** Command groups / view blocks the unlock registry gates (`data::unlocks::System`). */
export type UnlockSystem =
  | 'dispatch' | 'routes' | 'squad' | 'claim' | 'build' | 'hire' | 'customize' | 'garrison' | 'policy' | 'priority'
  | 'rules' | 'gambits' | 'equipment' | 'research' | 'tasks' | 'armory' | 'dial' | 'counter' | 'retire' | 'collapse'
  | 'medicine' | 'med_line' | 'threat' | 'score' | 'power' | 'org_level' | 'codex' | 'layout' | 'craft' | 'district'
  | 'pause' | 'mailbox' | 'missions';

export interface NextUnlock {
  /** 引用：解锁。 */
  ref: Ref;
  hint_segs?: Seg[];
  cond_segs?: Seg[];
  id: string;
  hint: string;
  cond: string;
  have: number;
  need: number;
}

/** A board rectangle: left column, top row, width, height. */
export interface Bounds {
  x: number;
  y: number;
  w: number;
  h: number;
}

/** engine/src/data/maps.rs Pace: seconds. */
export interface Pace {
  travel_owned: number;
  travel_unowned: number;
  battle_round_secs: number;
  battle_secs: number;
  min_trip_secs: number;
  output_mult: number;
  get_up_secs: number;
  /** HP back per hour of the pace at home, in basis points of max (0: none). */
  rest_bp: number;
  surge_interval: number;
  surge_slots: number;
  tide_horizon: number;
}

export interface TaskView {
  /** 引用：见习任务。 */
  ref: Ref;
  desc_segs?: Seg[];
  id: string;
  group: string;
  desc: string;
  reward: Resources;
  done: boolean;
}

export interface TasksView {
  open: TaskView[];
  claimed: number;
  total: number;
}

export interface DoctrineView {
  /** 引用：学说；`links_held` 那几条（对齐）。 */
  ref: Ref;
  links_held_refs: Ref[];
  desc_segs?: Seg[];
  id: string;
  rarity: number;
  desc: string;
  held: boolean;
  archived: boolean;
  new: boolean;
}

export interface TagChip {
  /** 引用：标签。 */
  ref: Ref;
  id: string;
}

export interface CodexEntry {
  /** 引用：这一行反应。 */
  ref: Ref;
  id: string;
  a: TagChip;
  b: TagChip;
  seen: boolean;
  text: string;
  total: number;
  this_cycle: number;
}

/** 本局套路 (engine `client/routine.rs`): one source of a tag, of the reaction table, or of a boost. */
export interface RoutineSource {
  kind: 'skill' | 'trait' | 'item' | 'doctrine' | 'enemy' | 'weather';
  id: string;
  name: string;
  icon: string;
  /** The operative or candidate carrying it. */
  who: string | null;
  at: 'squad' | 'roster' | 'stash' | 'held' | 'offer' | 'candidate' | 'foe';
  /** Turns into the tag only once the foe carries this one. */
  need: TagChip | null;
  /** Taken first, then passed on to the foe. */
  relay: boolean;
  /** "who·what", ready to show. */
  label: string;
}

export interface RoutineSide {
  tag: TagChip;
  givers: RoutineSource[];
  /** Ours, one clause per person ("who·this、that"). */
  grouped: string[];
  /** Foes that carry this tag themselves (names). */
  foes: string[];
}

export interface RoutineEntry {
  id: string;
  name: string;
  seen: boolean;
  text: string;
  total: number;
  this_cycle: number;
  a: RoutineSide;
  b: RoutineSide;
  switch: RoutineSource[];
  boosts: RoutineSource[];
  boosts_grouped: string[];
  squads: string[];
}

export interface RoutineMark {
  /** Only boosts reach the player (the engine keeps 补全 to itself: it would pick for them). */
  kind: 'boost';
  reaction: string;
  label: string;
}

export interface RoutineView {
  open: boolean;
  openers: string[];
  formed: RoutineEntry[];
  rest: RoutineEntry[];
  offers: { id: string; marks: RoutineMark[] }[];
  candidates: { id: number; marks: RoutineMark[] }[];
}

/** 研究三选一的一张牌对一支小队的影响 (engine `client/impact.rs`). */
export interface ImpactLine {
  squad: string;
  /** The card's line: the reading that moved most, or why it does nothing for this squad. */
  text: string;
  change: { reading: 'win' | 'waves' | 'lost' | 'rounds' | 'dealt' | 'reactions'; before: number; after: number; better: boolean } | null;
  /** After the pick: "一队：打完掉血 从 A 到 B". */
  delta: string | null;
}

export interface OfferImpact {
  id: string;
  lines: ImpactLine[];
  combos: { kind: 'lights' | 'half' | 'boost'; reactions: string[]; names: string[]; text: string }[];
  /** Nothing for any squad and nothing for the routines: the card says the team cannot use it now. */
  idle: boolean;
}

export interface ImpactView {
  offers: OfferImpact[];
  none: string | null;
}

export interface ResearchView {
  cost: number;
  step: number;
  reroll_cost: number;
  reroll_ok: boolean;
  affordable: boolean;
  left: number;
  /** The next ring whose doctrines join the pool once a tile of it is owned, and how many. */
  unlock_ring: number | null;
  unlock_count: number;
  offers: DoctrineView[];
  held: DoctrineView[];
  archive: DoctrineView[];
  archive_slots: number;
  library: DoctrineView[];
  /** The hub doctrine (余波, the doctrine graph's root) is held. Reactions need no doctrine any
   *  more; this only decides whether the "start from the hub" hint shows. */
  reactions_on: boolean;
  codex: CodexEntry[];
  /** The battle table seen so far, the base rows and the ones research added apart (engine
   *  `client/view.rs` `CodexTally`). */
  found: CodexTally;
  known: number;
  total: number;
}

export interface CodexTally {
  found: number;
  total: number;
  research_found: number;
  research_total: number;
}

/** 军械: one track, its level and what the next press does. */
export interface ArmoryView {
  /** 引用：军械。 */
  ref: Ref;
  desc_segs?: Seg[];
  id: string;
  desc: string;
  target: 'squad' | 'militia';
  level: number;
  breaks: number;
  max: number;
  /** Levels between breakthroughs. */
  every: number;
  next: 'level' | 'breakthrough' | 'maxed';
  cost: Resources;
  affordable: boolean;
  /** The track's bonus now and after the next step, in percent above the base. */
  hp_pct: number;
  atk_pct: number;
  next_hp_pct: number;
  next_atk_pct: number;
}

// ---- api.rs ----

export interface Delta {
  label: string;
  before: string;
  after: string;
  better: boolean;
}

export interface DryRun {
  ok: boolean;
  error?: string;
  shortfall?: Resources;
  irreversible: boolean;
  deltas: Delta[];
  tide_before: TideView[];
  tide_after: TideView[];
}

export interface GarrisonOption {
  /** 引用：队员（民兵没有）。`busy` 的分段。 */
  op_ref?: Ref;
  busy_segs?: Seg[];
  op: number | null;
  current: boolean;
  busy: string | null;
  /** Out on a trip with a squad: cannot be stationed until back. */
  away: boolean;
  held: boolean;
  lost_wave: number | null;
  total_waves: number;
  rounds: number;
  hp_left_pct: number;
  warden_gain: number;
}

/** One tile of a previewed trip (engine `client/api.rs` `RouteStep`). */
export interface RouteStep {
  /** 引用：格子。 */
  tile_ref: Ref;
  tile: number;
  fought: boolean;
  outcome: Outcome | null;
  rounds: number;
  hp_pct?: number;
  down?: number;
  healed?: boolean;
  /** 路过: what the building of ours here gives the squad (the pass rows that go off here). */
  passed?: PassStep[];
  /** The fight here is fought with something passing gave (on the party or on a foe). */
  boosted?: boolean;
  /** Reactions the fight here is expected to set off. Unknown ones (never in the codex) carry
   *  no id: `known: false`, `name` is the unknown mark. */
  reactions?: ReactionHint[];
  /** Rounds of the fight here that ended with a foe still behind its shield (out of `rounds`). */
  shield_rounds?: number;
}

/** 路过: one pass row going off at a station of a previewed trip (engine `PassStep`). */
export interface PassStep {
  /** 引用：这一行反应；建筑的类别标签。`effects` 的分段。 */
  ref: Ref;
  tag_ref: Ref;
  effects_segs?: (Seg[] | null)[];
  id: string;
  /** Its card: `reaction.<id>`. */
  /** The building's origin tag. */
  tag: Tag;
  /** The state tag given, stacks, to whom (`foe`: one foe of the next fight); absent for rows
   *  that only do something (heal, bank the loot). */
  gives?: { tag: Tag; tag_ref: Ref; n: number; to: 'squad' | 'foe' };
  effects: string[];
}

/** A reaction a previewed fight is expected to set off (engine `ReactionHint`). */
export interface ReactionHint {
  /** 引用：这一行反应（只有见过的）。 */
  ref?: Ref;
  known: boolean;
  id?: string;
  n: number;
  /** A row research added (第二段反应, reads a reaction card); said of unknown ones too. */
  second?: boolean;
  /** 藏名字的开局里没见过的这一行：白话（不画牌子）。 */
  plain?: string;
}

/** 出击预演 (`Engine::preview_sortie`): what a `sortie` with these anchors would do now. */
export interface SortiePreview {
  /** The order would be accepted. */
  ok: boolean;
  /** 派塔：从格子的建筑位随队出门的，回来之前原址那一带赶上几次来潮。 */
  away?: { id: number; ref?: Ref; name: string; tile: number; tile_ref: Ref; label: string; surges: number }[];
  error?: string;
  anchors: number[];
  repeat: boolean;
  /** The whole route, the way between the anchors filled in (empty when refused). */
  route: number[];
  /** `hp_pct`: the party's health after this tile (整圈连算); absent for tiles never reached. */
  steps: RouteStep[];
  outcome: Outcome | null;
  minutes: number;
  /** Fixed maps only: the duration in seconds. */
  seconds?: number;
  loot: Resources;
  drops: string[];
  /** It would turn back in front of this tile (not a sure win there); `outcome` is that fight's. */
  stopped?: number;
  /** It would turn back for lack of HP (it wins that fight at full health). */
  low_hp?: boolean;
  /** 环线: comes back around to ground of ours, no way back to walk. */
  closed?: boolean;
  /** 整圈连算的总评 of the first trip. */
  verdict?: Verdict;
  /** The fight it stops at, counted from one. */
  station?: number;
  /** The party's health when it is back, percent. */
  hp_pct: number;
  /** 在家等: it would stay at home first, and why. */
  wait?: WaitView;
  /** Tiles other squads hold against this route (多队互斥), each with who holds it. */
  locks: { tile: number; tile_ref: Ref;  squad: number; squad_ref: Ref;  }[];
  /** 循环出击: the route run several laps ahead (整圈连算). */
  laps?: LapsPreview;
  /** 战报诊断 of the fight the trip stops at or loses. */
  diagnosis?: Diagnosis;
}

/** The old name, kept for the screens that only read a trip's preview. */
export type RoutePreview = SortiePreview;

export type Verdict = 'clear' | 'losses' | 'wall' | 'low_hp' | 'lost';

/** A standing route run several laps ahead (`SortiePreview.laps`). */
export interface LapsPreview {
  laps: { verdict: Verdict; station?: number; tile?: number; hp_pct: number; down: number; secs: number; loot: Resources; med?: number }[];
  /** The last lap came back exactly as the one before: it keeps going. */
  steady: boolean;
  /** 每小时净产出 over the laps, x100 per resource (as `SquadView.net_per_hour`). */
  per_hour: number[];
  /** 整圈耗药超标: laps the medicine still pays for. */
  med_laps_left?: number;
}

// ---- mech/battle.rs ----

export interface SnapUnit {
  name: string;
  icon: string;
  side: 'ally' | 'enemy';
  front: boolean;
  hp: number;
  max_hp: number;
  shield: number;
  pp: number;
  /** Stacks per held tag, in `ContentView.tags` order: the state tags, then the reaction cards
   *  (反应牌: 1 while the card is on, cleared at the end of its round). */
  tags: number[];
  alive: boolean;
  fixture?: boolean;
  /** The name of the unit whose slot it rides in. */
  host?: string;
}

export interface LogEntry {
  /** `text` 的分段：日志里提到的队员、敌人、建筑、标签、反应、技能、特质、装备、学说。 */
  text_segs?: Seg[];
  id: number;
  cause?: number;
  depth: number;
  wave: number;
  round: number;
  kind: 'wave' | 'round' | 'action' | 'reaction' | 'dot' | 'tag' | 'extra' | 'facility' | 'death' | 'retreat' | 'end';
  actor?: string;
  target?: string;
  source?: string;
  amount: number;
  text: string;
  formula?: string;
  tags?: Tag[];
  snap?: SnapUnit[];
}

export interface UnitReport {
  /** The key of the unit whose slot it rode in. */
  host?: string;
  key: string;
  name: string;
  icon: string;
  side: 'ally' | 'enemy';
  alive: boolean;
  hp: number;
  max_hp: number;
  dealt: number;
  taken: number;
  healed: number;
  reactions: number;
  tags_received: number[];
  tags_consumed: number;
}

export interface BattleReport {
  kind: 'route' | 'surge' | 'core' | 'counter';
  diagnosis?: Diagnosis;
  outcome: Outcome;
  waves_cleared: number;
  total_waves: number;
  rounds: number;
  lost_wave?: number;
  yield_bp: number;
  applied: number[];
  consumed: number[];
  warden_gain: number;
  /** Tag reactions set off, by id (the base rows and the second-stage rows research added). */
  reactions?: [string, number][];
  units: UnitReport[];
  log: LogEntry[];
}

/** 状态类 (stacks, used up), 反应牌 (a reaction's card: left on the target by a reaction until the
 *  round ends, named after it, never stacked; drawn like a state chip on a dark ground in gold,
 *  with ✦ before it) or 归属类 (where a thing comes from). */
export type TagFamily = 'state' | 'reaction' | 'origin';

export interface TagDef {
  id: Tag;
  family: TagFamily;
  name: string;
  icon: string;
  max: number;
  desc: string;
  /** Set when the tag is the shadow of a gauge (the shield): drawn with the gauge, not as a chip. */
  backed_by?: string;
}

/** 场合 of a reaction row (engine `data::Occasion`). */
export type Occasion = 'target' | 'tile' | 'adjacent' | 'stacked' | 'pass' | 'defend' | 'district';

/** One row of the reaction table on a card (engine `client/glossary.rs` `RowView`). */
export interface GlossaryRow {
  /** `when`、`line` 的分段；`effects` 的分段（对齐）。 */
  when_segs?: Seg[];
  line_segs?: Seg[];
  effects_segs?: (Seg[] | null)[];
  id: string;
  /** Its own card. */
  term: string;
  at: Occasion;
  name: string;
  known: boolean;
  kind: 'meet' | 'give' | 'stack';
  tags: Tag[];
  when: string;
  effects: string[];
  rumor?: string;
  line: string;
  /** A battle row not yet found: its real name and effects, for the moment the replay sets it off
   *  (the engine files it at the return; the web shows it known from that moment on). */
  reveal?: { name: string; effects: string[]; effects_segs?: (Seg[] | null)[]; line: string; line_segs?: Seg[] };
  /** A row research added (第二段反应): the doctrine that opens it, its card and whether it is held. */
  by?: { doctrine: string; doctrine_ref?: Ref; name: string; held: boolean };
  /** A base battle row: the reaction card it leaves on the target (a tag id, the row's own id). */
  card?: Tag;
  /** This cycle: times a battle, pass or defend row went off; for 同格/相邻/叠到门槛, how many
   *  places it is in force now (收束前的整张反应表). */
  hits?: number;
}

/** One thing carrying a tag a reaction asks for (engine `client/links.rs` `Carrier`). */
export interface LinkCarrier {
  kind: 'facility' | 'plot' | 'squad' | 'foe' | 'foe_gives' | 'weather';
  name: string;
  /** Its card (a building). */
  term?: string;
  detail?: string;
  line: string;
  /** There now (a building not yet built, a foe that only puts it on the squad: listed, not counted). */
  now: boolean;
}

/** 现有已知联动 of a reaction: who carries each tag it asks for. */
export interface ReactionLinks {
  sides: { tag?: Tag; name: string; who: LinkCarrier[] }[];
  ready: boolean;
  verdict: string;
}

/** A tile's tags and reactions (engine `client/links.rs` `TileInfo`). */
export interface TileInfo {
  tile: number;
  tags: { tag: Tag; from: 'building' | 'plot' | 'foe' | 'foe_gives' | 'weather'; by: string }[];
  /** Rows in force now: 同格, 相邻 (with `tile`), 叠到门槛. */
  active: { id: string; term: string; name: string; with: string; tile?: number; effects: string[]; line: string }[];
  /** Reaction ids this tile's tags can still take part in. */
  can: string[];
  /** 路过: what the building here gives a squad passing it (same shape as `active`). */
  pass?: { id: string; term: string; name: string; with: string; tile?: number; effects: string[]; line: string }[];
  /** 守城: what the building here gives when a surge hits this tile or a border tile next to it
   * (same shape as `active`). */
  defend?: { id: string; term: string; name: string; with: string; tile?: number; effects: string[]; line: string }[];
}

/** 词条卡 (engine `client/glossary.rs` `Term`). */
export interface GlossaryTerm {
  /** `tag.<id>`, `reaction.<id>`, `word.<id>`, `at.<occasion>`, `family.<family>`, `facility.<id>`. */
  id: string;
  kind: 'tag' | 'reaction' | 'word' | 'at' | 'family' | 'facility' | 'kin';
  /** 点了以后做什么（引用契约）：卡片、跳到面板、镜头飞到格子。 */
  open?: RefOpen;
  name: string;
  icon: string;
  text: string;
  text_segs?: Seg[];
  family?: TagFamily;
  lines?: string[];
  lines_segs?: (Seg[] | null)[];
  /** By occasion; 战斗里 comes twice: the base table, then the rows research added
   *  (`research: true`, named “战斗里 · 研究加的”). */
  groups?: { at: Occasion; name: string; research?: boolean; rows: GlossaryRow[] }[];
  row?: GlossaryRow;
  see?: string[];
  /** A reaction's card: who carries the tags it asks for now. */
  links?: ReactionLinks;
}

/** 引用契约补上的那几种的卡：和 `GlossaryTerm` 同形，种类是全部的 `RefKind`。 */
export type RefCard = Omit<GlossaryTerm, 'kind'> & { kind: RefKind };

export interface Glossary {
  terms: GlossaryTerm[];
  /** Tags someone can give right now (a 读 socket is lit for these). */
  supplied: Tag[];
  /** What each doctrine and building puts on (带) and reads (读), by `doctrine.<id>` /
   *  `facility.<id>` (skills, traits and items carry theirs in the view). */
  carries: Record<string, { writes: Tag[]; reads: Tag[] }>;
  /** Each revealed tile's tags and reactions (tiles with none are left out). */
  tiles: TileInfo[];
  /** 引用契约补上的种类（资源、学说、敌人、装备、特质、技能……）和局面里的东西（队员、候选人、
   *  小队、街区、格子）指路的卡；迁到引用契约之前和 `terms` 分开放。按 `Ref.term` 查卡时两边都查。 */
  more?: RefCard[];
}

/** The numbers from engine/content/balance.json that the web shows in its own text. */
/** The board's size and the HQ's column and row (engine `balance.json` `board`). */
export interface BoardSize {
  w: number;
  h: number;
  hq: [number, number];
}

export interface Balance {
  board: BoardSize;
  /** 血瓶：做一瓶花的药品、喝一瓶回的血、进小地图默认带几瓶（#288）。 */
  potion_medicine: number;
  potion_heal: number;
  potion_carry: number;
  /** 小地图背包几格（血瓶和每种道具各占一格）。 */
  bag_slots: number;
  /** 镇上一个人列出他最近知道的几件事（见闻）。 */
  lore_shown: number;
  surge_interval: number;
  tide_horizon: number;
  trust_policy: number;
  contiguity_trust: number;
  contiguity_output_bp: number;
  former_bonus_bp: number;
  housing_capacity: number;
  warden_max: number;
  warden_route_win: number;
  warden_counter_restore: number;
  warden_counter_restore_clinic: number;
  storage_cap: Resources;
  org_perks: { archive: number[] };
  /** Members per squad. */
  squad_size: number;
}

export interface ContentView {
  tags: TagDef[];
  professions: { id: string; name: string; icon: string }[];
  facilities: unknown[];
  stats: [string, string][];
  skills: SkillView[];
  classes: [string, string, string][];
  policies: { id: string; name: string; desc: string }[];
  rift_kinds: { id: string; name: string; icon: string; resident: string }[];
  /** 街区色板：街区的 `color` 是这里的编号；`rgb` 是 `#rrggbb`。 */
  district_colors: { id: string; name: string; rgb: string }[];
  /** 小地图道具（`kits.json`）：在家花 `cost` 做一件；`reach` 是投掷距离。 */
  kits: { id: string; cost: Record<string, number>; reach: number; use: SkirmishKit['use'] }[];
}

export type Command =
  | { cmd: 'choose_map'; index: number }
  /** 出击: `repeat` false goes once (出击一趟), true keeps going round (循环出击; no anchors clears it). */
  | { cmd: 'sortie'; squad: number; anchors: number[]; repeat: boolean }
  /** 召回: the trip under way comes back, then the squad stays home with no route. */
  | { cmd: 'recall'; squad: number }
  | { cmd: 'assault'; squad: number }
  | { cmd: 'set_squad'; squad: number; members: number[] }
  | { cmd: 'arrange'; squad: number; op: number; slot: number }
  | { cmd: 'fit'; host: number; op: number }
  | { cmd: 'garrison'; op: number; tile: number | null }
  | { cmd: 'claim'; tile: number; garrison?: number }
  | { cmd: 'build'; tile: number; facility: string | null }
  | { cmd: 'set_formal'; district: number; on: boolean }
  | { cmd: 'zone'; tile: number; district: number }
  /** 街区换主色（色板编号），只是外观。 */
  | { cmd: 'paint_district'; district: number; color: number }
  | { cmd: 'move_building'; from: number; to: number }
  | { cmd: 'auto_layout'; district: number }
  | { cmd: 'pin_building'; tile: number; on: boolean }
  | { cmd: 'store_building'; tile: number }
  | { cmd: 'upgrade_building'; tile: number }
  | { cmd: 'place_building'; tile: number; facility: string }
  | { cmd: 'counter'; tile: number }
  | { cmd: 'abandon'; tile: number }
  | { cmd: 'set_dial'; tile: number; dial: Dial }
  | { cmd: 'hire'; candidate: number }
  | { cmd: 'dismiss'; candidate: number }
  | { cmd: 'customize'; district: number; profession: string; class: string | null; lock: string | null; rarity: number | null }
  | { cmd: 'retire'; op: number }
  | { cmd: 'set_policy'; district: number; policy: string | null }
  | { cmd: 'set_priority'; district: number; priority: string[] }
  | { cmd: 'set_rule'; rule: string; on: boolean }
  | { cmd: 'set_gambits'; op: number; gambits: Gambit[] }
  | { cmd: 'equip'; op: number; item: string | null }
  | { cmd: 'seal'; item: string; on: boolean }
  /** 工坊造一件装备（放进仓库），拆掉仓库里的一件换零件。 */
  | { cmd: 'craft'; item: string }
  | { cmd: 'dismantle'; item: string }
  | { cmd: 'lock'; op: number; locked: boolean }
  | { cmd: 'carry'; op?: number; traits?: string[] }
  | { cmd: 'research' }
  | { cmd: 'reroll' }
  | { cmd: 'claim_task'; task: string }
  | { cmd: 'pick_doctrine'; doctrine: string }
  | { cmd: 'archive'; doctrine: string; on: boolean }
  | { cmd: 'upgrade'; track: string }
  | { cmd: 'collapse' }
  | { cmd: 'heal'; op: number; hp?: number }
  | { cmd: 'heal_all'; squad?: number }
  | { cmd: 'set_med_line'; on: boolean; below_pct: number; reserve: number }
  | { cmd: 'found_department'; department: string }
  /** 暂停、恢复这张图（#257）。 */
  | { cmd: 'pause' }
  | { cmd: 'resume' }
  /** 点收信箱里的一件（#260）。 */
  | { cmd: 'claim_parcel'; parcel: number }
  /** 从任务板出发（#259）：闲着的人、仓库里装备的实体编号。 */
  | { cmd: 'start_mission'; mission: string; people: number[]; items: number[]; potions?: number; kit?: [string, number][] }
  /** 自动打完正在做的任务（有小地图就一路走向最近的一组）。 */
  | { cmd: 'mission_fight' }
  /** 任务的小地图（#288）：从第几个入口进门、走到一格、撤出。 */
  | { cmd: 'mission_enter'; entrance: number }
  | { cmd: 'mission_walk'; cell: number }
  | { cmd: 'mission_leave' }
  | { cmd: 'sweep'; squad: number; tile: number; potions?: number; kit?: [string, number][] }
  | { cmd: 'travel'; squad: number; tile: number }
  | { cmd: 'brew'; n: number }
  | { cmd: 'mission_heal'; op?: number }
  | { cmd: 'mission_wait' }
  /** 在家做道具（`kits.json`）；小地图里用背包里的一件：治疗类给 `op`，投掷类投向 `cell`。 */
  | { cmd: 'make_kit'; item: string; n: number }
  | { cmd: 'mission_use'; item: string; op?: number; cell?: number }
  | { cmd: 'mission_talk'; group: number }
  | { cmd: 'mission_trade'; group: number; item: string; buy: boolean }
  | { cmd: 'mission_build'; shell: string; cell: number }
  | { cmd: 'mission_shoot'; group: number };

/** 任务板（#259，引擎 `MissionsView`）：板上的任务和正在做的那个。 */
export interface MissionsView {
  board: MissionView[];
  /** `sweep`：这一趟是小队进家地图上这一格清剿（不是任务板上的任务，打完人直接回小队）。 */
  /** `place`：在一个能反复进的地点里（据点、小镇、地下城），撤出叫“离开”。 */
  on?: { id: string; name: string; steps: number; people: string[]; skirmish?: SkirmishView; sweep?: number; place?: boolean };
  /** 家地图上现在能进去清剿的格子（写了小地图、看得见、还没占）。 */
  /** `revisit`：能反复进的地点（据点、小镇、地下城），`name` 是它小地图的地名。 */
  sweeps?: { tile: number; label: string; groups: number; name: string; revisit: boolean; level: number; yields?: Resources }[];
  /** 做成过的任务 id。 */
  done?: string[];
}

/** 任务的小地图（#288，引擎 `SkirmishView`）：格子按行，小队站的格子，敌人组，队员的伤。 */
export interface SkirmishView {
  w: number;
  h: number;
  ground: ('floor' | 'wall' | 'entrance')[];
  /** 每一格的地形 id（`terrains.json`），空串是没有；整张图没地形时不写。 */
  terrain?: string[];
  /** 这张图上有的地形：开打时双方（`both`）、站在上面的一方（`own`）开场挂几层什么标签。 */
  terrains?: { id: string; both: [Ref, number][]; own: [Ref, number][]; light?: number }[];
  /** 敌人之间打过的仗：第几步、哪两组（下标）、谁赢了、赢的组在哪。 */
  brawls?: { step: number; a: number; b: number; winner: number; label: string }[];
  /** 每一格亮不亮（路灯、点起来的光）；整张图都不亮时不写。 */
  lit?: boolean[];
  at: number | null;
  steps: number;
  entrances: { cell: number; label: string }[];
  groups: {
    cell: number;
    label: string;
    alive: boolean;
    alert: number;
    /** 行为标签：巡逻、追猎、掠食（守点不写）。 */
    act?: 'patrol' | 'hunt' | 'prey' | 'lightseek' | 'swarm' | 'wander';
    /** 改走法的标签：怕光、快、慢。 */
    mods?: ('lightfear' | 'fast' | 'slow')[];
    /** 属于哪家；不同家的组挨上会互打。 */
    /** 阵营标签的词条；`foe` 是和小队敌对（挨上就打）。 */
    faction?: Ref;
    foe: boolean;
    /** 听见哪一格打起来了，正朝那里走。 */
    heard?: { cell: number; label: string };
    /** 被惊动了、正在追小队。 */
    roused?: boolean;
    /** 被闪光弹晃住了，这一回合不动。 */
    stunned?: boolean;
    foes: Ref[];
    /** 组里每个人的角色定义 id（人物页按它开）；`foes` 只收有词条的，这里一个不漏。 */
    defs: string[];
    /** 每个敌人现在的生命、满生命和攻击（和 `foes` 一一对应；和别家互打留下的伤已扣掉，没了的是 0）。 */
    stats?: { hp: number; max: number; atk: number }[];
    approach?: { cell: number; label: string; steps: number };
    /** 名字（镇上的人有自己的名字，别的组是第一个敌人的名字）。 */
    name: string;
    /** 身上的标签：职业、爱好、性格、阵营、这一趟得到的（通缉、气头上）。 */
    tags?: Ref[];
    /** 他知道的镇上的事（见闻），按知道的先后，每条写着是看见的还是听谁说的。 */
    lore?: string[];
    /** 开的店：卖什么、收什么、多少钱，`ok` 是现在做得成。 */
    shop?: { sells: SkirmishWare[]; buys: SkirmishWare[] };
    /** 小队挨着他，能说话、交易。 */
    beside?: boolean;
    /** 能对他做的事，头一个是主要的（交易、攻击或说话）。 */
    acts?: ('shoot' | 'trade' | 'attack' | 'talk')[];
    /** 远程打几格（没有远程不写）：小队走进这么近、中间没墙挡就开打。 */
    reach?: number;
  }[];
  party: { name: string; class: string; hp: number; max: number; down: boolean; id: number }[];
  /** 带进来还没喝的血瓶（`mission_heal`，一瓶回 `balance.potion_heal`，倒下的人喝不了）。 */
  potions: number;
  /** 背包里带进来的道具（`kits.json`）。 */
  kit?: SkirmishKit[];
  /** 扔在地上还在起作用的道具（诱饵、地雷、毒雾），`until` 是到第几回合为止（没有是一直在）。 */
  marks?: { item: string; cell: number; label: string; until?: number }[];
  /** 这一趟打掉的组掉的战利品，离开时带回家。 */
  loot?: Resources;
  last_fight?: { label: string; step: number; groups: number; won: boolean };
  /** 这一趟镇上发生的事（人和人的互动、说的话、交易），已经写成句子。 */
  chatter?: { step: number; text: string }[];
  /** 据点里盖好的屋子：占的格子、屋里的家具（营地道具 id）。 */
  shells?: { id: string; name: string; cells: number[]; label: string; furniture: string[] }[];
  /** 据点能盖的屋子：占几格、花多少、家里的钱够不够；每样家具摆进去每小时入账多少。 */
  plans?: { id: string; name: string; w: number; h: number; cost: Resources; ok: boolean; yields: [string, Resources][] }[];
  /** 照现在的摆法，离开后每小时给家里的账本入账多少（据点）。 */
  yields?: Resources;
  /** 小队的远程打几格（没人会远程不写）。 */
  reach?: number;
}

/** 店里的一样货：卖（`sells`）的花家里的钱，收（`buys`）的从这一趟的战利品里卖。 */
export interface SkirmishWare {
  item: string;
  name: string;
  price: Resources;
  ok: boolean;
}

/** 背包里的一种道具：几件、投掷距离、怎么用（`use.t` 是种类）。 */
export interface SkirmishKit {
  id: string;
  n: number;
  reach: number;
  on_cell: boolean;
  use:
    | { t: 'heal'; hp: number }
    | { t: 'flash'; reach: number; turns: number }
    | { t: 'decoy'; turns: number }
    | { t: 'mine'; tags: [string, number][] }
    | { t: 'fog'; terrain: string; turns: number }
    | { t: 'wall' }
    | { t: 'fire'; reach: number }
    | { t: 'watch'; reach: number; tags: [string, number][] }
    | { t: 'tent'; hp: number };
}

/** 小地图走路预演（引擎 `WalkPreview`）：依次走进的格子，在第几格挨上敌人停下开打。 */
export interface WalkPreview {
  ok: boolean;
  path: number[];
  fight_at?: number;
  /** 走到第几格有敌人被惊动、停下来（没打）。 */
  roused_at?: number;
  /** 每走一格以后各组站的格子（图上没有会走的敌人时没有）。 */
  foes?: number[][];
}

/** 任务板上的一个任务（引擎 `MissionView`）。 */
export interface MissionView {
  id: string;
  name: string;
  desc: string;
  level: number;
  party_max: number;
  items_max: number;
  /** 小地图大约要走几步。 */
  steps: number;
  reward: Resources;
  rescue: Ref[];
  /** 有小地图（能带血瓶进去）。 */
  small_map: boolean;
  waves: Ref[][];
}

/** 信箱里的一件（#260）：人、东西、资源，点收才入账（引擎 `ParcelView`）。 */
export interface ParcelView {
  id: number;
  at: number;
  people: string[];
  items: Ref[];
  resources: Resources;
}
