//! View models out: everything a client needs to draw, already decided. Clients never compute rules;
//! they render these and send commands back.

use crate::client::refs::{self, Ref};
use crate::data::board;
use crate::data::refs::RefKind;
use crate::data::sentence::When;
use crate::data::{balance, content, Gambit, OrgPerks, Res, ResRole, Resources, Stat, Tag};
use crate::kernel::geom::Cell;
use crate::mech::attrs::sourced_skills;
use crate::mech::economy;
use crate::mech::operative::{self, Derived, RARITY_NAMES};
use crate::mech::query::{Built, Post};
use crate::mech::sim::{self, CycleResults};
use crate::mech::state::*;
use crate::mech::world;
use crate::t;
use serde::Serialize;
use std::collections::BTreeMap;

/// A view block that belongs to a system an unlock may keep closed (`mech::unlocks`): left out of
/// the JSON while closed, and holding an empty value for Rust readers then (`Deref`). Open, it
/// serialises exactly as the value would, so a game with everything open has the same view.
#[derive(Clone, Debug, Default)]
pub struct Gated<T> {
    value: T,
    open: bool,
}

impl<T: Default> Gated<T> {
    /// The block, built only when its system is open.
    pub fn new(open: bool, f: impl FnOnce() -> T) -> Self {
        if open {
            Gated { value: f(), open }
        } else {
            Gated {
                value: T::default(),
                open,
            }
        }
    }
}

impl<T> Gated<T> {
    pub fn is_open(&self) -> bool {
        self.open
    }
    /// For `skip_serializing_if`.
    pub fn closed(&self) -> bool {
        !self.open
    }
}

impl<T> std::ops::Deref for Gated<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.value
    }
}

impl<'a, T> IntoIterator for &'a Gated<Vec<T>> {
    type Item = &'a T;
    type IntoIter = std::slice::Iter<'a, T>;
    fn into_iter(self) -> Self::IntoIter {
        self.value.iter()
    }
}

impl<T: Serialize> Serialize for Gated<T> {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.value.serialize(s)
    }
}

/// A closed unlock the player is working toward (`mech::unlocks::next`).
#[derive(Serialize, Clone, Debug)]
pub struct NextView {
    pub id: String,
    /// 引用：解锁。
    pub r#ref: Ref,
    pub hint: String,
    /// The condition as a short phrase ("占下 3 格").
    pub cond: String,
    pub have: i32,
    pub need: i32,
}

#[derive(Serialize)]
pub struct TraitView {
    pub id: String,
    /// 引用（docs/ref-contract.md）：特质。
    pub r#ref: Ref,
    pub desc: String,
    pub reads: Vec<Tag>,
    pub writes: Vec<Tag>,
    pub exp: bool,
}

#[derive(Serialize)]
pub struct SkillView {
    pub id: String,
    /// 引用：技能。
    pub r#ref: Ref,
    pub passive: bool,
    pub desc: String,
    pub reads: Vec<Tag>,
    pub writes: Vec<Tag>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trigger: Option<&'static str>,
    /// 引用：这个技能是哪样装进来的东西给的；自己的技能没有。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<Ref>,
}

fn skill_view(s: &crate::data::SkillDef, from: Option<Ref>) -> SkillView {
    SkillView {
        id: s.id.clone(),
        r#ref: refs::of(RefKind::Skill, &s.id),
        passive: s.passive(),
        desc: s.desc.clone(),
        reads: s.reads(),
        writes: s.writes(),
        trigger: trigger_of(s),
        from,
    }
}

/// The moment a passive skill answers, under the ids the clients already know.
fn trigger_of(s: &crate::data::SkillDef) -> Option<&'static str> {
    match s.rule.when {
        When::AllyTargeted => Some("ally_targeted"),
        When::AllyHit => Some("ally_hit"),
        When::TagLanded => Some("tag_applied"),
        When::AllyLowHp => Some("ally_low_hp"),
        When::TagConsumed => Some("tag_consumed"),
        _ => None,
    }
}

#[derive(Serialize)]
pub struct GrowingView {
    pub id: String,
    /// 引用：正在长的特质。
    pub r#ref: Ref,
    pub hint: String,
    pub have: i32,
    pub need: i32,
}

#[derive(Serialize)]
pub struct ItemView {
    pub id: String,
    /// 引用：装备。
    pub r#ref: Ref,
    pub rarity: i32,
    pub desc: String,
    pub reads: Vec<Tag>,
    pub writes: Vec<Tag>,
}

/// 工坊：能造的装备和拆装备换回的东西。
#[derive(Serialize, Default)]
pub struct CraftsView {
    pub recipes: Vec<RecipeView>,
    /// 拆一件装备换回多少（有能造装备的建筑时才能拆）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub salvage: Option<Resources>,
}

#[derive(Serialize)]
pub struct RecipeView {
    pub item: ItemView,
    /// 在哪座建筑造（名字）。
    /// 引用：造它的建筑。
    pub facility_ref: Ref,
    pub cost: Resources,
    pub affordable: bool,
}

#[derive(Serialize)]
pub struct OpView {
    pub id: u32,
    /// 引用：这名队员。
    pub r#ref: Ref,
    pub class: String,
    /// 引用：职阶。
    pub class_ref: Ref,
    pub side: String,
    pub front: bool,
    pub rarity: u8,
    pub rarity_name: &'static str,
    pub origin: String,
    pub stats: Vec<i32>,
    pub derived: Derived,
    pub traits: Vec<TraitView>,
    pub growing: Vec<GrowingView>,
    pub skills: Vec<SkillView>,
    pub gambits: Vec<Gambit>,
    pub assignment: Post,
    pub status: String,
    /// Current health (`mech::medic`); shown for every operative, the heal preview only once
    /// healing is open.
    pub health: HealthView,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub equipment: Option<ItemView>,
    /// 引用：装在它槽里的人（能出战又能装配的，`Cycle::ride`）。没有就不输出。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub riders: Vec<Ref>,
    /// 它能装到别人身上（定义上有“可装配”块）。不能就不输出。
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub fittable: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub special: Option<String>,
    /// 引用：特别队员（是的话）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub special_ref: Option<Ref>,
    pub locked: bool,
    /// 带走: how many traits they would keep if carried into the next cycle (0: a special, who
    /// follows the organisation anyway).
    pub carry_cap: usize,
    pub reads: Vec<Tag>,
    pub writes: Vec<Tag>,
    /// 别处给它、它实际带着的（`mech::carry`：装着的东西向上给的、条令从组织向下给的、同层
    /// 给的），各带来源。没有就不输出。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub given: Vec<GivenView>,
}

/// 别处给的一样东西（`mech::carry::Carried`）：一个类别标签、几层状态标签或一条被动，从哪来。
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct GivenView {
    /// 引用：给它的那个东西（装备、条令……）。
    pub from: Ref,
    /// 从哪个方向来：`below` 装在它身上的，`above` 它所在的容器链上的，`beside` 同层的。
    pub way: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cat: Option<String>,
    /// 类别标签的名字（`cat.<id>.name`；没有就是它的 id）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cat_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tag: Option<Tag>,
    #[serde(skip_serializing_if = "is_zero_i32")]
    pub n: i32,
    /// 一条被动：它读和写的标签。
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub passive: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub reads: Vec<Tag>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub writes: Vec<Tag>,
}

fn is_zero_u32(v: &u32) -> bool {
    *v == 0
}

fn is_zero_i32(v: &i32) -> bool {
    *v == 0
}

/// What `id` carries from elsewhere, with where each comes from (`mech::carry::received`).
pub fn given_view(state: &GameState, id: crate::kernel::entity::EntityId) -> Vec<GivenView> {
    use crate::data::defs::Gift;
    use crate::mech::carry::Dir;
    state
        .cycle
        .received(id)
        .into_iter()
        .map(|c| {
            let def = state.cycle.def_of(c.from);
            // A person gives as who they are; a thing as its kind.
            let from = match state.cycle.operative(c.from.0) {
                Some(o) => refs::get(state, RefKind::Op, o.id.0),
                None => refs::of_def(def).unwrap_or_else(|| refs::of(RefKind::Equip, def)),
            };
            let mut v = GivenView {
                from,
                way: match c.dir {
                    Dir::Below => "below",
                    Dir::Above => "above",
                    Dir::Beside => "beside",
                    Dir::Foes => "foes",
                },
                cat: None,
                cat_name: None,
                tag: None,
                n: 0,
                passive: false,
                reads: vec![],
                writes: vec![],
            };
            match c.gift {
                Gift::Cat(t) => {
                    let key = format!("cat.{t}.name");
                    v.cat_name = Some(if crate::l10n::has(&key) {
                        t!(&key)
                    } else {
                        t.clone()
                    });
                    v.cat = Some(t.clone());
                }
                Gift::Stacks(t, n) => {
                    v.tag = Some(*t);
                    v.n = *n;
                }
                Gift::Passive(s) => {
                    v.passive = true;
                    v.reads = s.reads();
                    v.writes = s.writes();
                }
            }
            v
        })
        .collect()
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct HealthView {
    pub hp: i32,
    pub max: i32,
    pub down: bool,
    /// Seconds until a downed operative stands up by themselves (none while still out).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub up_in: Option<i64>,
    /// Out on a trip: `hp` is their health when it is back.
    pub away: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub heal: Option<HealView>,
    /// Tags they carry into the next route fight (maps that carry tags only).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub carried: Vec<CarriedTag>,
}

/// 一格上别处给来的一个地块标签和给它的那座建筑。
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct PlotMarkView {
    pub id: &'static str,
    /// 名字（`plot.<id>.name`）。
    pub name: String,
    /// 给它的建筑站在哪一格。
    pub from_tile: Cell,
    /// 引用：那一格。
    pub from_tile_ref: Ref,
    /// 引用：给它的建筑的种类。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<Ref>,
    /// 读它的守城行（来潮打到这一格时它起什么作用）。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rows: Vec<DefendRowView>,
}

/// 读地块标签 `mark` 的守城行（范围光环读的一方，`DefendRow::mark`）。
pub fn mark_rows(state: &GameState, mark: &str) -> Vec<DefendRowView> {
    crate::mech::reactions::rows(&state.cycle, crate::data::Occasion::Defend)
        .filter(|r| {
            matches!(&r.row, crate::data::ReactionRow::Defend(p)
                if p.mark.as_deref() == Some(mark))
        })
        .filter_map(defend_row_view)
        .collect()
}

/// [`PlotMarkView`]s of tile `i`.
fn given_marks_view(state: &GameState, i: Cell) -> Vec<PlotMarkView> {
    let cy = &state.cycle;
    cy.given_marks(i)
        .into_iter()
        .map(|(m, t)| PlotMarkView {
            id: m,
            name: content()
                .plot_mark(m)
                .map_or_else(|| m.to_string(), |d| d.name.clone()),
            from_tile: t,
            from_tile_ref: refs::of(RefKind::Tile, t),
            from: cy.building_entity(t).and_then(|b| refs::of_def(&b.def)),
            rows: mark_rows(state, m),
        })
        .collect()
}

/// 不是人、能出战的我们的一样东西（能随队的建筑）：在小队里，或站在自己的格子上。
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct UnitView {
    /// 实体编号（命令里的 `op`）。
    pub id: u32,
    /// 引用：它的种类（定义）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub r#ref: Option<Ref>,
    pub def: String,
    pub name: String,
    pub icon: String,
    /// 站在哪一格上（在小队里时是给它留着的原位；原位没了就没有）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tile: Option<Cell>,
    /// 在哪支小队里。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub squad: Option<u32>,
    /// 装备槽里装着的（装备 id），和它的引用。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item_ref: Option<Ref>,
    /// 能摆进小队（`Cycle::marches`：有可出战块，自己的或从下面传上来的标签里有“可行进”）。
    pub marches: bool,
    pub health: HealthView,
    /// 别处给的、实际带着的（`mech::carry`），各带来源。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub given: Vec<GivenView>,
}

/// [`UnitView`]s: what stands in a squad without a persona, then what stands on a tile of ours
/// with a gear slot and can fight, in board order.
fn units_view(state: &GameState) -> Vec<UnitView> {
    let cy = &state.cycle;
    let in_squads = cy
        .squads()
        .flat_map(|s| cy.members(s.id).map(move |m| (m, Some(s.id))))
        .filter(|(m, _)| cy.operative(*m).is_none())
        .map(|(m, squad)| {
            // Its place kept on a tile of ours, if it still is.
            let home = cy
                .fighter(m)
                .and_then(|e| e.state.home)
                .and_then(|h| cy.tile_of(h.container));
            (m, squad, home)
        });
    let on_tiles = cy
        .owned_tiles()
        .filter_map(|t| cy.building_entity(t).map(|b| (b, t)))
        .filter(|(b, _)| {
            content()
                .def(&b.def)
                .is_some_and(|d| d.fighter.is_some() && d.gear_slots() > 0)
        })
        .map(|(b, t)| (b.id.0, None, Some(t)));
    in_squads
        .chain(on_tiles)
        .filter_map(|(id, squad, tile)| {
            let e = cy.fighter(id)?;
            let item = cy.equipment(e).map(String::from);
            Some(UnitView {
                id,
                r#ref: refs::of_def(&e.def),
                def: e.def.clone(),
                name: crate::mech::unit::name(e).render(),
                icon: content()
                    .def(&e.def)
                    .map(|d| d.icon.clone())
                    .unwrap_or_default(),
                tile,
                squad,
                item_ref: item.as_deref().map(|i| refs::of(RefKind::Equip, i)),
                item,
                marches: cy.marches(e),
                health: health_view(state, e),
                given: given_view(state, e.id),
            })
        })
        .collect()
}

/// A lingering tag an operative carries, with its stacks.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct CarriedTag {
    pub id: String,
    /// 引用：标签。
    pub r#ref: Ref,
    pub n: i32,
}

/// What healing this operative would cost now (`mech::medic::heal_plan`).
pub use crate::mech::medic::{HealPlan as HealView, HealStep};

/// 用药线 settings.
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct MedLineView {
    pub on: bool,
    pub below_pct: i32,
    pub reserve: i64,
    /// The rule skipped a heal for lack of medicine since it last healed.
    pub short: bool,
    /// 在家休养: what anyone at home (or walking their own ground) gets back each hour of the
    /// map's pace, in basis points of max HP (`Pace::rest_bp`; 0 is no rest).
    pub rest_bp: i64,
}

#[derive(Serialize)]
pub struct CandidateView {
    pub id: u32,
    /// 引用：这名候选人。
    pub r#ref: Ref,
    pub source: String,
    pub arrived: i64,
    pub op: OpView,
    pub cost: i64,
    /// 旧人重逢: someone left behind in an earlier cycle (`Org::old_faces`).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub familiar: bool,
}

#[derive(Serialize)]
pub struct RiftView {
    pub kind: String,
    /// 引用：裂隙的种类。
    pub r#ref: Ref,
    pub resident: String,
    pub dial: Dial,
    pub residents: i32,
    pub talent_pct: i32,
}

#[derive(Serialize)]
pub struct TileView {
    pub i: Cell,
    /// 引用：这一格。
    pub r#ref: Ref,
    pub terrain: &'static str,
    pub ring: i32,
    pub revealed: bool,
    pub owned: bool,
    pub warden: i32,
    pub alert: bool,
    pub claimable: bool,
    /// 飞地: claimable with no ground of ours next to it. What claiming it costs (the price
    /// with the distance surcharge, `mech::cost::claim_price_at`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enclave_price: Option<Resources>,
    pub border: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub district: Option<u16>,
    /// 引用：所在街区。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub district_ref: Option<Ref>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub usage_state: Option<UsageState>,
    /// 引用：上面的建筑（是建筑时）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub usage_ref: Option<Ref>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frozen: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub garrison: Option<u32>,
    /// 引用：驻守的队员。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub garrison_ref: Option<Ref>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rift: Option<RiftView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub special: Option<SpecialKind>,
    pub special_done: bool,
    pub natives: i32,
    /// 巢穴强度 in percent (100 = as the ring says).
    pub danger_pct: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_surge: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub surge_source: Option<Cell>,
    /// 来潮预报 `tide` 里这一格下一场真打（没跳过）的那场从哪边入场；裂隙从本格入场（`here`）。
    /// 只有现在边界上自己的格子才有；不计入会话的 `view_sha`（`View::for_digest`）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub surge_direction: Option<SurgeDirection>,
    /// 守城时入场：下次来潮打到这一格时，哪几座建筑带着类别标签入场、各给什么（边界上自己的格子
    /// 才有）。预报里这一格有真打的一场，就是那一场开战时的名单（来潮预演已经把它们算进去）；
    /// 没有，就按现在的局面算（没告急的格子才有）。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub muster: Vec<MusterView>,
    /// 守城时撑哪几格：这一格的建筑在来潮打到哪些格子时入场、给什么（`muster` 反过来读：自己那格
    /// 和四邻里边界上自己的格子，同一类超过上限没轮上的不算）。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub holds: Vec<HoldView>,
    pub enemies: Vec<Vec<EnemyBrief>>,
    pub squads: Vec<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub workers: Option<(i32, i32)>,
    /// 曾是民居。
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub former_housing: bool,
    /// 引用：曾经的用途（是建筑时）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub former_ref: Option<Ref>,
    /// 建筑升级: where the building on this tile of ours stands (absent when it has no levels).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub upgrade: Option<BuildingLevelView>,
    /// 邻格联动 this tile's building gets from its neighbours.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<LinkView>,
    /// 钉子: 自动摆放 leaves the building on this tile where it is.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub pinned: bool,
    /// 原位留着：这一格的建筑在小队里（`View::units` 里的编号），回来前这一格不能盖别的。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kept_for: Option<u32>,
    /// 别处给这一格的地块标签（范围光环：建筑往几格之内给的），各带是谁给的；占领、迷雾另有
    /// `owned`、`revealed`。揭开了的格子才有。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub given_marks: Vec<PlotMarkView>,
    /// 有事要管（`client::matters`）：这一格眼下要玩家管的事，和底部待办条同一份来源。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub matters: Vec<crate::client::matters::MatterView>,
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum UsageState {
    None,
    Housing,
}

impl TileView {
    pub fn usage_id(&self) -> &str {
        self.usage_ref.as_ref().map(|r| r.id.as_str()).unwrap_or(
            if self.usage_state == Some(UsageState::Housing) {
                crate::data::hooks::HOUSING
            } else {
                "none"
            },
        )
    }

    pub fn former_id(&self) -> Option<&str> {
        self.former_ref
            .as_ref()
            .map(|r| r.id.as_str())
            .or(self.former_housing.then_some(crate::data::hooks::HOUSING))
    }
}

/// 守城时入场的一行（反应表的守城行）：哪个类别标签、开场给什么、做什么。
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct DefendRowView {
    /// 反应 id；词条是 `term`。
    pub id: String,
    /// 引用：这一行反应。
    pub r#ref: Ref,
    /// 建筑带的、碰上这一行的归属类标签（读地块标签的行没有）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tag: Option<String>,
    /// 引用：入场的标签。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tag_ref: Option<Ref>,
    /// 范围光环读的一方：被打的那一格要带的地块标签（`plot.<id>.name` 是名字）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mark: Option<String>,
    /// 地块标签的名字。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mark_name: Option<String>,
    /// 开场给的状态标签、层数、给哪一边（`defenders` 守军各一份，`foes` 来犯的敌人各一份）；
    /// 只做事的行（回血、多拿残骸）没有。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gives: Option<DefendGiftView>,
    /// 效果，带现在的数（词条里这一行的效果）。
    pub effects: Vec<String>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct DefendGiftView {
    pub tag: String,
    pub n: i32,
    pub to: crate::data::DefendTo,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SurgeDirection {
    North,
    East,
    South,
    West,
    Here,
}

impl SurgeDirection {
    fn from_source(tile: Cell, source: Cell) -> Option<Self> {
        let (x, y) = board::xy(tile);
        let (sx, sy) = board::xy(source);
        match (sx - x, sy - y) {
            (0, -1) => Some(Self::North),
            (1, 0) => Some(Self::East),
            (0, 1) => Some(Self::South),
            (-1, 0) => Some(Self::West),
            (0, 0) => Some(Self::Here),
            _ => None,
        }
    }
}

/// 守城时入场：来潮打到这一格时入场的一座建筑和它碰上的一行（`mech::field::muster`）。
#[derive(Serialize, Clone, Debug)]
pub struct MusterView {
    /// 建筑在哪一格。
    pub tile: Cell,
    /// 引用：建筑所在的格子。
    pub tile_ref: Ref,
    pub facility: String,
    /// 引用：建筑。
    pub facility_ref: Ref,
    pub row: DefendRowView,
}

/// 守城时撑的一格：这座建筑在来潮打到 `tile` 时入场，碰上 `row`（`MusterView` 反过来）。
#[derive(Serialize, Clone, Debug)]
pub struct HoldView {
    /// 被打的那一格。
    pub tile: Cell,
    /// 引用：撑住的格子。
    pub tile_ref: Ref,
    pub row: DefendRowView,
}

pub fn defend_row_view(r: &crate::data::ReactionDef) -> Option<DefendRowView> {
    let crate::data::ReactionRow::Defend(p) = &r.row else {
        return None;
    };
    Some(DefendRowView {
        id: r.id.clone(),
        r#ref: refs::of(RefKind::Reaction, &r.id),
        tag_ref: p.tag.map(|t| refs::of(RefKind::Tag, t.id())),
        tag: p.tag.map(|t| t.id().to_string()),
        mark: p.mark.clone(),
        mark_name: p.mark.as_deref().map(|m| {
            content()
                .plot_mark(m)
                .map_or_else(|| m.to_string(), |d| d.name.clone())
        }),
        gives: p.give.map(|g| DefendGiftView {
            tag: g.tag.id().to_string(),
            n: g.n,
            to: g.to,
        }),
        effects: crate::client::glossary::defend_effects(p),
    })
}

/// Whether facility `id` gives the plot mark `mark` to the tiles around (范围光环).
fn gives_mark(id: &str, mark: &str) -> bool {
    content()
        .def(id)
        .is_some_and(|d| d.gives_around(mark).is_some())
}

/// 来潮入场的建筑（地块详情的“守城时入场”，文字版同一份）。
fn muster_view(muster: &[crate::mech::state::Muster]) -> Vec<MusterView> {
    muster
        .iter()
        .filter_map(|m| {
            Some(MusterView {
                tile: m.tile,
                tile_ref: refs::of(RefKind::Tile, m.tile),
                facility_ref: refs::of(RefKind::Facility, &m.facility.id),
                facility: m.facility.id.clone(),
                row: defend_row_view(m.row)?,
            })
        })
        .collect()
}

/// 把每格的 `muster` 反过来记到入场的建筑那一格上（`holds`），按被打的格子编号的顺序。
fn set_holds(tiles: &mut [TileView]) {
    let mut holds: BTreeMap<Cell, Vec<HoldView>> = BTreeMap::new();
    for tv in &*tiles {
        for m in &tv.muster {
            holds.entry(m.tile).or_default().push(HoldView {
                tile: tv.i,
                tile_ref: tv.r#ref.clone(),
                row: m.row.clone(),
            });
        }
    }
    for tv in tiles {
        tv.holds = holds.remove(&tv.i).unwrap_or_default();
    }
}

#[derive(Serialize, Clone)]
pub struct LinkView {
    /// The neighbour that causes it.
    pub near: Cell,
    /// 引用：邻格。
    pub near_ref: Ref,
    /// That neighbour's category, by name.
    /// 引用：邻格的类别标签。
    pub category_ref: Ref,
    /// Output change in percent (negative: a mild drag).
    pub pct: i32,
}

fn building_level(state: &GameState, i: Cell) -> Option<BuildingLevelView> {
    use crate::mech::layout::{next_level, Step};
    let cy = &state.cycle;
    let up = crate::mech::layout::table(cy);
    let step = next_level(cy, i);
    if step == Step::None {
        return None;
    }
    let level = cy.building_level(i);
    let pct = |l: i32| (crate::mech::layout::level_bp(cy, l) / 100) as i32;
    let cost = up.costs.get(level as usize - 1).cloned();
    Some(BuildingLevelView {
        level,
        max: up.costs.len() as i32 + 1,
        affordable: matches!(&step, Step::Ready(c) if crate::mech::ledger::balance(cy).covers(c)),
        needs_tier: match step {
            Step::NeedsTier(n) => Some(n),
            _ => None,
        },
        pct: pct(level),
        next_pct: if cost.is_some() {
            pct(level + 1)
        } else {
            pct(level)
        },
        cost,
    })
}

#[derive(Serialize, Clone)]
pub struct BuildingLevelView {
    pub level: i32,
    pub max: i32,
    /// The next level's price (absent at the top level).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost: Option<Resources>,
    pub affordable: bool,
    /// The tier of the building's category the district still has to reach first.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub needs_tier: Option<usize>,
    /// Output bonus now and at the next level, in percent.
    pub pct: i32,
    pub next_pct: i32,
}

#[derive(Serialize, Clone)]
pub struct EnemyBrief {
    pub id: String,
    /// 引用：这种敌人。
    pub r#ref: Ref,
    pub writes: Vec<Tag>,
    /// 哪一族（词条 `kin.<id>`）和族名。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kin: Option<String>,
    /// 引用：族。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kin_ref: Option<Ref>,
    /// 自己独有的规则（核心的），一条一句，带现在的数。族的规则在族的词条卡上。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<String>,
}

#[derive(Serialize)]
pub struct TalentView {
    pub prof: String,
    /// 引用：职业。
    pub r#ref: Ref,
    pub workers: i32,
    pub jobs: i32,
    pub pct: i32,
    pub rate: i32,
    pub eta_hours: Option<i32>,
    pub instructors: i32,
}

#[derive(Serialize)]
pub struct PolicyOption {
    pub id: String,
    /// 引用：政策。
    pub r#ref: Ref,
    pub desc: String,
    pub available: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// 街区专精 of one category in a district (`mech::reactions`).
#[derive(Serialize)]
pub struct SpecialtyView {
    pub id: String,
    /// 引用：专精的类别标签。
    pub r#ref: Ref,
    /// Buildings counted (one on a plot that used to be the same counts twice).
    pub count: i32,
    pub tier: usize,
    /// The count the next tier asks for.
    pub next: Option<i32>,
    pub output_bp: i32,
    pub trust: i32,
    /// How much stronger the district's militia stands, in percent.
    pub militia_pct: i32,
}

#[derive(Serialize)]
pub struct DistrictView {
    pub id: u16,
    /// 引用：这个街区。
    pub r#ref: Ref,
    pub tiles: Vec<Cell>,
    pub owned: usize,
    pub total: usize,
    pub contiguous: bool,
    /// 正式街区; false: 边街 (no policy, no talent, `mech::zoning`).
    pub formal: bool,
    /// 主色：街区色板（内容数据的 `district_colors`）里的编号；改色是 `paint_district`。
    pub color: u16,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub specialty: Vec<SpecialtyView>,
    pub trust: i32,
    pub trust_target: i32,
    pub trust_factors: Vec<(String, i32)>,
    pub population: i32,
    pub housing: i32,
    pub unhoused: i32,
    pub employed: i32,
    pub militia: i32,
    pub volunteers: i32,
    pub talent: Vec<TalentView>,
    pub training_bp: i32,
    pub policy: Option<String>,
    /// 引用：定下的政策。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub policy_ref: Option<Ref>,
    pub policy_unlocked: bool,
    #[serde(skip_serializing_if = "Gated::closed")]
    pub policy_options: Gated<Vec<PolicyOption>>,
    pub priority: Vec<String>,
    pub flavor: TraitView,
    /// Residents gained per hour x100 right now (0 when housing is full).
    pub growth_x100: i32,
    #[serde(skip_serializing_if = "Gated::closed")]
    pub customize: Gated<CustomizeView>,
}

/// 定制招募 for one district (docs/ideas.md): what can be ordered here and what it costs.
#[derive(Serialize, Default)]
pub struct CustomizeView {
    pub unlocked: bool,
    /// Why it is not open yet; empty once open.
    pub hint: String,
    /// Residents: base order, mixed class, locked trait, rarity floor (N/R/SR/SSR).
    pub base: i32,
    pub class_cost: i32,
    pub lock_cost: i32,
    pub rarity_cost: [i32; 4],
    /// Professions working here (any number), and whether each can train someone.
    pub options: Vec<CustomizeOption>,
}

#[derive(Serialize)]
pub struct CustomizeOption {
    pub prof: String,
    /// 引用：职业。
    pub prof_ref: Ref,
    pub workers: i32,
    pub ok: bool,
    pub reason: Option<String>,
    pub classes: Vec<CustomizeClass>,
}

#[derive(Serialize)]
pub struct CustomizeClass {
    pub id: String,
    /// 引用：职阶。
    pub r#ref: Ref,
    pub mixed: bool,
    pub ok: bool,
    pub reason: Option<String>,
    /// Traits that can be locked (empty for classes with fixed traits).
    pub traits: Vec<TraitView>,
}

fn customize_view(state: &GameState, dc: &economy::DistrictCalc) -> CustomizeView {
    let c = content();
    let b = balance();
    let unlocked = crate::mech::roster::customize_unlocked(state);
    let workers = |p: &str| dc.workers.get(p).copied().unwrap_or(0);
    let class_entry = |id: &str, mixed: bool, reason: Option<String>| {
        let cl = &c.classes[id];
        CustomizeClass {
            id: id.into(),
            r#ref: refs::of(RefKind::Class, id),
            mixed,
            ok: reason.is_none(),
            reason,
            traits: if cl.fixed_traits.is_empty() {
                cl.trait_pool.iter().map(|t| trait_view(t, false)).collect()
            } else {
                vec![]
            },
        }
    };
    let options = c
        .professions
        .iter()
        .filter(|p| workers(&p.id) > 0)
        .map(|p| {
            let mut classes = vec![class_entry(&p.class, false, None)];
            for m in c.mixed.iter().filter(|m| m.a == p.id || m.b == p.id) {
                let other = if m.a == p.id { &m.b } else { &m.a };
                let reason = (!economy::customize_enough(dc, other)).then(|| {
                    let on = c
                        .profession(other)
                        .map(|x| x.name.clone())
                        .unwrap_or_default();
                    t!(
                        "view.customize.need_partner",
                        prof = on,
                        n = b.customize_base
                    )
                });
                classes.push(class_entry(&m.class, true, reason));
            }
            let ok = economy::customize_enough(dc, &p.id);
            CustomizeOption {
                prof: p.id.clone(),
                prof_ref: refs::of(RefKind::Profession, &p.id),
                workers: workers(&p.id),
                ok,
                reason: (!ok).then(|| t!("view.customize.need_workers", n = b.customize_base)),
                classes,
            }
        })
        .collect();
    CustomizeView {
        unlocked,
        hint: if unlocked {
            String::new()
        } else {
            t!("view.customize.locked")
        },
        base: b.customize_base,
        class_cost: b.customize_class,
        lock_cost: b.customize_lock,
        rarity_cost: b.customize_rarity,
        options,
    }
}

/// 路过: one pass row of the reaction table that went off on a trip, and where.
#[derive(Serialize, Clone, Debug)]
pub struct PassedView {
    pub tile: Cell,
    /// 引用：格子。
    pub tile_ref: Ref,
    /// The reaction row id (its glossary card is `reaction.<id>`).
    pub id: String,
    /// 引用：这一行反应。
    pub r#ref: Ref,
}

#[derive(Serialize)]
pub struct TripView {
    /// The trip as walks and fights in time (`routes::segments`): what the board plays back,
    /// and the moments the codex files each fight's reactions by.
    pub segments: Vec<crate::mech::routes::Segment>,
    pub start: i64,
    pub end: i64,
    pub outcome: crate::mech::battle::report::Outcome,
    pub walked: Vec<Cell>,
    pub results: Vec<TileResultView>,
    pub loot: Resources,
    /// 引用：掉落的装备，和 `drops` 对齐。
    pub drops_refs: Vec<Ref>,
    /// Where the squad turned back because the next fight is not a sure win.
    pub stopped: Option<StopView>,
    /// A hard fight (`assault`).
    pub forced: bool,
    /// Only walked owned ground.
    pub patrol: bool,
    /// Owned medical buildings passed that healed the squad.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub healed_at: Vec<Cell>,
    /// 路过: what the buildings of ours on the way gave (the pass rows that went off), in walking
    /// order.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub passed: Vec<PassedView>,
    /// 暗轨调防: seconds on top of this trip to get the squad to its outpost.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deploy_secs: Option<i64>,
    /// This trip is a one-off (出击 1 趟), not a lap of the standing route.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub once: bool,
    /// 战报诊断 of the fight it stopped at or lost (阶段 6).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diagnosis: Option<crate::client::api::Diagnosis>,
}

#[derive(Serialize)]
pub struct StopView {
    pub tile: Cell,
    /// 引用：停下的格子。
    pub tile_ref: Ref,
    /// How the fight there would end (the squad did not fight it).
    pub outcome: Option<crate::mech::battle::report::Outcome>,
    pub report: Option<u32>,
    /// At full health the squad would win it: it stopped for lack of HP.
    pub low_hp: bool,
}

#[derive(Serialize)]
pub struct TileResultView {
    pub tile: Cell,
    /// 引用：格子。
    pub tile_ref: Ref,
    pub outcome: crate::mech::battle::report::Outcome,
    pub report: Option<u32>,
}

#[derive(Serialize)]
pub struct SquadView {
    pub id: u32,
    /// 引用：这支小队。
    pub r#ref: Ref,
    /// In lineup order (slot order).
    pub members: Vec<u32>,
    /// The six lineup places, slot by slot (`column × 2 + row`: front row first in each column),
    /// with who stands there.
    pub cells: Vec<Option<u32>>,
    pub route: Vec<Cell>,
    pub running: Option<TripView>,
    pub last: Option<TripView>,
    pub trips: u32,
    pub deepest: i32,
    /// A hard fight is ordered for the next trip.
    pub force: bool,
    /// A hard fight can be ordered now: none ordered yet, a route for the next trip and someone to
    /// go on it (`squads::assault_ready`).
    pub assault: bool,
    /// `route` is a one-off (出击 1 趟): waiting to go, or the trip under way. Its standing
    /// route, if any, is `loop_route` and is taken up again when it is back.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub once: bool,
    /// The anchors `route` was set by (`Command::Sortie`); the tiles between were filled in.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub anchors: Vec<Cell>,
    /// The standing route (循环出击) and its anchors, when `route` is a one-off.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub loop_route: Vec<Cell>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub loop_anchors: Vec<Cell>,
    /// 出击 1 趟 waiting for the trip under way to be back (`Squad::once` while out): its route.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub queued: Vec<Cell>,
    /// 在家等: why the squad stays at home with a route to walk (it sets out by itself after).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wait: Option<WaitView>,
    /// 环线 put away while the ground it comes back to is in alert (`Squad::parked`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub parked: Vec<Cell>,
    /// 世界地图上站的格（`mech::travel`，#447）：没走过是总部格。
    pub at: Cell,
    /// 在世界地图上走：还要走的路（第一格是现在站的）、走进下一格的时刻、每格几秒。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub walk: Option<WalkView>,
    /// 每小时净产出 of the standing route, from its laps run ahead (`api::laps_ahead`): loot less
    /// the medicine the 用药线 spends on the squad, per hour of real time x100 (scrap, parts,
    /// intel, crystal, medicine), waits for the downed counted in. Absent without a standing route.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub net_per_hour: Option<Vec<i64>>,
    /// 整圈耗药超标: the medicine stock pays for only this many more laps of the route
    /// (`LapsPreview::med_laps_left`). Absent when it holds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub med_laps_left: Option<u32>,
    /// 回来后生效: the lineup set while the squad is out, taken up when it is back
    /// (`Squad::pending`), in lineup order; `members` is the lineup it is out with.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pending: Option<Vec<u32>>,
    /// The six places of the lineup held for when it is back, as `cells`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pending_cells: Option<Vec<Option<u32>>>,
    /// 回来后生效的换装: changes to what someone carries held for when the squad is back
    /// (`Squad::refits`), in the order they will be done.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub refits: Vec<HeldRefitView>,
    /// 别处给这支小队、它实际带着的（`mech::carry`，比如队员向上两层给的），各带来源。没有就不
    /// 输出（正式内容里现在没有给到小队这一层的东西）。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub given: Vec<GivenView>,
}

/// One change to what someone carries held for when a squad is back (`HeldRefit`): `kind` is
/// `equip` (put on `item`), `off` (take off what it carries) or `fit` (`op` goes into the slot).
#[derive(Serialize)]
pub struct HeldRefitView {
    pub host: u32,
    /// 引用：要换装的那位。
    pub host_ref: Ref,
    pub kind: &'static str,
    /// 引用：要换上的装备（`equip`）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item_ref: Option<Ref>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub op: Option<u32>,
    /// 引用：要装进槽里的队员（`fit`）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub op_ref: Option<Ref>,
}

fn held_refit_view(state: &GameState, h: &crate::mech::state::HeldRefit) -> HeldRefitView {
    use crate::mech::state::HeldRefit;
    let (kind, item_ref, op) = match h {
        HeldRefit::Equip { item: Some(it), .. } => ("equip", refs::of_def(it), None),
        HeldRefit::Equip { item: None, .. } => ("off", None, None),
        HeldRefit::Fit { op, .. } => ("fit", None, Some(*op)),
    };
    HeldRefitView {
        host: h.host(),
        host_ref: refs::get(state, RefKind::Op, h.host()),
        kind,
        item_ref,
        op,
        op_ref: op.map(|o| refs::get(state, RefKind::Op, o)),
    }
}

/// The six lineup places with who stands in each.
fn cells_of(spots: &[crate::mech::state::Spot]) -> Vec<Option<u32>> {
    (0..crate::mech::query::LINEUP.tiles() as u16)
        .map(|k| spots.iter().find(|s| s.slot == k).map(|s| s.op))
        .collect()
}

/// The route a squad view shows: the one-off under way or waiting to go, else the standing route.
struct Shown {
    route: Vec<Cell>,
    anchors: Vec<Cell>,
    once: bool,
}

fn route_of(s: &crate::mech::state::Squad) -> Shown {
    let once = s
        .trip
        .as_ref()
        .and_then(|t| t.once.as_ref())
        .or(s.once.as_ref());
    match once {
        Some(l) => Shown {
            route: l.route.clone(),
            anchors: l.anchors.clone(),
            once: true,
        },
        None => Shown {
            route: s.route.clone(),
            anchors: s.anchors.clone(),
            once: false,
        },
    }
}

/// Why a squad stays at home (`Squad::wait`).
#[derive(Serialize, Clone, Debug)]
pub struct WaitView {
    pub kind: crate::mech::state::WaitKind,
    /// Who it waits for.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub op: Option<u32>,
    /// 引用：在等的队员。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub op_ref: Option<Ref>,
    pub text: String,
}

pub fn wait_view(state: &GameState, w: &crate::mech::state::Wait) -> WaitView {
    use crate::mech::state::WaitKind;
    let name =
        w.op.and_then(|id| state.op(id))
            .map(|o| RefKind::Op.mark(o.id.0, &o.persona().name.render()));
    let text = match (w.kind, name) {
        (WaitKind::Hurt, Some(name)) => t!(
            "view.squad.wait_hurt",
            name = name,
            pct = state.org.med_line.below_pct
        ),
        _ => t!("view.squad.wait_down"),
    };
    WaitView {
        kind: w.kind,
        op: w.op,
        op_ref: w.op.map(|o| refs::get(state, RefKind::Op, o)),
        text,
    }
}

/// A department (`departments.json`): founded or not, and how far along its condition is.
#[derive(Serialize, Clone, Debug)]
pub struct DepartmentView {
    pub id: String,
    /// 引用：部门。
    pub r#ref: Ref,
    pub desc: String,
    pub founded: bool,
    /// The condition is met (founding may still wait for materials).
    pub ready: bool,
    /// Founding it now would be accepted.
    pub can_found: bool,
    pub cond: String,
    pub have: i32,
    pub need: i32,
    pub cost: Resources,
    /// False while what it stands for is not built yet (it grants nothing).
    pub wired: bool,
}

/// The departments the player can see (each one's `shown_after` is open), in file order.
pub fn departments_view(state: &GameState) -> Vec<DepartmentView> {
    use crate::mech::unlocks;
    content()
        .departments
        .departments
        .iter()
        .filter(|d| unlocks::department_shown(state, d))
        .map(|d| {
            let founded = state.org.departments.contains(&d.id);
            let (have, need) = if founded {
                (1, 1)
            } else {
                unlocks::department_progress(state, d)
            };
            DepartmentView {
                id: d.id.clone(),
                r#ref: refs::of(RefKind::Department, &d.id),
                desc: d.desc.clone(),
                founded,
                ready: founded || have >= need,
                can_found: state.cycle.phase == Phase::Active
                    && unlocks::department_check(state, &d.id).is_ok(),
                cond: cond_text(unlocks::department_when(state, d)),
                have,
                need,
                cost: d.cost.clone(),
                wired: d.wired,
            }
        })
        .collect()
}

#[derive(Serialize)]
pub struct FacilityOption {
    pub id: String,
    /// 引用：建筑。
    pub r#ref: Ref,
    pub kind: crate::data::FacilityKind,
    /// 类别 name (what a district's specialty counts), if it has one.
    /// 引用：类别标签。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category_ref: Option<Ref>,
    pub profession: Option<String>,
    /// 引用：上工的职业。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profession_ref: Option<Ref>,
    pub jobs: i32,
    pub power: i32,
    /// What the next one costs (`mech::cost::build_price`: the base cost grows with each one
    /// already standing).
    pub cost: Resources,
    /// How many stand on owned tiles.
    pub built: u32,
    pub desc: String,
    pub visible: bool,
    pub affordable: bool,
    /// 守城时入场给什么：建在边界格上或挨着边界格（上下左右）时，来潮打到那一格它带着类别标签
    /// 入场碰上的行（反应表的守城行）。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub defend: Vec<DefendRowView>,
}

#[derive(Serialize)]
pub struct TideView {
    pub t: i64,
    pub tile: Cell,
    /// 引用：格子。
    pub tile_ref: Ref,
    pub held: bool,
    pub lost_wave: Option<u8>,
    pub total_waves: u8,
    pub warden_before: i32,
    pub warden_after: i32,
    pub source: Cell,
    /// 引用：来潮从哪一格来。
    pub source_ref: Ref,
    pub skipped: bool,
    /// 这一场开战时入场的建筑（预演里记下的，`muster` 用）。
    #[serde(skip)]
    muster: Vec<crate::mech::state::Muster>,
}

impl TideView {
    /// 预报里真打的几场（告急跳过的不算）。
    pub(super) fn attacks(entries: &[Self]) -> impl Iterator<Item = &Self> {
        entries.iter().filter(|e| !e.skipped)
    }
}

#[derive(Serialize)]
pub struct PendingView {
    pub kind: &'static str,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tile: Option<Cell>,
    /// 引用：格子。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tile_ref: Option<Ref>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub op: Option<u32>,
    /// 引用：队员。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub op_ref: Option<Ref>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub candidate: Option<u32>,
    /// 引用：候选人。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub candidate_ref: Option<Ref>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub district: Option<u16>,
    /// 引用：街区。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub district_ref: Option<Ref>,
    /// 折叠行（`alert_more`、`defend_more`）：这一种的全部格子，连同另列出来的前几件（`client::matters::bar`）。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tiles: Vec<Cell>,
}

#[derive(Serialize)]
pub struct SpecialView {
    pub id: String,
    /// 引用：特别队员。
    pub r#ref: Ref,
    pub side: String,
    pub rule: String,
    pub hint: String,
    pub have: i32,
    pub need: i32,
    pub met: bool,
    pub recruited: bool,
    pub icon: String,
}

#[derive(Serialize)]
pub struct RuleView {
    pub id: String,
    /// 引用：规章。
    pub r#ref: Ref,
    pub desc: String,
    pub on: bool,
}

#[derive(Serialize)]
pub struct PerkView {
    pub level: u32,
    pub text: String,
    pub unlocked: bool,
}

/// A finished cycle: the saved summary and its climate's name.
#[derive(Serialize)]
pub struct HistoryView {
    #[serde(flatten)]
    pub summary: CycleSummary,
    /// 引用：那一轮的局面修正。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub modifier_ref: Option<Ref>,
}

#[derive(Serialize)]
pub struct OrgView {
    pub level: u32,
    pub exp: i64,
    pub next: Option<i64>,
    pub cycles: u32,
    #[serde(skip_serializing_if = "Gated::closed")]
    pub rules: Gated<Vec<RuleView>>,
    pub specials: Vec<SpecialView>,
    #[serde(skip_serializing_if = "Gated::closed")]
    pub perks: Gated<Vec<PerkView>>,
    pub history: Vec<HistoryView>,
    /// 并成一行的更早几轮（#246）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub earlier: Option<crate::mech::state::EarlierCycles>,
    pub sealed_slots: usize,
    /// 带走: who is marked to go into the next cycle, and the traits they keep.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub carry: Option<CarryView>,
    /// The operative carried in from the last cycle (their id on this cycle's roster).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub carried: Option<u32>,
}

#[derive(Serialize)]
pub struct CarryView {
    pub op: u32,
    /// 引用：带走的队员。
    pub op_ref: Ref,
    /// Trait ids kept.
    pub traits: Vec<String>,
    /// 引用：带走的特质，和 `traits` 对齐。
    pub trait_refs: Vec<Ref>,
}

#[derive(Serialize)]
pub struct TaskView {
    pub id: String,
    /// 引用：见习任务。
    pub r#ref: Ref,
    pub group: String,
    pub desc: String,
    pub reward: Resources,
    pub done: bool,
}

#[derive(Serialize, Default)]
pub struct TasksView {
    pub open: Vec<TaskView>,
    pub claimed: usize,
    pub total: usize,
}

pub fn tasks_view(state: &GameState) -> TasksView {
    TasksView {
        open: crate::mech::tasks::open(state)
            .into_iter()
            .map(|t| TaskView {
                id: t.id.clone(),
                r#ref: refs::of(RefKind::Task, &t.id),
                group: t.group.clone(),
                desc: t.desc.clone(),
                reward: t.reward.clone(),
                done: crate::mech::tasks::done(state, t),
            })
            .collect(),
        claimed: state.org.tasks_done.len(),
        total: content().tasks.len(),
    }
}

#[derive(Serialize)]
pub struct DoctrineView {
    pub id: String,
    /// 引用：学说。
    pub r#ref: Ref,
    pub rarity: i32,
    pub desc: String,
    pub held: bool,
    pub archived: bool,
    /// Never held before (codex).
    pub new: bool,
    /// Names of held doctrines this one wires into.
    /// 引用：`links_held` 那几条学说，对齐。
    pub links_held_refs: Vec<Ref>,
}

#[derive(Serialize)]
pub struct CodexEntry {
    pub id: String,
    /// 引用：这一行反应。
    pub r#ref: Ref,
    /// Shown only once seen; "？？？" before.
    pub a: TagChip,
    pub b: TagChip,
    pub seen: bool,
    /// Effect text once seen, hint before.
    pub text: String,
    pub total: u32,
    pub this_cycle: u32,
}

#[derive(Serialize, Clone, Debug)]
pub struct TagChip {
    pub id: String,
    /// 引用：标签。
    pub r#ref: Ref,
}

#[derive(Serialize, Default)]
pub struct ResearchView {
    pub cost: i64,
    /// Price rise per draw.
    pub step: i64,
    /// Scrap for 换一批, and whether there is anything else to draw.
    pub reroll_cost: i64,
    pub reroll_ok: bool,
    pub affordable: bool,
    /// Doctrines still drawable this cycle.
    pub left: usize,
    /// The next ring whose doctrines join the pool once a tile of it is owned, and how many.
    pub unlock_ring: Option<i32>,
    pub unlock_count: usize,
    pub offers: Vec<DoctrineView>,
    pub held: Vec<DoctrineView>,
    pub archive: Vec<DoctrineView>,
    pub archive_slots: usize,
    /// The 知识库: every doctrine ever researched, to pick what the next cycle brings.
    pub library: Vec<DoctrineView>,
    /// Whether the reaction table is switched on (the hub doctrine is held).
    pub reactions_on: bool,
    pub codex: Vec<CodexEntry>,
    /// How much of the battle table (战斗里) has been set off, the base rows and the ones research
    /// added counted apart (the codex's head: 战斗里已发现 a/b；研究加的已发现 c/d).
    pub found: CodexTally,
    pub known: usize,
    pub total: usize,
}

/// Rows of this cycle's battle table seen at least once (ever, `Org::codex`) out of all of them:
/// the base table, and the second-stage rows research added.
#[derive(Serialize, Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct CodexTally {
    pub found: usize,
    pub total: usize,
    pub research_found: usize,
    pub research_total: usize,
}

pub fn codex_tally(state: &GameState) -> CodexTally {
    let mut x = CodexTally::default();
    for r in crate::mech::reactions::rows(&state.cycle, crate::data::Occasion::Target) {
        let seen = state.org.codex.get(&r.id).copied().unwrap_or(0) > 0;
        let (found, total) = if r.by_research() {
            (&mut x.research_found, &mut x.research_total)
        } else {
            (&mut x.found, &mut x.total)
        };
        *total += 1;
        *found += seen as usize;
    }
    x
}

pub(crate) fn tag_chip(t: crate::data::Tag) -> TagChip {
    TagChip {
        id: format!("{:?}", t).to_lowercase(),
        r#ref: refs::of(RefKind::Tag, t.id()),
    }
}

pub fn research_view(state: &GameState) -> ResearchView {
    let c = content();
    let cy = &state.cycle;
    let active = cy.phase == Phase::Active;
    let dv = |id: &String| -> Option<DoctrineView> {
        let d = c.doctrine(id)?;
        Some(DoctrineView {
            id: d.id.clone(),
            r#ref: refs::of(RefKind::Doctrine, &d.id),
            links_held_refs: d
                .links
                .iter()
                .filter(|l| cy.holds_doctrine(l))
                .filter(|l| c.doctrine(l).is_some())
                .map(|l| refs::of(RefKind::Doctrine, l))
                .collect(),
            rarity: d.rarity,
            desc: d.desc_said(),
            held: cy.holds_doctrine(&d.id),
            archived: state.org.archive.contains(&d.id),
            new: !state.org.known_doctrines.contains(&d.id),
        })
    };
    let cost = crate::mech::doctrine::research_cost(state);
    ResearchView {
        cost,
        step: balance().research_step,
        reroll_cost: crate::mech::doctrine::reroll_cost(state),
        reroll_ok: active && crate::mech::doctrine::can_reroll(state).is_ok(),
        affordable: active
            && crate::mech::ledger::balance(cy)[Res::with(ResRole::Research)] >= cost,
        left: if active {
            crate::mech::doctrine::pool(state).len()
        } else {
            0
        },
        unlock_ring: crate::mech::doctrine::next_unlock(state).map(|x| x.0),
        unlock_count: crate::mech::doctrine::next_unlock(state)
            .map(|x| x.1)
            .unwrap_or(0),
        offers: cy.research_offers.iter().filter_map(dv).collect(),
        held: cy.doctrines().filter_map(|d| dv(&d.to_string())).collect(),
        archive: state.org.archive.iter().filter_map(dv).collect(),
        archive_slots: crate::mech::doctrine::archive_slots(state),
        library: state.org.known_doctrines.iter().filter_map(dv).collect(),
        reactions_on: cy.holds_doctrine(crate::mech::doctrine::hub()),
        codex: c
            .pairs()
            .map(|(r, a, b)| {
                let total = state.org.codex.get(&r.id).copied().unwrap_or(0);
                let seen = total > 0;
                CodexEntry {
                    id: r.id.clone(),
                    r#ref: refs::get(state, RefKind::Reaction, &r.id),
                    a: tag_chip(a),
                    b: tag_chip(b),
                    seen,
                    text: if seen { r.desc_said() } else { r.hint.clone() },
                    total,
                    this_cycle: cy.reactions.get(&r.id).copied().unwrap_or(0),
                }
            })
            .collect(),
        found: codex_tally(state),
        known: state.org.known_doctrines.len(),
        total: c.doctrines.len(),
    }
}

/// 军械: one track, its level and what the next press does.
#[derive(Serialize, Clone, Debug)]
pub struct ArmoryView {
    pub id: String,
    /// 引用：军械。
    pub r#ref: Ref,
    pub desc: String,
    pub target: crate::data::ArmoryTarget,
    pub level: i32,
    pub breaks: i32,
    pub max: i32,
    /// Levels between breakthroughs.
    pub every: i32,
    /// "level", "breakthrough" or "maxed".
    pub next: String,
    pub cost: Resources,
    pub affordable: bool,
    /// The track's bonus now and after the next step, in percent above the base (HP, attack).
    pub hp_pct: i64,
    pub atk_pct: i64,
    pub next_hp_pct: i64,
    pub next_atk_pct: i64,
}

pub fn armory_view(state: &GameState) -> Vec<ArmoryView> {
    use crate::mech::armory::{mult_bp, next, stepped, track, Next};
    let cy = &state.cycle;
    let active = cy.phase == Phase::Active;
    content()
        .armory
        .iter()
        .map(|d| {
            let t = track(&cy.armory, &d.id);
            let (kind, cost) = match next(d, &t) {
                Next::Level(c) => ("level", c),
                Next::Breakthrough(c) => ("breakthrough", c),
                Next::Maxed => ("maxed", Resources::default()),
            };
            let (hp, atk) = mult_bp(d, &t);
            let (nh, na) = mult_bp(d, &stepped(d, &t));
            ArmoryView {
                id: d.id.clone(),
                r#ref: refs::of(RefKind::Armory, &d.id),

                desc: d.desc.clone(),
                target: d.target,
                level: t.level,
                breaks: t.breaks,
                max: d.max,
                every: d.every,
                next: kind.to_string(),
                affordable: active
                    && kind != "maxed"
                    && crate::mech::ledger::balance(cy).covers(&cost),
                cost,
                hp_pct: (hp - 10_000) / 100,
                atk_pct: (atk - 10_000) / 100,
                next_hp_pct: (nh - 10_000) / 100,
                next_atk_pct: (na - 10_000) / 100,
            }
        })
        .collect()
}

#[derive(Serialize)]
pub struct PreviewView {
    pub index: usize,
    pub modifier: String,
    /// 引用：局面修正。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub modifier_ref: Option<Ref>,
    pub modifier_desc: String,
    pub barriers: Vec<Cell>,
    pub rifts: i32,
    pub specials: i32,
    pub districts: i32,
}

#[derive(Serialize)]
pub struct View {
    /// 调试局（从调试场景搭的，或用过调试命令，`mech::scene`）：客户端显眼地标出来。
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub debug: bool,
    /// 这张图的棋盘（#245）：多大、总部在哪。客户端按它画格子；和 `balance.json` 的一样时
    /// 不写（客户端用那块），画面和参考轨迹里记的画面不变。
    #[serde(skip_serializing_if = "crate::data::board::is_default")]
    pub board: crate::data::board::Board,
    pub time: i64,
    pub revision: u64,
    pub phase: Phase,
    pub cycle: u32,
    pub started_at: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub modifier_desc: Option<String>,
    /// 引用：这一轮的局面修正。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub modifier_ref: Option<Ref>,
    pub previews: Vec<PreviewView>,
    pub resources: Resources,
    /// 仓库上限（`mech::economy::storage_cap`，#197：按已占最深的环扩容）。
    pub storage_cap: Resources,
    /// Income per hour x100 per resource (scrap, parts, intel, crystal, medicine).
    /// One per resource (`resources.json` order).
    pub income: Vec<i64>,
    /// 电力 (supply, demand, efficiency bp); absent while locked.
    #[serde(skip_serializing_if = "Gated::closed")]
    pub power: Gated<(i32, i32, i32)>,
    /// 威胁：来潮按统计分数变强（`mech::pressure::reading`）；absent while locked.
    #[serde(skip_serializing_if = "Gated::closed")]
    pub threat: Gated<crate::mech::pressure::Reading>,
    pub self_sufficient: bool,
    /// 这张图在运行、暂停还是逐步（`mech::errand`）；运行时不写。
    #[serde(skip_serializing_if = "MapMode::is_running")]
    pub mode: MapMode,
    /// 这一局在家（`MapDef::home`，#263）；不是家不写。
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub home: bool,
    /// 家的信箱（#260）：带回来、等点收的东西；空的不写。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub mailbox: Vec<ParcelView>,
    /// 任务板（#259）：板上的任务和正在做的那个；任务板没开、或板上没有任务也没在做时不写。
    #[serde(skip_serializing_if = "MissionsView::is_empty")]
    pub missions: MissionsView,
    pub border_count: usize,
    pub tiles: Vec<TileView>,
    pub districts: Vec<DistrictView>,
    pub squads: Vec<SquadView>,
    pub operatives: Vec<OpView>,
    /// 出门做任务、放在一边的人（不在 `operatives` 里）：小地图上点队员打开人物页时读它。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub away: Vec<OpView>,
    /// 不是人、能出战的我们的东西（`UnitView`）：小队里的，和格子上有装备槽的。小队的
    /// `members`、`cells` 里不在 `operatives` 的编号在这里查。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub units: Vec<UnitView>,
    #[serde(skip_serializing_if = "Gated::closed")]
    pub candidates: Gated<Vec<CandidateView>>,
    pub queue: usize,
    pub roster_cap: usize,
    #[serde(skip_serializing_if = "Gated::closed")]
    pub inventory: Gated<Vec<ItemView>>,
    #[serde(skip_serializing_if = "Gated::closed")]
    pub sealed: Gated<Vec<ItemView>>,
    /// 工坊造装备（`Command::Craft`）：自己地上能造装备的建筑给出的配方，和拆一件装备换回
    /// 多少（`Command::Dismantle`）。没有能造装备的建筑时为空。
    #[serde(skip_serializing_if = "Gated::closed")]
    pub crafts: Gated<CraftsView>,
    /// 库房: buildings packed up (`mech::layout`), by facility id, in the order they went in.
    /// 引用：库房里的建筑，和 `depot` 对齐。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub depot_refs: Vec<Ref>,
    #[serde(skip_serializing_if = "Gated::closed")]
    pub facilities: Gated<Vec<FacilityOption>>,
    /// The 来潮 forecast; absent while the threat block is locked.
    #[serde(skip_serializing_if = "Gated::closed")]
    pub tide: Gated<Vec<TideView>>,
    /// 预报还在算（#354）：这张视图的 `tide` 和由它推出的提醒是上一次算好的，命令之后的
    /// 新预报分几帧算完再补一张视图（`Engine::view_json_quick`）。只有网页会拿到 true。
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub tide_pending: bool,
    pub pending: Vec<PendingView>,
    pub events: Vec<EventView>,
    pub org: OrgView,
    /// 本轮成果; absent while locked.
    #[serde(skip_serializing_if = "Gated::closed")]
    pub results: Gated<CycleResults>,
    pub hire_cost: i64,
    #[serde(skip_serializing_if = "Gated::closed")]
    pub research: Gated<ResearchView>,
    #[serde(skip_serializing_if = "Gated::closed")]
    pub armory: Gated<Vec<ArmoryView>>,
    #[serde(skip_serializing_if = "Gated::closed")]
    pub tasks: Gated<TasksView>,
    #[serde(skip_serializing_if = "Gated::closed")]
    pub med_line: Gated<MedLineView>,
    /// Systems still locked (`mech::unlocks`); absent when everything is open.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub locked: Vec<crate::data::unlocks::System>,
    /// The next one or two unlocks and how far along they are; absent when everything is open.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub next: Vec<NextView>,
    /// Departments the player can see (`departments_view`).
    pub departments: Vec<DepartmentView>,
    /// What the next claim costs (`mech::cost::claim_price`); absent between cycles and while
    /// claims are free (random maps for now).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub claim_price: Option<Resources>,
    /// The part of the board a fixed map uses; absent on random maps (the whole board).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bounds: Option<Bounds>,
    /// A fixed map's pace (`data::maps::Pace`); absent on random maps.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pace: Option<crate::data::maps::Pace>,
    /// A fixed map's current one-line hint (`mech::script`); absent when there is none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<HintView>,
    /// A fixed map's current goal (`mech::script::goal`): what to do now, one line, and the tile
    /// to point at once it has been open too long. Absent when there is none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub goal: Option<GoalView>,
    /// 还藏着名字的标签和反应（"tag:<id>"、"reaction:<id>"）和替它们说的白话：只在藏名字的开局里
    /// 有（#267）。客户端碰到这样的引用，写白话，不画牌子。
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub hidden: BTreeMap<String, String>,
}

/// The hint shown now: its text and when it came up.
#[derive(Serialize, Clone, Debug)]
pub struct HintView {
    pub text: String,
    pub t: i64,
}

/// The current goal: its line, the tile it points at, since when it is open, and whether it has
/// been open too long (then the board marks `tile`).
#[derive(Serialize, Clone, Debug)]
pub struct GoalView {
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tile: Option<Cell>,
    pub since: i64,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub stalled: bool,
    /// 目标格这个目标开着以后最近一次没打下来（出击输了、停在它前面、守城丢了）：战报诊断，和
    /// 能补上的那一半标签现在谁带着。打下来以前一直挂着；没诊断出什么就没有。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub why: Option<GoalWhy>,
}

/// 目标格为什么还没拿下：一句诊断（不带“诊断：”），和一句出路。
#[derive(Serialize, Clone, Debug)]
pub struct GoalWhy {
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fix: Option<String>,
}

pub fn goal_view(state: &GameState) -> Option<GoalView> {
    crate::mech::script::goal(state).map(|g| GoalView {
        // 目标指格子写格号（方位词新玩家分不清，#267 第四轮试玩）。
        text: match g.tile {
            Some(tile) => t!(&g.key, tile = crate::data::board::said(tile)),
            None => crate::l10n::tr(&g.key),
        },
        tile: g.tile,
        since: g.since,
        stalled: g.stalled,
        why: g.tile.and_then(|tile| goal_why(state, tile, g.since)),
    })
}

/// 目标格 `tile` 在 `since` 以后最近一次没打下来的那一仗的诊断：各小队上一趟出击（输在这格或者
/// 停在这格前面），和带诊断的事件（守城）里取最晚的。
fn goal_why(state: &GameState, tile: Cell, since: i64) -> Option<GoalWhy> {
    use crate::mech::battle::report::Outcome;
    let trips = state.cycle.squads().filter_map(|s| {
        let t = s.last.as_ref().filter(|t| t.end >= since)?;
        let trouble = if t.stopped_at == Some(tile) {
            t.stop_trouble.clone()
        } else {
            t.results
                .iter()
                .find(|r| r.tile == tile && r.outcome != Outcome::Victory)
                .and_then(|r| r.trouble.clone())
        }?;
        Some((t.end, trouble))
    });
    let events = state
        .events
        .iter()
        .filter(|e| e.t >= since && e.tile == Some(tile))
        .filter_map(|e| Some((e.t, e.trouble.clone()?)));
    let (_, trouble) = trips.chain(events).max_by_key(|x| x.0)?;
    let d = crate::client::api::Diagnosis::of(state, tile, &trouble);
    Some(GoalWhy {
        text: d.body,
        fix: goal_fix(state, &trouble),
    })
}

/// 出路：诊断点名的标签（挡伤害的、挂上了没碰上的）在反应表里和谁碰；先说手上有人带的那一半和
/// 谁带着，都没人带就说缺哪个。敌人在我方身上碰出的反应，说它要的两个标签都落在同一个人身上。
fn goal_fix(state: &GameState, trouble: &crate::mech::battle::report::Trouble) -> Option<String> {
    use crate::mech::battle::report::Trouble;
    let tag = match trouble {
        Trouble::Blocked { tag, .. } | Trouble::Unused { tag, .. } => *tag,
        Trouble::FoeReaction { row, .. } => {
            let (a, b) = content().reaction(row)?.pair()?;
            return Some(t!("view.goal.why.foe", a = a.said(), b = b.said()));
        }
    };
    let mut halves: Vec<crate::data::Tag> = content()
        .pairs()
        .filter(|(r, _, _)| !r.dormant)
        .filter_map(|(_, a, b)| match (a == tag, b == tag) {
            (true, _) => Some(b),
            (_, true) => Some(a),
            _ => None,
        })
        .collect();
    halves.dedup();
    let givers = crate::mech::routine::our_givers(state);
    for &half in &halves {
        let from: Vec<_> = givers
            .iter()
            .filter(|g| g.tag == half)
            .map(|g| crate::client::routine::source(state, &g.from, g.need))
            .collect();
        if !from.is_empty() {
            let who = crate::client::routine::grouped(&from).join(&t!("glossary.sep"));
            return Some(t!("view.goal.why.has", tag = half.said(), who = who));
        }
    }
    halves
        .first()
        .map(|h| t!("view.goal.why.none", tag = h.said()))
}

pub fn hint_view(state: &GameState) -> Option<HintView> {
    crate::mech::script::current_hint(state).map(|(key, t)| HintView {
        text: crate::l10n::tr(&key),
        t,
    })
}

impl View {
    /// Whether a system's blocks and commands are shown (not locked).
    pub fn shows(&self, s: crate::data::unlocks::System) -> bool {
        !self.locked.contains(&s)
    }

    /// 会话指纹 `view_sha` 用的视图（docs/eval-interface.md）：去掉 `surge_direction`，`muster` 和
    /// `holds` 按现在的局面重算（边界上自己的、没告急的格子），和它们改读来潮预报以前一样。这几项
    /// 都从视图里已有的局面和预报 `tide` 推得出来，不多带信息；不重复计入指纹。
    /// 只有会话协议（`textui::session`，网页版不编）用它。
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn for_digest(&mut self, state: &GameState) {
        if self.tiles.is_empty() {
            return;
        }
        let calc = economy::calc(state);
        for tile in &mut self.tiles {
            tile.surge_direction = None;
            tile.muster = if tile.border && !tile.alert {
                muster_view(&crate::mech::field::muster(state, &calc, tile.i))
            } else {
                vec![]
            };
        }
        set_holds(&mut self.tiles);
    }
}

/// How many closed unlocks the view lists as next (docs/design-v2-stage3.md S3: one or two).
const NEXT_SHOWN: usize = 2;

/// A condition (`data::condition`) in words, for the unlock and department lists. The shapes the
/// content writes have their own words; anything else is said generically (`unlock.cond.other`,
/// parts of an `all` joined with `unlock.cond.and`).
fn cond_text(c: &crate::data::condition::Condition) -> String {
    use crate::data::condition::{Cmp, Condition, Qty, Whom};
    use crate::data::event::EventKind;
    use crate::data::unlocks::HOUSING;
    let building = |id: &str, housing: &str| {
        if id == HOUSING {
            t!(housing)
        } else {
            content()
                .facility(id)
                .map(|f| f.name.clone())
                .unwrap_or_else(|| id.to_string())
        }
    };
    match c {
        Condition::Always | Condition::Never => t!("unlock.cond.always"),
        Condition::All(xs) if !xs.is_empty() => xs
            .iter()
            .map(cond_text)
            .reduce(|a, b| t!("unlock.cond.and", a = a, b = b))
            .unwrap_or_default(),
        Condition::Count(x) if x.cmp == Cmp::AtLeast => {
            let key = match x.event {
                EventKind::Dispatched => "unlock.cond.done.dispatch",
                EventKind::RouteSet => "unlock.cond.done.route",
                EventKind::Claimed => "unlock.cond.done.claim",
                EventKind::Built => "unlock.cond.done.build",
                EventKind::Hired => "unlock.cond.done.hire",
                EventKind::Healed => "unlock.cond.done.heal",
                EventKind::Equipped => "unlock.cond.done.equip",
                EventKind::Rearranged => "unlock.cond.done.move",
                EventKind::AutoLaidOut => "unlock.cond.done.auto_layout",
                EventKind::Departed => "unlock.cond.done.depart",
                EventKind::MissionDone => "unlock.cond.done.mission",
                EventKind::ParcelClaimed => "unlock.cond.done.parcel",
                _ => return t!("unlock.cond.other"),
            };
            t!(key, n = x.n)
        }
        Condition::Read(r) => {
            let n = r.n;
            let tile = || r.tile.map(board::label).unwrap_or_default();
            let id = r.id.as_deref().unwrap_or_default();
            match (r.q, r.of, r.cmp) {
                (Qty::TilesOwned, None, Cmp::AtLeast) => t!("unlock.cond.own_tiles", n = n),
                (Qty::Owned, None, Cmp::AtLeast) if n == 1 => {
                    t!("unlock.cond.own_tile", tile = tile())
                }
                (Qty::Won, None, Cmp::AtLeast) if n == 1 => {
                    t!("unlock.cond.won_tile", tile = tile())
                }
                (Qty::StoppedAt, None, Cmp::AtLeast) if n == 1 => {
                    t!("unlock.cond.stopped_at", tile = tile())
                }
                (Qty::Built, None, Cmp::AtLeast) if r.id.is_some() => t!(
                    "unlock.cond.built",
                    n = n,
                    name = building(id, "unlock.cond.housing")
                ),
                (Qty::OwnedFormer, None, Cmp::AtLeast) => t!(
                    "unlock.cond.own_former",
                    n = n,
                    name = building(id, "unlock.cond.former_housing")
                ),
                (Qty::Department, None, Cmp::AtLeast) if n == 1 => t!(
                    "unlock.cond.department",
                    name = crate::l10n::tr(&format!("department.{id}.name"))
                ),
                (Qty::HpPct, Some(Whom::Roster), Cmp::Below) => t!("unlock.cond.low_hp", pct = n),
                (Qty::ResearchDraws, None, Cmp::AtLeast) => {
                    t!("unlock.cond.done.research", n = n)
                }
                (Qty::SurgesHeld, None, Cmp::AtLeast) => t!("unlock.cond.done.surge_held", n = n),
                (Qty::RouteWins, None, Cmp::AtLeast) => t!("unlock.cond.done.route_win", n = n),
                (Qty::Reactions, None, Cmp::AtLeast) => t!("unlock.cond.done.reaction", n = n),
                (Qty::ReactionKinds, None, Cmp::AtLeast) => {
                    t!("unlock.cond.done.reaction_kind", n = n)
                }
                (Qty::Formal, None, Cmp::AtLeast) => t!("unlock.cond.done.formal", n = n),
                (Qty::Policies, None, Cmp::AtLeast) => t!("unlock.cond.done.policy", n = n),
                (Qty::Levels, None, Cmp::AtLeast) => t!("unlock.cond.done.upgrade", n = n),
                (Qty::Garrisons, None, Cmp::AtLeast) => t!("unlock.cond.done.garrison", n = n),
                (Qty::Hired, None, Cmp::AtLeast) => t!("unlock.cond.done.hire", n = n),
                (Qty::Specialty, None, Cmp::AtLeast) => t!(
                    "unlock.cond.specialty",
                    name = crate::l10n::name("tag", id).render(),
                    tier = n
                ),
                (Qty::FormalTrust, None, Cmp::AtLeast) => t!("unlock.cond.trust", n = n),
                _ => t!("unlock.cond.other"),
            }
        }
        _ => t!("unlock.cond.other"),
    }
}

/// The closed unlocks to show next.
pub fn next_view(state: &GameState) -> Vec<NextView> {
    let reg = &content().unlocks;
    crate::mech::unlocks::next(state, NEXT_SHOWN)
        .into_iter()
        .filter_map(|n| {
            let d = reg.get(&n.id)?;
            Some(NextView {
                id: n.id.clone(),
                r#ref: refs::of(RefKind::Unlock, &n.id),
                hint: d.hint.clone(),
                cond: cond_text(&n.condition),
                have: n.have,
                need: n.need,
            })
        })
        .collect()
}

/// 信箱里的一件（#260）：谁、什么东西、多少资源，点收才入账。
#[derive(Clone, Debug, Serialize)]
pub struct ParcelView {
    pub id: u32,
    pub at: i64,
    /// 回来的人（名字，按出发时的顺序）。
    pub people: Vec<String>,
    /// 带回的东西。
    pub items: Vec<Ref>,
    pub resources: Resources,
}

fn mailbox_view(state: &GameState) -> Vec<ParcelView> {
    let cy = &state.cycle;
    state
        .mailbox
        .iter()
        .map(|p| {
            let (ops, things) = cy.aside(p.holds, &p.people);
            let people = ops
                .iter()
                .filter_map(|o| o.state.persona.as_ref())
                .map(|x| x.name.render())
                .collect();
            let items = things.iter().filter_map(|d| refs::of_def(d)).collect();
            ParcelView {
                id: p.id,
                at: p.at,
                people,
                items,
                resources: p.resources.clone(),
            }
        })
        .collect()
}

/// 任务板（#259）。
#[derive(Clone, Debug, Default, Serialize)]
pub struct MissionsView {
    /// 板上现在能挑的任务（正在做一个时也列着，出发会被拒绝）。
    pub board: Vec<MissionView>,
    /// 正在做的任务：哪一个、走了几步。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on: Option<MissionOnView>,
    /// 家地图上现在能进去清剿的格子（#288）。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub sweeps: Vec<SweepView>,
    /// 做成过的任务 id（网页在一趟小地图结束后据此说做成了没有）。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub done: Vec<String>,
}

impl MissionsView {
    pub fn is_empty(&self) -> bool {
        self.board.is_empty() && self.on.is_none() && self.sweeps.is_empty()
    }
}

/// 任务板上的一个任务。
#[derive(Clone, Debug, Serialize)]
pub struct MissionView {
    pub id: String,
    pub name: String,
    pub desc: String,
    pub level: i32,
    pub party_max: usize,
    pub items_max: usize,
    /// 小地图大约要走几步。
    pub steps: u32,
    /// 有小地图（能带血瓶进去）。
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub small_map: bool,
    /// 打赢带回的资源和救出来的人（职业）。
    pub reward: Resources,
    pub rescue: Vec<Ref>,
    /// 几波敌人。
    pub waves: Vec<Vec<Ref>>,
}

/// 正在做的任务。
#[derive(Clone, Debug, Serialize)]
pub struct MissionOnView {
    pub id: String,
    pub name: String,
    pub steps: u32,
    /// 出门的人（名字）。
    pub people: Vec<String>,
    /// 任务的小地图（#288，任务写了小地图时）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skirmish: Option<SkirmishView>,
    /// 在一个能反复进的地点里（据点、小镇、地下城，`Tile::revisit`）：撤出叫“离开”。
    pub place: bool,
    /// 这一趟是小队进家地图上的这一格清剿（`Command::Sweep`），不是任务板上的任务：`id` 空着，
    /// 打完人直接回小队，不进信箱。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sweep: Option<Cell>,
}

/// 小队在世界地图上走的路（`SquadView::walk`）：网页按 `next` 和 `step_secs` 在两格之间挪棋子。
#[derive(Clone, Debug, Serialize)]
pub struct WalkView {
    pub path: Vec<Cell>,
    pub next: i64,
    pub step_secs: i64,
}

/// 家地图上能进去清剿的一格（写了小地图、看得见、还没占，`Command::Sweep`）。
#[derive(Clone, Debug, Serialize)]
pub struct SweepView {
    pub tile: Cell,
    pub label: String,
    /// 几组敌人（小地图上的）。
    pub groups: usize,
    /// 小地图的地名。
    pub name: String,
    /// 能反复进的地点（据点、小镇、地下城）：打赢了这一格也不变成能占的地。
    pub revisit: bool,
    /// 这一格的等级（世界地图上离据点越远越高，#447）。
    pub level: i32,
    /// 据点：上次离开时按屋里的家具数出来的每小时入账。
    #[serde(skip_serializing_if = "Resources::is_zero")]
    pub yields: Resources,
}

/// 任务的小地图：格子、小队站在哪、还在的敌人组、能走向哪、队员的伤。
#[derive(Clone, Debug, Serialize)]
pub struct SkirmishView {
    pub w: i32,
    pub h: i32,
    /// 每一格的地面，按行：`floor`、`wall`、`entrance`。
    pub ground: Vec<&'static str>,
    /// 每一格的地形（`terrains.json` 的 id），按行；空地、墙、入口是空串。整张图没有地形时是空的。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub terrain: Vec<&'static str>,
    /// 这张图上有的地形：在那一格开打时双方（`both`）、站在上面的一方（`own`）开场挂什么。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub terrains: Vec<SkirmishTerrain>,
    /// 敌人之间打过的仗，按先后。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub brawls: Vec<SkirmishBrawl>,
    /// 每一格亮不亮（路灯、点起来的光），按行；整张图都不亮时是空的。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub lit: Vec<bool>,
    /// 小队站的格子；还没进门是 `None`。
    pub at: Option<Cell>,
    pub steps: u32,
    /// 入口（按 `MissionEnter` 的编号）。
    pub entrances: Vec<SkirmishCell>,
    pub groups: Vec<SkirmishGroupView>,
    pub party: Vec<SkirmishMember>,
    /// 带进来还没喝的血瓶（`MissionHeal`，一瓶回 `balance.potion_heal`）。
    pub potions: u32,
    /// 背包里带进来的道具（`kits.json`），按带进来的先后。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub kit: Vec<SkirmishKit>,
    /// 扔在地上还在起作用的道具（诱饵、雷、毒雾）。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub marks: Vec<SkirmishMark>,
    /// 这一趟打掉的组掉的战利品，离开时带回家。
    #[serde(skip_serializing_if = "Resources::is_zero")]
    pub loot: Resources,
    /// 上一仗：在哪一格、第几步、接上了几组、赢没赢。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_fight: Option<SkirmishFight>,
    /// 这一趟镇上发生的事，按先后。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub chatter: Vec<SkirmishChat>,
    /// 盖好的建筑外壳（据点）。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub shells: Vec<SkirmishShell>,
    /// 能盖的外壳（只有能盖房子的图上有）。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub plans: Vec<SkirmishPlan>,
    /// 照现在的摆法，离开后每小时给家里的账本入账多少（据点）。
    #[serde(skip_serializing_if = "Resources::is_zero")]
    pub yields: Resources,
    /// 小队的远程打几格（没人会远程是 0）：射程里、中间没墙挡的敌人能点它先打。
    #[serde(skip_serializing_if = "is_zero_i32")]
    pub reach: i32,
}

/// 盖好的一个建筑外壳：占哪些格、屋里摆着什么家具。
#[derive(Clone, Debug, Serialize)]
pub struct SkirmishShell {
    pub id: String,
    pub name: String,
    pub cells: Vec<Cell>,
    pub label: String,
    /// 屋里的家具（营地道具的 id）。
    pub furniture: Vec<String>,
}

/// 一种能盖的外壳：占几格、花多少、家里的钱够不够；每样家具摆进去每小时入账多少。
#[derive(Clone, Debug, Serialize)]
pub struct SkirmishPlan {
    pub id: String,
    pub name: String,
    pub w: i32,
    pub h: i32,
    pub cost: Resources,
    pub ok: bool,
    pub yields: Vec<(String, Resources)>,
}

/// 背包里的一种道具：几件、怎么用（`use` 是 `kits.json` 里的用法，`t` 是种类）。
#[derive(Clone, Debug, Serialize)]
pub struct SkirmishKit {
    pub id: String,
    pub n: u32,
    /// 投掷距离（对格子用的道具；对人用的是 0）。
    pub reach: i32,
    /// 对格子用（投掷），不是对人用。
    pub on_cell: bool,
    #[serde(rename = "use")]
    pub effect: crate::data::skirmish::KitUse,
}

/// 扔在地上的一件道具：哪一种、哪一格、到第几回合为止（0 是一直在）。
#[derive(Clone, Debug, Serialize)]
pub struct SkirmishMark {
    pub item: String,
    pub cell: Cell,
    pub label: String,
    #[serde(skip_serializing_if = "is_zero_u32")]
    pub until: u32,
}

#[derive(Clone, Debug, Serialize)]
pub struct SkirmishTerrain {
    pub id: &'static str,
    pub both: Vec<(refs::Ref, i32)>,
    pub own: Vec<(refs::Ref, i32)>,
    /// 照亮几格以内（路灯；0 是不亮）。
    #[serde(skip_serializing_if = "is_zero_i32")]
    pub light: i32,
}

/// 两组敌人互打的一仗：第几步、哪两组（`groups` 的下标）、赢的那组、打在哪一格。
#[derive(Clone, Debug, Serialize)]
pub struct SkirmishBrawl {
    pub step: u32,
    pub a: u16,
    pub b: u16,
    pub winner: u16,
    pub label: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct SkirmishCell {
    pub cell: Cell,
    pub label: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct SkirmishGroupView {
    pub cell: Cell,
    pub label: String,
    pub alive: bool,
    pub alert: i32,
    /// 行为标签（`guard` 守点、`patrol` 巡逻、`hunt` 追猎、`prey` 掠食）；守点不写。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub act: Option<&'static str>,
    /// 改走法的标签（`lightfear` 怕光、`fast` 快、`slow` 慢）。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub mods: Vec<&'static str>,
    /// 属于哪家（阵营标签的词条）；敌对的两家挨上会互打。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub faction: Option<Ref>,
    /// 和小队敌对（挨上就打）；镇上的人这类不敌对的组是 `false`。
    pub foe: bool,
    /// 听见哪一格打起来了，正朝那里走。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub heard: Option<SkirmishCell>,
    /// 被惊动了、正在追小队。
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub roused: bool,
    /// 被闪光弹晃住了，这一回合不动。
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub stunned: bool,
    pub foes: Vec<refs::Ref>,
    /// 组里每个人的角色定义 id（人物页按它开，#378）；`foes` 只收有词条的，这里一个不漏。
    pub defs: Vec<String>,
    /// 每个敌人的生命和攻击（和 `foes` 一一对应，按这一趟的强弱档算）。
    pub stats: Vec<SkirmishFoe>,
    /// 走向它：挨着它的那一格和要走几步（打掉了、没进门或走不到时没有）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub approach: Option<SkirmishStep>,
    /// 这个人的名字（镇上的人有自己的名字；别的组是第一个敌人的名字）。
    pub name: String,
    /// 身上的标签（职业、爱好、性格、阵营、这一趟得到的通缉、气头上）。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<Ref>,
    /// 他知道的镇上的事（见闻）：每条一句，写着是自己看见的还是从谁那里听说的。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub lore: Vec<String>,
    /// 开的店（挨着能交易）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shop: Option<SkirmishShop>,
    /// 小队挨着他、能说话或交易。
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub beside: bool,
    /// 能对他做的事，头一个是主要的：`shoot` 远程先打（敌对的、在小队射程里）、`trade` 交易（开店
    /// 的）、`attack` 走过去打（敌对的）、`talk` 说话（别的人）；后面是其余能做的。打掉了的没有。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub acts: Vec<&'static str>,
    /// 这一组的远程打几格（没有远程是 0）：小队走进这么近、中间没墙挡就开打。
    #[serde(skip_serializing_if = "is_zero_i32")]
    pub reach: i32,
}

/// 一家店：卖什么、收什么，各多少钱。
#[derive(Clone, Debug, Serialize)]
pub struct SkirmishShop {
    pub sells: Vec<SkirmishWare>,
    pub buys: Vec<SkirmishWare>,
}

#[derive(Clone, Debug, Serialize)]
pub struct SkirmishWare {
    pub item: String,
    pub name: String,
    pub price: Resources,
    /// 现在做得成（买：家里的钱够；卖：战利品里有）。
    pub ok: bool,
}

/// 镇上发生的一件事（人和人的互动、和小队说的话、交易），已经写成句子。
#[derive(Clone, Debug, Serialize)]
pub struct SkirmishChat {
    pub step: u32,
    pub text: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct SkirmishFoe {
    /// 现在的生命（和别家互打留下的伤扣掉以后；没了的是 0）。
    pub hp: i32,
    pub max: i32,
    pub atk: i32,
}

#[derive(Clone, Debug, Serialize)]
pub struct SkirmishStep {
    pub cell: Cell,
    pub label: String,
    pub steps: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct SkirmishMember {
    pub name: String,
    /// 职阶 id（网页按它画出门的职业服装胸像）。
    pub class: String,
    pub hp: i32,
    pub max: i32,
    pub down: bool,
    /// 编号（`MissionHeal` 的 `op`）。
    pub id: u32,
}

#[derive(Clone, Debug, Serialize)]
pub struct SkirmishFight {
    pub label: String,
    pub step: u32,
    pub groups: usize,
    pub won: bool,
}

pub fn skirmish_view(
    state: &GameState,
    sk: &crate::mech::skirmish::Skirmish,
) -> Option<SkirmishView> {
    use crate::data::skirmish::Ground;
    let map = sk.def()?;
    let g = map.grid();
    let cell = |c: Cell| SkirmishCell {
        cell: c,
        label: g.label(c),
    };
    let groups = map
        .groups
        .iter()
        .enumerate()
        .filter_map(|(k, grp)| {
            let c = crate::mech::skirmish::group_at(map, sk, k)?;
            let defs = if k < sk.crew.len() {
                crate::mech::skirmish::foe_defs(sk, k)
            } else {
                grp.foes.clone()
            };
            Some(SkirmishGroupView {
                cell: c,
                label: g.label(c),
                alive: sk.alive(k),
                alert: grp.alert,
                act: (grp.act != crate::data::skirmish::Act::Guard).then(|| grp.act.id()),
                faction: crate::mech::skirmish::faction_of(map, sk, k).map(|f| refs::tag(state, f)),
                foe: crate::mech::skirmish::foe(map, sk, k),
                mods: grp.mods.iter().map(|m| m.id()).collect(),
                heard: sk.heard(k).map(cell),
                roused: crate::mech::skirmish::roused(sk, k),
                stunned: crate::mech::skirmish::stunned(sk, k),
                foes: defs.iter().filter_map(|f| refs::of_def(f)).collect(),
                defs: defs.clone(),
                stats: defs
                    .iter()
                    .enumerate()
                    .filter(|(_, f)| refs::of_def(f).is_some())
                    .map(|(i, f)| {
                        let u = crate::mech::skirmish::foe_spec(state, sk.site, f);
                        let d = crate::mech::skirmish::foe_hurt(sk, k)
                            .get(i)
                            .copied()
                            .unwrap_or(0);
                        SkirmishFoe {
                            hp: if d < 0 { 0 } else { (u.max_hp - d).max(1) },
                            max: u.max_hp,
                            atk: u.atk,
                        }
                    })
                    .collect(),
                approach: crate::mech::skirmish::approach(map, sk, k).map(|(c, n)| SkirmishStep {
                    cell: c,
                    label: g.label(c),
                    steps: n,
                }),
                name: crate::mech::skirmish::group_name(map, k),
                tags: crate::mech::skirmish::shown_tags(map, sk, k)
                    .into_iter()
                    .map(|t| refs::tag(state, t))
                    .collect(),
                lore: crate::mech::skirmish::lore_lines(map, sk, k),
                shop: grp
                    .shop
                    .as_deref()
                    .and_then(|s| crate::data::content().town.shops.iter().find(|x| x.id == s))
                    .map(|s| {
                        let ware = |w: &crate::data::skirmish::Ware, buy: bool| SkirmishWare {
                            item: w.item.clone(),
                            name: crate::data::Res::get(&w.item).name(),
                            price: w.price.clone(),
                            ok: if buy {
                                crate::mech::ledger::covers(&state.cycle, &w.price)
                            } else {
                                sk.loot[crate::data::Res::get(&w.item)] > 0
                            },
                        };
                        SkirmishShop {
                            sells: s.sells.iter().map(|w| ware(w, true)).collect(),
                            buys: s.buys.iter().map(|w| ware(w, false)).collect(),
                        }
                    }),
                beside: crate::mech::skirmish::beside(map, sk, k),
                acts: {
                    let mut a = crate::mech::skirmish::acts(map, sk, k);
                    if crate::mech::skirmish::can_shoot(state, map, sk, k) {
                        a.insert(0, "shoot");
                    }
                    a
                },
                reach: if sk.alive(k) && crate::mech::skirmish::foe(map, sk, k) {
                    crate::mech::skirmish::group_reach(state, map, sk, k)
                } else {
                    0
                },
            })
        })
        .collect();
    let errand = state.cycle.errand.as_ref()?;
    let ops: Vec<&crate::mech::state::Operative> = if errand.squad.is_some() {
        // 清剿的小队留在小队里，不在一边。
        sk.party
            .iter()
            .filter_map(|id| state.cycle.fighter(id.0))
            .collect()
    } else {
        state.cycle.aside(errand.holds, &sk.party).0
    };
    let party = ops
        .into_iter()
        .filter_map(|o| {
            let name = o.state.persona.as_ref()?.name.render();
            let max = crate::mech::medic::max_hp(state, o);
            let h = sk.hurt.iter().find(|(i, _)| *i == o.id.0).map(|(_, h)| h);
            let (damage, down) = h.map(|h| (h.damage, h.down)).unwrap_or_default();
            Some(SkirmishMember {
                name,
                class: o.class().to_string(),
                hp: if down { 0 } else { (max - damage).max(0) },
                max,
                down,
                id: o.id.0,
            })
        })
        .collect();
    let c = crate::data::content();
    let terrain: Vec<&'static str> = (0..g.tiles() as Cell)
        .map(|i| c.terrain(map.glyph(i)).map_or("", |t| t.id.as_str()))
        .collect();
    let terrains: Vec<SkirmishTerrain> = c
        .terrains
        .iter()
        .filter(|t| terrain.contains(&t.id.as_str()))
        .map(|t| SkirmishTerrain {
            id: &t.id,
            both: t
                .both
                .iter()
                .map(|&(tag, n)| (refs::tag(state, tag), n))
                .collect(),
            own: t
                .own
                .iter()
                .map(|&(tag, n)| (refs::tag(state, tag), n))
                .collect(),
            light: t.light,
        })
        .collect();
    Some(SkirmishView {
        w: g.w,
        h: g.h,
        terrain: if terrains.is_empty() {
            Vec::new()
        } else {
            terrain
        },
        terrains,
        lit: {
            let l = crate::mech::skirmish::light_mask(map, sk);
            if l.iter().any(|&x| x) {
                l
            } else {
                Vec::new()
            }
        },
        brawls: sk
            .brawls
            .iter()
            .map(|b| SkirmishBrawl {
                step: b.step,
                a: b.at,
                b: b.with,
                winner: b.winner,
                label: crate::mech::skirmish::group_at(map, sk, b.winner as usize)
                    .map(|c| g.label(c))
                    .unwrap_or_default(),
            })
            .collect(),
        ground: (0..g.tiles() as Cell)
            .map(|i| match map.ground(i) {
                Ground::Floor => "floor",
                Ground::Wall => "wall",
                Ground::Entrance => "entrance",
            })
            .collect(),
        at: sk.at,
        steps: sk.steps,
        entrances: map.entrances().into_iter().map(cell).collect(),
        groups,
        party,
        potions: sk.potions,
        kit: sk
            .kit
            .iter()
            .filter_map(|(id, n)| {
                let k = c.kit(id)?;
                Some(SkirmishKit {
                    id: id.clone(),
                    n: *n,
                    reach: k.reach,
                    on_cell: k.effect.on_cell(),
                    effect: k.effect.clone(),
                })
            })
            .collect(),
        loot: sk.loot.clone(),
        marks: sk
            .marks
            .iter()
            .filter(|m| crate::mech::skirmish::mark_on(sk, m))
            .map(|m| SkirmishMark {
                item: m.item.clone(),
                cell: m.cell,
                label: g.label(m.cell),
                until: m.until,
            })
            .collect(),
        shells: sk
            .shells
            .iter()
            .zip(crate::mech::skirmish::furnished(map, sk))
            .map(|(sh, furniture)| {
                let cells = crate::mech::skirmish::shell_cells(map, sh);
                SkirmishShell {
                    id: sh.id.clone(),
                    name: c
                        .stronghold
                        .shells
                        .iter()
                        .find(|d| d.id == sh.id)
                        .map(|d| d.name.clone())
                        .unwrap_or_default(),
                    label: cells.first().map(|&x| g.label(x)).unwrap_or_default(),
                    cells,
                    furniture,
                }
            })
            .collect(),
        plans: if map.build {
            c.stronghold
                .shells
                .iter()
                .map(|d| SkirmishPlan {
                    id: d.id.clone(),
                    name: d.name.clone(),
                    w: d.w,
                    h: d.h,
                    cost: d.cost.clone(),
                    ok: crate::mech::ledger::covers(&state.cycle, &d.cost),
                    yields: c
                        .stronghold
                        .yields
                        .iter()
                        .filter(|y| y.shell == d.id)
                        .map(|y| (y.item.clone(), y.per_hour.clone()))
                        .collect(),
                })
                .collect()
        } else {
            Vec::new()
        },
        yields: if map.build {
            crate::mech::skirmish::keep_yield(map, sk)
        } else {
            Resources::default()
        },
        reach: crate::mech::skirmish::party_reach(state, sk),
        chatter: sk
            .chatter
            .iter()
            .map(|c| SkirmishChat {
                step: c.step,
                text: crate::mech::skirmish::chat_text(map, &sk.chatter, c),
            })
            .collect(),
        last_fight: sk.fights.last().map(|f| SkirmishFight {
            label: g.label(f.at),
            step: f.step,
            groups: f.groups.len(),
            won: f.outcome == crate::mech::battle::report::Outcome::Victory,
        }),
    })
}

fn mission_view(m: &crate::data::missions::MissionDef) -> MissionView {
    MissionView {
        id: m.id.clone(),
        name: m.name.clone(),
        desc: m.desc.clone(),
        level: m.level,
        party_max: m.party_max,
        items_max: m.items_max,
        steps: m.steps,
        small_map: m.map.is_some(),
        reward: m.reward.clone(),
        // 救出来的人按进家当的职业亮出来（NPC 写的是 `recruit_as`）。
        rescue: m
            .rescue
            .iter()
            .filter_map(|c| content().recruit_class(c).and_then(refs::of_def))
            .collect(),
        waves: m
            .waves
            .iter()
            .map(|w| w.iter().filter_map(|e| refs::of_def(e)).collect())
            .collect(),
    }
}

/// 任务板（任务开了才有）、正在做的一趟（任务或清剿）、能清剿的格子（出击开了才有）。
fn missions_view(state: &GameState, board: bool, dispatch: bool) -> MissionsView {
    let swept = state.cycle.errand.as_ref().and_then(|e| {
        let sk = e.skirmish.as_ref()?;
        let crate::mech::skirmish::Site::Tile(tile) = sk.site else {
            return None;
        };
        e.squad?;
        let t = state.cycle.tile(tile);
        let place = t.revisit;
        let name = match sk.def() {
            Some(m) if place => m.name.clone(),
            _ => t!("sweep.name", tile = board::mention(tile)),
        };
        Some(MissionOnView {
            id: String::new(),
            name,
            place,
            steps: e.steps,
            people: sk
                .party
                .iter()
                .filter_map(|id| state.cycle.fighter(id.0))
                .filter_map(|o| o.state.persona.as_ref())
                .map(|x| x.name.render())
                .collect(),
            skirmish: skirmish_view(state, sk),
            sweep: Some(tile),
        })
    });
    let on = crate::mech::missions::current(state).map(|m| {
        let e = state.cycle.errand.as_ref().unwrap();
        let (ops, _) = state.cycle.aside(e.holds, &e.party);
        MissionOnView {
            id: m.id.clone(),
            name: m.name.clone(),
            place: false,
            steps: e.steps,
            people: ops
                .iter()
                .filter_map(|o| o.state.persona.as_ref())
                .map(|x| x.name.render())
                .collect(),
            skirmish: crate::mech::missions::skirmish(state)
                .and_then(|sk| skirmish_view(state, sk)),
            sweep: None,
        }
    });
    MissionsView {
        done: state.cycle.missions_done.clone(),
        sweeps: crate::mech::missions::sweepable(state)
            .into_iter()
            .filter(|_| dispatch)
            .map(|(tile, groups)| {
                let t = state.cycle.tile(tile);
                SweepView {
                    tile,
                    label: board::label(tile),
                    groups,
                    name: t
                        .skirmish
                        .as_deref()
                        .and_then(|x| crate::data::content().skirmish(x))
                        .map_or_else(String::new, |m| m.name.clone()),
                    revisit: t.revisit,
                    level: t.level.unwrap_or(0),
                    yields: crate::mech::missions::place_yield(state, tile),
                }
            })
            .collect(),
        board: crate::mech::missions::board(state)
            .into_iter()
            .filter(|_| board)
            .map(mission_view)
            .collect(),
        on: on.or(swept),
    }
}

/// A rectangle of the board: left column, top row, width, height.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bounds {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// The board rectangle and pace of the fixed map in play (`None` on a random map).
pub fn fixed_map(state: &GameState) -> Option<(Bounds, crate::data::maps::Pace)> {
    let m = content().map(state.cycle.map.as_deref()?)?;
    let (x, y) = m.origin();
    Some((
        Bounds {
            x,
            y,
            w: m.size[0],
            h: m.size[1],
        },
        m.pace,
    ))
}

/// An event as shown: the kept key and arguments rendered in the current language.
#[derive(Serialize, Clone, Debug)]
pub struct EventView {
    pub id: u32,
    pub t: i64,
    pub kind: EventKind,
    /// The kept text's key: what the entry is, for a client that shows it by kind of moment
    /// (the web's payoff tiers read `engine/eval/payoff_classes.json` by it).
    pub key: String,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tile: Option<Cell>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub op: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub report: Option<u32>,
}

pub fn event_view(e: &Event) -> EventView {
    EventView {
        id: e.id,
        t: e.t,
        kind: e.kind,
        key: e.text.key.clone(),
        text: e.text.render(),
        tile: e.tile,
        op: e.op,
        report: e.report,
    }
}

pub fn trait_view(id: &str, exp: bool) -> TraitView {
    let c = content();
    match c.traits.get(id) {
        Some(t) => TraitView {
            id: id.into(),
            r#ref: refs::of(RefKind::Trait, id),
            desc: t.desc.clone(),
            reads: t.reads(),
            writes: t.writes(),
            exp,
        },
        None => TraitView {
            id: id.into(),
            r#ref: refs::of(RefKind::Trait, id),
            desc: String::new(),
            reads: vec![],
            writes: vec![],
            exp,
        },
    }
}

pub fn item_view(id: &str) -> ItemView {
    let c = content();
    match c.equip(id) {
        Some(e) => {
            let mut reads = Vec::new();
            let mut writes = Vec::new();
            for ef in content()
                .def(id)
                .into_iter()
                .flat_map(|d| d.given_passives())
            {
                reads.extend(ef.reads());
                writes.extend(ef.writes());
            }
            reads.sort();
            reads.dedup();
            writes.sort();
            writes.dedup();
            ItemView {
                id: id.into(),
                r#ref: refs::of(RefKind::Equip, id),
                rarity: e.rarity,
                desc: e.desc.clone(),
                reads,
                writes,
            }
        }
        None => ItemView {
            id: id.into(),
            r#ref: refs::of(RefKind::Equip, id),
            rarity: 0,
            desc: String::new(),
            reads: vec![],
            writes: vec![],
        },
    }
}

pub fn op_view(state: &GameState, op: &Operative) -> OpView {
    let c = content();
    let class = &c.classes[op.class()];
    let mut traits: Vec<TraitView> = op
        .persona()
        .traits
        .iter()
        .map(|t| trait_view(t, false))
        .collect();
    traits.extend(op.persona().exp_traits.iter().map(|t| trait_view(t, true)));
    let skills: Vec<SkillView> = sourced_skills(&operative::probe(op, state.cycle.equipment(op)))
        .into_iter()
        .filter_map(|(s, from)| {
            let s = c.skills.get(&s)?;
            Some(skill_view(s, from.and_then(refs::of_def)))
        })
        .collect();
    let growing: Vec<GrowingView> = operative::growth(op)
        .into_iter()
        .map(|(x, have)| GrowingView {
            id: x.trait_id.clone(),
            r#ref: refs::of(RefKind::Trait, &x.trait_id),
            hint: x.hint.clone(),
            have,
            need: x.need,
        })
        .collect();
    // Someone riding in the slot is shown as who they are (`riders`), not as an item.
    let riders: Vec<Ref> = state
        .cycle
        .riders(op)
        .into_iter()
        .map(|r| refs::get(state, RefKind::Op, r))
        .collect();
    let equipment = state
        .cycle
        .equipment(op)
        .filter(|_| riders.is_empty())
        .map(item_view);
    let mut reads: Vec<Tag> = Vec::new();
    let mut writes: Vec<Tag> = Vec::new();
    for t in &traits {
        reads.extend(t.reads.iter().copied());
        writes.extend(t.writes.iter().copied());
    }
    for s in &skills {
        reads.extend(s.reads.iter().copied());
        writes.extend(s.writes.iter().copied());
    }
    if let Some(e) = &equipment {
        reads.extend(e.reads.iter().copied());
        writes.extend(e.writes.iter().copied());
    }
    reads.sort();
    reads.dedup();
    writes.sort();
    writes.dedup();
    let post = state.cycle.post(op);
    let health = health_view(state, op);
    let status = match post {
        _ if health.down && !health.away => {
            t!("view.status.down", left = health.up_in.unwrap_or_default())
        }
        _ if health.down => t!("view.status.down_away"),
        Post::Idle => t!("view.status.idle"),
        Post::Squad { squad } => {
            let s = state.cycle.squad(squad);
            match s {
                Some(s) if s.trip.is_some() => t!("view.status.on_route", squad = s.said()),
                Some(s) => t!("view.status.standby", squad = s.said()),
                None => t!("view.status.idle"),
            }
        }
        Post::Garrison { tile } => t!("view.status.garrison", tile = board::said(tile)),
        Post::Fitted { host } => t!("view.status.fitted", host = state.op_mention(host).render()),
    };
    OpView {
        id: op.id.0,
        r#ref: refs::get(state, RefKind::Op, op.id.0),
        class_ref: refs::of(RefKind::Class, op.class()),
        special_ref: op
            .persona()
            .special
            .as_ref()
            .map(|s| refs::of(RefKind::Special, s)),
        class: op.def.clone(),
        side: class.side.clone(),
        front: state
            .cycle
            .row(op)
            .unwrap_or_else(|| state.cycle.default_row(op.id.0))
            == crate::data::Row::Front,
        rarity: op.persona().rarity,
        rarity_name: RARITY_NAMES[op.persona().rarity.min(3) as usize],
        origin: op.persona().origin.render(),
        stats: op.persona().stats.clone(),
        derived: operative::derived(op, state.cycle.equipment(op)),
        traits,
        growing,
        skills,
        gambits: crate::data::sentence::rules(&op.persona().orders),
        assignment: post,
        status,
        health,
        equipment,
        riders,
        fittable: content()
            .def(op.class())
            .is_some_and(|d| d.fitting.is_some()),
        special: op.persona().special.clone(),
        locked: op.persona().locked,
        carry_cap: if op.persona().special.is_some() {
            0
        } else {
            operative::carry_cap(op.persona().rarity)
        },
        reads,
        writes,
        given: given_view(state, op.id),
    }
}

/// An operative's health, with the heal preview once healing is open. A candidate (not on the
/// roster) reads full health.
pub fn health_view(state: &GameState, op: &Operative) -> HealthView {
    use crate::mech::medic;
    let Some(h) = medic::health(state, op.id.0) else {
        let max = medic::max_hp(state, op);
        return HealthView {
            hp: max,
            max,
            down: false,
            up_in: None,
            away: false,
            heal: None,
            carried: Vec::new(),
        };
    };
    let open = crate::mech::unlocks::system_open(state, crate::data::unlocks::System::Medicine);
    let heal = (open && !h.full()).then(|| medic::heal_plan(state, &h));
    HealthView {
        hp: h.hp,
        max: h.max,
        down: h.down,
        up_in: h.up_at.map(|t| (t - state.time).max(0)),
        away: h.away,
        heal,
        carried: h
            .tags
            .iter()
            .map(|(tag, n)| CarriedTag {
                id: tag.id().to_string(),
                r#ref: refs::get(state, RefKind::Tag, tag.id()),
                n: *n,
            })
            .collect(),
    }
}

fn enemy_brief(id: &str) -> EnemyBrief {
    let c = content();
    let e = &c.enemies[id];
    EnemyBrief {
        id: id.into(),
        r#ref: refs::of(RefKind::Enemy, id),
        kin_ref: e.kin.as_deref().map(|k| refs::of(RefKind::Kin, k)),
        writes: e.writes(),
        kin: e.kin.clone(),
        rules: crate::client::glossary::enemy_rules(e, Some(false)),
    }
}

fn crafts_view(state: &GameState) -> CraftsView {
    let mut recipes: Vec<RecipeView> = Vec::new();
    for f in crate::mech::stash::crafters(state) {
        for x in &f.crafts {
            if recipes.iter().any(|r| r.item.id == x.item) {
                continue;
            }
            recipes.push(RecipeView {
                item: item_view(&x.item),
                facility_ref: refs::of(RefKind::Facility, &f.id),
                cost: x.cost.clone(),
                affordable: crate::mech::ledger::balance(&state.cycle).covers(&x.cost),
            });
        }
    }
    let salvage = (!recipes.is_empty()).then(|| balance().salvage.clone());
    CraftsView { recipes, salvage }
}

fn trip_view(state: &GameState, t: &Trip, pace: &crate::data::maps::Pace) -> TripView {
    TripView {
        segments: crate::mech::routes::segments(t, pace),
        start: t.start,
        end: t.end,
        outcome: t.outcome,
        walked: t.walked.clone(),
        results: t
            .results
            .iter()
            .map(|r| TileResultView {
                tile: r.tile,
                tile_ref: refs::of(RefKind::Tile, r.tile),
                outcome: r.outcome,
                report: r.report,
            })
            .collect(),
        loot: t.loot.clone(),
        drops_refs: t
            .drops
            .iter()
            .map(|d| refs::of(RefKind::Equip, d))
            .collect(),
        stopped: t.stopped_at.map(|tile| StopView {
            tile,
            tile_ref: refs::of(RefKind::Tile, tile),
            outcome: t.stop_outcome,
            report: t.stop_report,
            low_hp: t.stop_hp,
        }),
        forced: t.forced,
        patrol: t.patrol,
        healed_at: t.healed_at.clone(),
        passed: t
            .passed
            .iter()
            .filter_map(|(tile, id)| {
                crate::data::content().reaction(id)?;
                Some(PassedView {
                    tile: *tile,
                    tile_ref: refs::of(RefKind::Tile, *tile),
                    r#ref: refs::get(state, RefKind::Reaction, id),
                    id: id.clone(),
                })
            })
            .collect(),
        deploy_secs: (t.deploy > 0).then_some(t.deploy),
        once: t.once.is_some(),
        diagnosis: crate::client::api::trip_diagnosis(state, t),
    }
}

fn terrain_name(t: &Tile) -> &'static str {
    if !t.revealed() && t.terrain != Terrain::Barrier {
        return "unknown";
    }
    match t.terrain {
        Terrain::Hq => "hq",
        Terrain::City => "city",
        Terrain::Rift => "rift",
        Terrain::Special => "special",
        Terrain::Barrier => "barrier",
    }
}

pub fn tide_view(entries: &[TideEntry]) -> Vec<TideView> {
    entries
        .iter()
        .map(|e| TideView {
            t: e.t,
            tile: e.tile,
            tile_ref: refs::of(RefKind::Tile, e.tile),
            source_ref: refs::of(RefKind::Tile, e.source),

            held: e.held,
            lost_wave: e.lost_wave,
            total_waves: e.total_waves,
            warden_before: e.warden_before,
            warden_after: e.warden_after,
            source: e.source,
            skipped: e.skipped_alert,
            muster: e.muster.clone(),
        })
        .collect()
}

/// What each organisation level unlocks, from `balance.org_perks` and the doctrines' levels.
fn perks(level: u32) -> Vec<PerkView> {
    let b = balance();
    let p = &b.org_perks;
    let mut out = Vec::new();
    for l in 2..=b.org_levels.len() as u32 {
        let at = |list: &[u32]| list.iter().filter(|&&x| x == l).count();
        let mut row = |text: String| {
            out.push(PerkView {
                level: l,
                text,
                unlocked: level >= l,
            })
        };
        if at(&p.squads) > 0 {
            row(t!(
                "view.perk.squads",
                n = 1 + OrgPerks::count(&p.squads, l)
            ));
        }
        if p.rapid_response == l {
            row(t!("view.perk.rapid_response"));
        }
        if at(&p.pool) > 0 {
            row(t!("view.perk.pool", n = at(&p.pool)));
        }
        if at(&p.sealed) > 0 {
            row(t!("view.perk.sealed", n = at(&p.sealed)));
        }
        if at(&p.archive) > 0 {
            row(t!("view.perk.archive", n = at(&p.archive)));
        }
        if p.start_bonus == l {
            row(t!("view.perk.start_bonus", pct = p.start_bonus_bp / 100));
        }
        let doctrines: String = content()
            .doctrines
            .iter()
            .filter(|d| d.level == l)
            .map(|d| t!("view.perk.doctrine", name = d.name))
            .collect();
        if !doctrines.is_empty() {
            row(t!("view.perk.doctrines", list = doctrines));
        }
    }
    out
}

pub fn build(
    state: &GameState,
    tide: &[TideEntry],
    laps: &std::collections::BTreeMap<u32, crate::client::api::LapsPreview>,
) -> View {
    use crate::data::unlocks::System;
    use crate::mech::unlocks;
    let _here = state.here();
    let c = content();
    let b = balance();
    let cy = &state.cycle;
    let open = |s: System| unlocks::system_open(state, s);
    let level = state.org.level();
    let org = OrgView {
        level,
        exp: state.org.exp,
        next: b.org_levels.get(level as usize).copied(),
        cycles: state.org.cycles,
        rules: Gated::new(open(System::Rules), || {
            c.rules
                .iter()
                .filter(|r| unlocks::rule_open(state, &r.id))
                .map(|r| RuleView {
                    id: r.id.clone(),
                    r#ref: refs::of(RefKind::Rule, &r.id),
                    desc: r.desc.clone(),
                    on: state.org.rules.get(&r.id).copied().unwrap_or(false),
                })
                .collect()
        }),
        specials: c
            .specials
            .iter()
            .map(|s| {
                let (have, need) = if cy.phase == Phase::Active {
                    crate::mech::specials::progress(state, &s.id)
                } else {
                    (0, s.when.need())
                };
                SpecialView {
                    id: s.id.clone(),
                    r#ref: refs::of(RefKind::Special, &s.id),
                    side: s.side.clone(),
                    rule: s.rule.clone(),
                    hint: s.hint.clone(),
                    have,
                    need,
                    met: state.org.met_specials.contains(&s.id),
                    recruited: state
                        .org
                        .specials
                        .iter()
                        .any(|o| o.persona.special.as_deref() == Some(&s.id)),
                    icon: c
                        .classes
                        .get(&s.class)
                        .map(|x| x.icon.clone())
                        .unwrap_or_default(),
                }
            })
            .collect(),
        perks: Gated::new(open(System::OrgLevel), || perks(level)),
        history: state
            .org
            .history
            .iter()
            .map(|h| HistoryView {
                summary: h.clone(),
                modifier_ref: c
                    .modifier(&h.modifier)
                    .map(|m| refs::of(RefKind::Modifier, &m.id)),
            })
            .collect(),
        earlier: state.org.earlier.clone(),
        sealed_slots: crate::mech::stash::sealed_slots(state),
        carry: state.org.carry.as_ref().and_then(|p| {
            state.op(p.op)?;
            Some(CarryView {
                op: p.op,
                op_ref: refs::get(state, RefKind::Op, p.op),
                trait_refs: p
                    .traits
                    .iter()
                    .map(|t| refs::of(RefKind::Trait, t))
                    .collect(),
                traits: p.traits.clone(),
            })
        }),
        carried: state
            .org
            .carried
            .as_ref()
            .map(|c| c.id.0)
            .filter(|id| state.op(*id).is_some()),
    };
    let previews = cy
        .previews
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let m = c.modifier(&p.modifier);
            PreviewView {
                index: i,
                modifier: p.modifier.clone(),
                modifier_ref: m.map(|m| refs::of(RefKind::Modifier, &m.id)),
                modifier_desc: m.map(|m| m.desc.clone()).unwrap_or_default(),
                barriers: p.barriers.clone(),
                rifts: p.rifts,
                specials: p.specials,
                districts: p.districts,
            }
        })
        .collect();
    let events: Vec<EventView> = state.events.iter().rev().take(60).map(event_view).collect();

    if cy.phase != Phase::Active {
        return View {
            debug: state.debug,
            board: cy.board,
            time: state.time,
            revision: state.revision,
            phase: cy.phase,
            cycle: cy.number,
            started_at: cy.started_at,
            modifier_desc: None,
            modifier_ref: None,
            previews,
            resources: Resources::default(),
            storage_cap: crate::mech::economy::storage_cap(cy),
            income: Res::zeros(),
            power: Gated::new(open(System::Power), || (0, 0, 10_000)),
            threat: Gated::new(open(System::Threat), || {
                crate::mech::pressure::reading(state)
            }),
            self_sufficient: false,
            mode: cy.mode,
            home: cy.is_home(),
            mailbox: mailbox_view(state),
            missions: missions_view(state, open(System::Missions), open(System::Dispatch)),
            border_count: 0,
            tiles: vec![],
            districts: vec![],
            squads: vec![],
            operatives: vec![],
            away: vec![],
            units: vec![],
            candidates: Gated::new(open(System::Hire), Vec::new),
            queue: 0,
            roster_cap: b.roster_cap,
            inventory: Gated::new(open(System::Equipment), Vec::new),
            sealed: Gated::new(open(System::Retire), || {
                state.org.sealed.iter().map(|s| item_view(s)).collect()
            }),
            crafts: Gated::new(open(System::Craft), CraftsView::default),
            depot_refs: vec![],
            facilities: Gated::new(open(System::Build), Vec::new),
            tide: Gated::new(open(System::Threat) || open(System::Garrison), Vec::new),
            tide_pending: false,
            pending: vec![PendingView {
                kind: "map",
                text: t!("view.pending.choose_map"),
                tile: None,
                op: None,
                candidate: None,
                district: None,
                tiles: vec![],
                tile_ref: None,
                op_ref: None,
                candidate_ref: None,
                district_ref: None,
            }],
            events,
            org,
            results: Gated::new(open(System::Score), || sim::cycle_results(state)),
            hire_cost: b.hire_cost,
            research: Gated::new(open(System::Research) || open(System::Codex), || {
                research_view(state)
            }),
            armory: Gated::new(open(System::Armory), || armory_view(state)),
            tasks: Gated::new(open(System::Tasks), || tasks_view(state)),
            med_line: Gated::new(open(System::MedLine), || med_line_view(state)),
            locked: unlocks::locked_systems(state),
            next: next_view(state),
            departments: departments_view(state),
            claim_price: None,
            bounds: None,
            pace: None,
            hint: None,
            goal: None,
            hidden: BTreeMap::new(),
        };
    }

    let calc = economy::calc(state);
    let border: Vec<Cell> = world::border_tiles(cy);
    let pace = cy.pace();
    // The 来潮 forecast shows with the threat reading, or once there is a garrison to make ready
    // (教学关：来潮是编排送的，只露预告).
    let tide_block = Gated::new(open(System::Threat) || open(System::Garrison), || {
        tide_view(tide)
    });
    let mut first_attacks = BTreeMap::new();
    for attack in TideView::attacks(&tide_block) {
        first_attacks.entry(attack.tile).or_insert(attack);
    }
    let mut squads_on: BTreeMap<Cell, Vec<u32>> = BTreeMap::new();
    for s in cy.squads() {
        let mut on: Vec<Cell> = s.route.clone();
        on.extend(
            route_of(s)
                .route
                .into_iter()
                .filter(|t| !s.route.contains(t)),
        );
        for t in on {
            squads_on.entry(t).or_default().push(s.id);
        }
    }
    let mut tiles: Vec<TileView> = (0..board::tiles() as Cell)
        .map(|i| {
            let t = cy.tile(i);
            let is_border = border.contains(&i);
            let alert = cy.is_alert(i);
            let surge_source = is_border.then(|| world::surge_source(cy, i)).flatten();
            let attack = first_attacks.get(&i);
            let next_surge = is_border.then(|| {
                let scripted = cy
                    .script
                    .as_ref()
                    .and_then(|s| s.tides.iter().filter(|x| x.tile == i).map(|x| x.at).min());
                crate::mech::defense::next_surge_after(&pace, cy.paused_secs, i, state.time)
                    .min(scripted.unwrap_or(i64::MAX))
            });
            let rift = t.rift.as_ref().filter(|_| t.revealed()).map(|r| {
                let k = c.rift_kind(&r.kind);
                RiftView {
                    kind: r.kind.clone(),
                    r#ref: refs::of(RefKind::Rift, &r.kind),
                    resident: k
                        .map(|k| RefKind::Class.mark(&k.class, &k.resident))
                        .unwrap_or_default(),
                    dial: r.dial,
                    residents: r.residents,
                    talent_pct: economy::rift_talent_pct(r.talent),
                }
            });

            let frozen = cy.frozen(i).map(|u| match u {
                Built::Housing => "housing".to_string(),
                Built::Facility(id) => id.to_string(),
                Built::Empty => "none".to_string(),
            });
            let workers = calc
                .facilities
                .iter()
                .find(|f| f.tile == i)
                .map(|f| (f.workers, f.jobs));
            TileView {
                i,
                r#ref: refs::of(RefKind::Tile, i),
                district_ref: if t.revealed() {
                    cy.district_of(i)
                } else {
                    None
                }
                .map(|d| refs::get(state, RefKind::District, d)),
                usage_ref: cy
                    .facility_on(i)
                    .filter(|f| *f != crate::data::hooks::HOUSING && c.facility(f).is_some())
                    .map(|f| refs::of(RefKind::Facility, f)),
                garrison_ref: cy.garrison_on(i).map(|o| refs::get(state, RefKind::Op, o)),
                former_ref: t
                    .former
                    .as_deref()
                    .filter(|f| t.revealed() && c.facility(f).is_some())
                    .map(|f| refs::of(RefKind::Facility, f)),
                terrain: terrain_name(t),
                ring: crate::mech::pressure::depth(cy, i),
                revealed: t.revealed(),
                owned: cy.is_owned(i),
                warden: if t.revealed() { t.warden } else { 0 },
                alert,
                claimable: cy.is_claimable(i),
                enclave_price: (cy.is_claimable(i)
                    && crate::mech::cost::enclave_bp(cy, i).is_some())
                .then(|| crate::mech::cost::claim_price_at(state, i)),
                border: is_border,
                district: if t.revealed() {
                    cy.district_of(i)
                } else {
                    None
                },
                usage_state: match cy.building(i) {
                    Built::Empty => Some(UsageState::None),
                    Built::Housing => Some(UsageState::Housing),
                    Built::Facility(_) => None,
                },
                frozen,
                garrison: cy.garrison_on(i),
                rift,
                special: if t.revealed() { t.special } else { None },
                special_done: t.special_done,
                natives: if t.revealed() { t.natives } else { 0 },
                danger_pct: if t.revealed() { t.danger() / 100 } else { 100 },
                next_surge,
                surge_source,
                surge_direction: attack
                    .filter(|_| is_border)
                    .and_then(|x| SurgeDirection::from_source(i, x.source)),
                muster: match attack {
                    _ if !is_border => vec![],
                    Some(x) => muster_view(&x.muster),
                    None if alert => vec![],
                    None => muster_view(&crate::mech::field::muster(state, &calc, i)),
                },
                holds: vec![],
                enemies: if t.revealed() && !cy.is_owned(i) {
                    t.waves
                        .iter()
                        .map(|w| w.iter().map(|e| enemy_brief(e)).collect())
                        .collect()
                } else {
                    vec![]
                },
                squads: squads_on.get(&i).cloned().unwrap_or_default(),
                workers,
                former_housing: t.revealed()
                    && t.former.as_deref() == Some(crate::data::hooks::HOUSING),
                links: if cy.is_owned(i) && !cy.is_alert(i) {
                    cy.facility_on(i)
                        .and_then(|f| content().facility(f))
                        .filter(|def| !def.output.is_empty())
                        .map(|def| crate::mech::reactions::links(cy, i, def))
                        .unwrap_or_default()
                        .into_iter()
                        .map(|l| LinkView {
                            near: l.near,
                            near_ref: refs::of(RefKind::Tile, l.near),
                            category_ref: refs::of(RefKind::Tag, l.tag.id()),
                            pct: l.output_bp / 100,
                        })
                        .collect()
                } else {
                    vec![]
                },
                upgrade: if cy.is_owned(i) {
                    building_level(state, i)
                } else {
                    None
                },
                pinned: cy.is_owned(i) && cy.building_pinned(i),
                kept_for: cy.held(i).map(|e| e.0),
                given_marks: if t.revealed() {
                    given_marks_view(state, i)
                } else {
                    vec![]
                },
                matters: vec![],
            }
        })
        .collect();
    set_holds(&mut tiles);

    let districts: Vec<DistrictView> = cy
        .districts()
        .map(|d| {
            let dc = calc
                .districts
                .iter()
                .find(|x| x.id == d.id)
                .cloned()
                .unwrap_or_default();
            let talent = c
                .professions
                .iter()
                .map(|p| {
                    let have = d.talent.get(&p.id).copied().unwrap_or(0);
                    let rate = dc.talent_rate.get(&p.id).copied().unwrap_or(0);
                    let (pct, eta_hours) = economy::talent_progress(have, rate);
                    TalentView {
                        prof: p.id.clone(),
                        r#ref: refs::of(RefKind::Profession, &p.id),
                        workers: dc.workers.get(&p.id).copied().unwrap_or(0),
                        jobs: dc.jobs.get(&p.id).copied().unwrap_or(0),
                        pct,
                        rate,
                        eta_hours,
                        instructors: d.instructors.get(&p.id).copied().unwrap_or(0),
                    }
                })
                .collect();
            let policy_unlocked = economy::policy_open(state, d.id);
            let policy_options = Gated::new(open(System::Policy), || {
                c.policies
                    .iter()
                    .filter(|p| economy::policy_offered(state, &p.id))
                    .map(|p| {
                        let r = crate::mech::economy::policy_check(state, d.id, Some(&p.id));
                        PolicyOption {
                            id: p.id.clone(),
                            r#ref: refs::of(RefKind::Policy, &p.id),
                            desc: p.desc.clone(),
                            available: r.is_ok(),
                            reason: r.err(),
                        }
                    })
                    .collect()
            });
            DistrictView {
                id: d.id,
                r#ref: refs::get(state, RefKind::District, d.id),
                policy_ref: d.policy.as_deref().map(|p| refs::of(RefKind::Policy, p)),
                tiles: cy.district_tiles(d.id).collect(),
                owned: dc.owned,
                total: cy.district_tiles(d.id).count(),
                contiguous: d.contiguous,
                formal: d.formal,
                color: d.color,
                specialty: dc
                    .specialty
                    .iter()
                    .map(|l| SpecialtyView {
                        id: l.tag.id().to_string(),
                        r#ref: refs::of(RefKind::Tag, l.tag.id()),
                        count: l.count,
                        tier: l.tier,
                        next: l.next,
                        output_bp: l.output_bp,
                        trust: l.trust,
                        militia_pct: l.militia_bp / 100,
                    })
                    .collect(),
                trust: d.trust,
                trust_target: dc.trust_target,
                trust_factors: dc
                    .trust_factors
                    .iter()
                    .map(|f| {
                        let name = t!(f.key);
                        let name = match f.mentions {
                            Some((kind, id)) => kind.mark(id, &name),
                            None => name,
                        };
                        (name, f.trust)
                    })
                    .collect(),
                population: d.population,
                housing: dc.housing,
                unhoused: dc.unhoused,
                employed: dc.employed,
                militia: dc.militia,
                volunteers: dc.volunteers,
                talent,
                training_bp: dc.training_bp,
                policy: d.policy.clone(),
                policy_unlocked,
                policy_options,
                priority: d.priority.clone(),
                flavor: trait_view(&d.flavor, false),
                growth_x100: dc.growth_rate / 100,
                customize: Gated::new(open(System::Customize), || customize_view(state, &dc)),
            }
        })
        .collect();

    let squads = cy
        .squads()
        .map(|s| SquadView {
            id: s.id,
            r#ref: refs::get(state, RefKind::Squad, s.id),
            members: cy.members(s.id).collect(),
            cells: cells_of(&cy.spots(s.id)),
            route: route_of(s).route.clone(),
            running: s.trip.as_ref().map(|t| trip_view(state, t, &pace)),
            last: s.last.as_ref().map(|t| trip_view(state, t, &pace)),
            trips: s.trips,
            deepest: crate::mech::pressure::deepest_of(cy, &route_of(s).route),
            force: s.force,
            assault: !s.force && crate::mech::squads::assault_ready(state, s.id),
            once: route_of(s).once,
            anchors: route_of(s).anchors.clone(),
            loop_route: if route_of(s).once {
                s.route.clone()
            } else {
                vec![]
            },
            loop_anchors: if route_of(s).once {
                s.anchors.clone()
            } else {
                vec![]
            },
            queued: match (&s.trip, &s.once) {
                (Some(_), Some(l)) => l.route.clone(),
                _ => vec![],
            },
            wait: s.wait.as_ref().map(|w| wait_view(state, w)),
            parked: s.parked.clone(),
            at: crate::mech::travel::here(state, s.id),
            walk: s.walk.as_ref().and_then(|w| {
                Some(WalkView {
                    path: w.path[w.at..].to_vec(),
                    next: w.next?,
                    step_secs: crate::data::balance().world_step_secs.max(1),
                })
            }),
            net_per_hour: laps.get(&s.id).map(|l| l.per_hour.clone()),
            med_laps_left: laps.get(&s.id).and_then(|l| l.med_laps_left),
            pending: s.pending.as_ref().map(|p| p.iter().map(|x| x.op).collect()),
            pending_cells: s.pending.as_deref().map(cells_of),
            refits: s.refits.iter().map(|h| held_refit_view(state, h)).collect(),
            given: cy
                .squad_entity(s.id)
                .map(|e| given_view(state, e))
                .unwrap_or_default(),
        })
        .collect();

    let operatives: Vec<OpView> = cy.operatives().map(|o| op_view(state, o)).collect();
    let cap = crate::mech::roster::pool_cap(state);
    let candidates = Gated::new(open(System::Hire), || {
        cy.candidate_ops()
            .take(cap)
            .map(|(cd, op)| CandidateView {
                id: cd.id,
                r#ref: refs::get(state, RefKind::Candidate, cd.id),
                source: cd.source.render(),
                arrived: cd.arrived,
                op: OpView {
                    r#ref: refs::get(state, RefKind::Candidate, cd.id),
                    ..op_view(state, op)
                },
                cost: crate::mech::roster::hire_cost(cd, op.persona().special.is_some()),
                familiar: cd.familiar,
            })
            .collect()
    });

    let facilities = Gated::new(open(System::Build), || {
        c.facilities
            .iter()
            .filter(|f| unlocks::facility_open(state, &f.id))
            .map(|f| {
                (
                    f,
                    crate::mech::cost::build_price(state, &f.id).unwrap_or_default(),
                )
            })
            .map(|(f, price)| FacilityOption {
                id: f.id.clone(),
                r#ref: refs::of(RefKind::Facility, &f.id),
                category_ref: f.tags.first().map(|t| refs::of(RefKind::Tag, t.id())),
                profession_ref: f
                    .profession
                    .as_deref()
                    .map(|p| refs::of(RefKind::Profession, p)),
                kind: f.kind,
                profession: f.profession.clone(),
                jobs: f.jobs,
                power: f.power,
                affordable: crate::mech::ledger::balance(cy).covers(&price),
                cost: price,
                built: crate::mech::cost::built(cy, &f.id),
                desc: f.desc.clone(),
                visible: crate::mech::ledger::balance(cy).half_covers(&f.cost),
                defend: crate::mech::reactions::rows(cy, crate::data::Occasion::Defend)
                    .filter(|r| match &r.row {
                        crate::data::ReactionRow::Defend(p) => {
                            p.tag.is_some_and(|t| f.tags.contains(&t))
                                || p.mark.as_deref().is_some_and(|m| gives_mark(&f.id, m))
                        }
                        _ => false,
                    })
                    .filter_map(defend_row_view)
                    .collect(),
            })
            .collect()
    });

    // 有事要管（`client::matters`）: every matter once, in the order the 待你决定 bar lists them;
    // the bar and each tile's `matters` both come from this one list.
    use crate::client::matters::{self as mt, Matter, MatterKind as Mk};
    let mut matters: Vec<Matter> = Vec::new();
    for i in crate::mech::world::alert_tiles(state) {
        matters.push(Matter {
            tile: Some(i),
            ..Matter::new(Mk::Alert, t!("view.pending.alert", tile = board::said(i)))
        });
    }
    for i in crate::mech::world::claimable_tiles(state) {
        let t = cy.tile(i);
        let (before, after) = crate::mech::world::border_after_claim(state, i);
        let key = if t.terrain == Terrain::Rift {
            "view.pending.suppress"
        } else if pace.surge_interval == 0 {
            // No surges on this map: the border and holding it do not matter yet.
            "view.pending.claim_quiet"
        } else {
            "view.pending.claim"
        };
        use crate::mech::defense;
        let (hold, guard) = match crate::mech::preview::claim(state, i) {
            // No surges on this map: nothing to hold.
            _ if pace.surge_interval == 0 => (String::new(), None),
            defense::ClaimForecast::Holds => (t!("view.pending.claim_holds"), None),
            defense::ClaimForecast::Guard(op) => (
                t!(
                    "view.pending.claim_guard",
                    name = state
                        .op(op)
                        .map(|o| RefKind::Op.mark(op, &o.persona().name.render()))
                        .unwrap_or_default()
                ),
                Some(op),
            ),
            defense::ClaimForecast::Falls => (t!("view.pending.claim_falls"), None),
        };
        matters.push(Matter {
            tile: Some(i),
            op: guard,
            ..Matter::new(
                Mk::Claim,
                t!(
                    key,
                    tile = board::said(i),
                    before = before,
                    after = after,
                    hold = hold
                ),
            )
        });
    }
    for (cd, op) in cy.candidate_ops().take(cap) {
        matters.push(Matter {
            candidate: Some(cd.id),
            ..Matter::new(
                Mk::Candidate,
                t!(
                    "view.pending.candidate",
                    rarity = RARITY_NAMES[op.persona().rarity.min(3) as usize],
                    name = RefKind::Candidate.mark(cd.id, &op.persona().name.render()),
                    source = cd.source
                ),
            )
        });
    }
    for d in cy.districts() {
        if d.policy.is_none() && economy::policy_open(state, d.id) {
            matters.push(Matter {
                // The district's first tile of ours: the matter floats over our own ground.
                tile: cy
                    .district_tiles(d.id)
                    .find(|t| cy.is_owned(*t))
                    .or_else(|| cy.district_tiles(d.id).next()),
                district: Some(d.id),
                ..Matter::new(
                    Mk::Policy,
                    t!("view.pending.policy", district = d.said(), trust = d.trust),
                )
            });
        }
    }
    let mut warned = std::collections::BTreeSet::new();
    for e in tide.iter().filter(|e| !e.held && !e.skipped_alert) {
        if !warned.insert(e.tile) {
            continue;
        }
        let mins = (e.t - state.time).max(0) / 60;
        let when = if mins < 60 {
            t!("view.pending.in_minutes", n = mins)
        } else {
            t!("view.pending.in_hours", n = (mins + 30) / 60)
        };
        matters.push(Matter {
            tile: Some(e.tile),
            ..Matter::new(
                Mk::Defend,
                t!(
                    "view.pending.defend",
                    tile = board::said(e.tile),
                    when = when,
                    wave = e.lost_wave.unwrap_or(1),
                    waves = e.total_waves
                ),
            )
        });
    }
    for s in cy.manned_squads() {
        let lost = crate::mech::routes::lost_ground(cy, &s.parked);
        if let (true, Some(at)) = (s.route.is_empty(), lost) {
            matters.push(Matter {
                tile: Some(at),
                squad: Some(s.id),
                ..Matter::new(
                    Mk::Parked,
                    t!(
                        "view.pending.parked",
                        squad = s.said(),
                        tile = board::said(at)
                    ),
                )
            });
            continue;
        }
        if let Some(w) = &s.wait {
            matters.push(Matter {
                op: w.op,
                squad: Some(s.id),
                ..Matter::new(
                    Mk::Route,
                    t!(
                        "view.pending.wait",
                        squad = s.said(),
                        why = wait_view(state, w).text
                    ),
                )
            });
            continue;
        }
        let shown = route_of(s);
        // 撞墙: the standing route's last trip stopped in front of a tile it would not fight.
        let stopped = s
            .last
            .as_ref()
            .and_then(|t| t.stopped_at.map(|at| (at, t.stop_hp)));
        if let (false, false, true, Some((at, low))) =
            (shown.once, s.route.is_empty(), s.parked.is_empty(), stopped)
        {
            matters.push(Matter {
                tile: Some(at),
                squad: Some(s.id),
                ..Matter::new(
                    Mk::Wall,
                    t!(
                        if low {
                            "view.matter.wall_hp"
                        } else {
                            "view.matter.wall_text"
                        },
                        squad = s.said(),
                        tile = board::said(at)
                    ),
                )
            });
        }
        let text = if shown.route.is_empty() {
            t!("view.pending.no_route", squad = s.said())
        } else if !shown.once && s.route.iter().all(|t| cy.is_owned(*t)) {
            t!("view.pending.patrol_only", squad = s.said())
        } else {
            continue;
        };
        matters.push(Matter {
            squad: Some(s.id),
            ..Matter::new(Mk::Route, text)
        });
    }
    if !cy.research_offers.is_empty() {
        matters.push(Matter::new(Mk::Research, t!("view.pending.research_pick")));
    } else {
        let cost = crate::mech::doctrine::research_cost(state);
        if crate::mech::ledger::balance(cy)[Res::with(ResRole::Research)] >= cost
            && !crate::mech::doctrine::pool(state).is_empty()
        {
            matters.push(Matter::new(
                Mk::Research,
                t!("view.pending.research_ready", cost = cost),
            ));
        }
    }

    // A staged game (the tutorial) points at gear lying in the stash while someone in a squad has
    // nothing on; a random map leaves the stash to the player.
    if !unlocks::all_open(state) {
        if let Some(x) = cy.inventory().next() {
            let bare = cy
                .squads()
                .flat_map(|s| cy.member_ops(s.id))
                .find(|o| cy.equipment(o).is_none());
            if let Some(o) = bare {
                matters.push(Matter {
                    op: Some(o.id.0),
                    ..Matter::new(
                        Mk::Equip,
                        t!(
                            "view.pending.equip",
                            item = RefKind::Equip.mark(x, &item_view(x).r#ref.name),
                            op = RefKind::Op.mark(o.id.0, &o.persona().name.render())
                        ),
                    )
                });
            }
        }
    }
    // 停工: a building of ours that wants people has nobody at work (an alert tile is its own
    // matter).
    for f in calc
        .facilities
        .iter()
        .filter(|f| f.jobs > 0 && f.workers == 0)
    {
        if !cy.is_owned(f.tile) || cy.is_alert(f.tile) {
            continue;
        }
        let name = c
            .facility(&f.facility)
            .map(|d| RefKind::Facility.mark(&d.id, &d.name))
            .unwrap_or_default();
        matters.push(Matter {
            tile: Some(f.tile),
            facility: Some(f.facility.clone()),
            ..Matter::new(
                Mk::Idle,
                t!(
                    "view.matter.idle_text",
                    tile = board::said(f.tile),
                    name = name
                ),
            )
        });
    }
    // A staged game hides the matters of systems still locked.
    if !unlocks::all_open(state) {
        matters.retain(|m| m.kind.system().is_none_or(open));
    }

    // 待你决定: things only the player decides, taken from the matters (`matters::bar`).
    let (lines, bar_at) = mt::bar(&matters);
    let pending: Vec<PendingView> = lines
        .into_iter()
        .map(|l| match l {
            mt::BarLine::One(k) => {
                let m = &matters[k];
                PendingView {
                    kind: m.kind.bar_kind().unwrap_or(m.kind.id()),
                    text: m.text.clone(),
                    tile: m.tile,
                    op: m.op,
                    candidate: m.candidate,
                    district: m.district,
                    tiles: vec![],
                    tile_ref: m.tile.map(|t| refs::of(RefKind::Tile, t)),
                    op_ref: m.op.map(|o| refs::get(state, RefKind::Op, o)),
                    candidate_ref: m.candidate.map(|o| refs::get(state, RefKind::Candidate, o)),
                    district_ref: m.district.map(|d| refs::get(state, RefKind::District, d)),
                }
            }
            // Long lists of the same kind fold into one line that opens the tide table.
            mt::BarLine::Fold { kind, count, tiles } => PendingView {
                kind,
                text: if kind == "alert_more" {
                    t!("view.pending.alert_more", n = count)
                } else {
                    t!(
                        "view.pending.defend_more",
                        n = count,
                        h = cy.pace().tide_horizon / 3600
                    )
                },
                tile: None,
                op: None,
                candidate: None,
                district: None,
                tiles,
                tile_ref: None,
                op_ref: None,
                candidate_ref: None,
                district_ref: None,
            },
        })
        .collect();
    let mut tiles = tiles;
    for (m, at) in matters.iter().zip(&bar_at) {
        if let Some(t) = m.tile.and_then(|t| tiles.get_mut(t as usize)) {
            t.matters.push(mt::MatterView::of(state, m, *at));
        }
    }

    // Per hour of real time: a fixed map's hour of output comes `output_mult` times an hour.
    let mult = pace.output_mult;
    let income: Vec<i64> = calc.income.iter().map(|v| v * mult / 100).collect();
    let fixed = fixed_map(state);
    View {
        debug: state.debug,
        board: cy.board,
        time: state.time,
        revision: state.revision,
        phase: cy.phase,
        cycle: cy.number,
        started_at: cy.started_at,
        modifier_desc: c.modifier(&cy.modifier).map(|m| m.desc.clone()),
        modifier_ref: c
            .modifier(&cy.modifier)
            .map(|m| refs::of(RefKind::Modifier, &m.id)),
        previews,
        resources: crate::mech::ledger::balance(cy).clone(),
        storage_cap: crate::mech::economy::storage_cap(cy),
        income,
        power: Gated::new(open(System::Power), || {
            (calc.power_supply, calc.power_demand, calc.power_bp)
        }),
        threat: Gated::new(open(System::Threat), || {
            crate::mech::pressure::reading(state)
        }),
        self_sufficient: sim::self_sufficient(state),
        mode: cy.mode,
        home: cy.is_home(),
        mailbox: mailbox_view(state),
        missions: missions_view(state, open(System::Missions), open(System::Dispatch)),
        border_count: border.len(),
        tiles,
        districts,
        squads,
        operatives,
        away: state
            .cycle
            .errand
            .as_ref()
            .filter(|e| e.squad.is_none())
            .map(|e| {
                cy.aside(e.holds, &e.party)
                    .0
                    .into_iter()
                    .map(|o| op_view(state, o))
                    .collect()
            })
            .unwrap_or_default(),
        units: units_view(state),
        candidates,
        queue: cy.candidate_count().saturating_sub(cap),
        roster_cap: b.roster_cap,
        inventory: Gated::new(open(System::Equipment), || {
            cy.inventory().map(item_view).collect()
        }),
        sealed: Gated::new(open(System::Retire), || {
            state.org.sealed.iter().map(|s| item_view(s)).collect()
        }),
        crafts: Gated::new(open(System::Craft), || crafts_view(state)),
        facilities,
        tide: tide_block,
        tide_pending: false,
        pending,
        events,
        org,
        results: Gated::new(open(System::Score), || sim::cycle_results(state)),
        hire_cost: b.hire_cost,
        research: Gated::new(open(System::Research) || open(System::Codex), || {
            research_view(state)
        }),
        armory: Gated::new(open(System::Armory), || armory_view(state)),
        tasks: Gated::new(open(System::Tasks), || tasks_view(state)),
        med_line: Gated::new(open(System::MedLine), || med_line_view(state)),
        locked: unlocks::locked_systems(state),
        next: next_view(state),
        departments: departments_view(state),
        depot_refs: cy
            .depot()
            .filter(|(_, d)| *d != crate::data::hooks::HOUSING)
            .map(|(_, d)| refs::of(RefKind::Facility, d))
            .collect(),

        claim_price: Some(crate::mech::cost::claim_price(state))
            .filter(|p| *p != Resources::default()),
        bounds: fixed.map(|f| f.0),
        pace: fixed.map(|f| f.1),
        hint: hint_view(state),
        goal: goal_view(state),
        hidden: crate::mech::state::hidden_names(state)
            .into_iter()
            .filter_map(|k| {
                let (kind, id) = k.split_once(':')?;
                let p = crate::l10n::hidden_plain(kind, id)?;
                Some((k, p))
            })
            .collect(),
    }
}

pub fn med_line_view(state: &GameState) -> MedLineView {
    MedLineView {
        on: state
            .org
            .rules
            .get(crate::data::hooks::RULE_AUTO_MEDICATE)
            .copied()
            .unwrap_or(false),
        below_pct: state.org.med_line.below_pct,
        reserve: state.org.med_line.reserve,
        short: state.cycle.med_short,
        rest_bp: state.cycle.pace().rest_bp,
    }
}

/// Static content the client needs once: tag meta, names, icons.
#[derive(Serialize)]
pub struct ContentView {
    pub tags: Vec<crate::data::TagDef>,
    pub professions: Vec<crate::data::ProfessionDef>,
    pub facilities: Vec<crate::data::FacilityDef>,
    pub stats: Vec<(&'static str, String)>,
    pub skills: Vec<SkillView>,
    pub classes: Vec<(String, String, String)>,
    pub policies: Vec<crate::data::PolicyDef>,
    pub rift_kinds: Vec<crate::data::RiftKindDef>,
    /// 街区色板：每色的 id、名字、色值（`#rrggbb`），街区的 `color` 是这里的编号。
    pub district_colors: Vec<crate::data::DistrictColorDef>,
    /// 小地图道具（`kits.json`）：在家花什么做一件、投掷距离、怎么用。
    pub kits: Vec<crate::data::skirmish::KitDef>,
}

pub fn content_view() -> ContentView {
    let c = content();
    ContentView {
        // Every tag, in tag order (the state tags first: a fighter's stacks are numbered by
        // them), each with its family. Groups (族) stay in the engine for now.
        tags: c
            .tags
            .iter()
            .filter(|t| !t.id.is_group())
            .cloned()
            .collect(),
        professions: c.professions.clone(),
        facilities: c.facilities.clone(),
        stats: Stat::all().map(|s| (s.id(), s.name())).collect(),
        skills: c.skills.values().map(|s| skill_view(s, None)).collect(),
        classes: c
            .classes
            .values()
            .map(|cl| (cl.id.clone(), cl.name.clone(), cl.icon.clone()))
            .collect(),
        policies: c.policies.clone(),
        rift_kinds: c.rift_kinds.clone(),
        district_colors: c.district_colors.clone(),
        kits: c.kits.clone(),
    }
}

/// The resource table (`resources.json`) for the client, in order, with each name. Apart from
/// `content_view`, whose shape stays as it was.
pub fn resources_view() -> Vec<ResourceView> {
    Res::all()
        .map(|r| ResourceView {
            def: r.def().clone(),
            name: r.name(),
        })
        .collect()
}

/// One line of the resource table, for the client.
#[derive(Serialize)]
pub struct ResourceView {
    #[serde(flatten)]
    pub def: crate::data::ResDef,
    pub name: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every unlock and department condition the content writes has its own words (none falls back
    /// to the generic `unlock.cond.other`).
    #[test]
    fn every_shown_condition_has_words() {
        let c = content();
        let other = t!("unlock.cond.other");
        let mut n = 0;
        for (ctx, x) in crate::data::map_conditions(c) {
            if !(ctx.starts_with("unlock") || ctx.starts_with("department")) {
                continue;
            }
            assert_ne!(cond_text(x), other, "{ctx}");
            n += 1;
        }
        assert!(n > 10, "{n}");
    }
}

/// 一个角色定义的人物页（#378：队员、敌人、守军、NPC 同一张）：按定义看，没有人物块的
/// 人（敌人、守军、NPC）就是这些；招募来的队员另看 [`OpView`]。
#[derive(Serialize)]
pub struct CharSheet {
    /// 角色定义的编号。
    pub id: String,
    pub name: String,
    /// 引用（职业、敌人有；守军、NPC 还没有引用的种类）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub r#ref: Option<Ref>,
    /// 哪一种：`class`、`enemy`、`defender`、`npc`。
    pub kind: &'static str,
    pub icon: String,
    pub front: bool,
    /// 九项属性（按 `stats.json` 的顺序）。
    pub stats: Vec<i32>,
    /// 什么都不靠时的生命、攻击、防御、速度、AP、PP（属性管线第 1 到 5 步）。
    pub hp: i32,
    pub atk: i32,
    pub def: i32,
    pub spd: i32,
    pub ap: i32,
    pub pp: i32,
    pub traits: Vec<TraitView>,
    pub skills: Vec<SkillView>,
    /// 角色标签（职业、性格、爱好、行为、阵营）。
    pub labels: Vec<Tag>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub faction: Option<Tag>,
    /// 参战条件（`hostile_near`、`in_party`、`attacked`、`never`）。
    pub join: crate::rules::sides::Join,
    /// 救出来或招降以后进家当的职业。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recruit_as: Option<Ref>,
    pub reads: Vec<Tag>,
    pub writes: Vec<Tag>,
}

/// 角色定义 `def` 的人物页；不是角色就是 `None`。
pub fn char_sheet(def: &str) -> Option<CharSheet> {
    use crate::data::Role;
    let c = content();
    let cd = c.characters().find(|x| x.id == def)?;
    let d = c.def(def)?;
    let ch = d.character.as_ref()?;
    let a = crate::mech::attrs::attrs_of(
        &crate::mech::attrs::Probe::plain(def),
        &crate::mech::attrs::Scene::bare(),
    );
    let traits: Vec<TraitView> = ch.traits.iter().map(|t| trait_view(t, false)).collect();
    let skills: Vec<SkillView> = d
        .skills()
        .filter_map(|s| c.skills.get(s).map(|s| skill_view(s, None)))
        .collect();
    let mut reads: Vec<Tag> = Vec::new();
    let mut writes: Vec<Tag> = Vec::new();
    for (r, w) in traits
        .iter()
        .map(|t| (&t.reads, &t.writes))
        .chain(skills.iter().map(|s| (&s.reads, &s.writes)))
    {
        reads.extend(r.iter().copied());
        writes.extend(w.iter().copied());
    }
    reads.sort();
    reads.dedup();
    writes.sort();
    writes.dedup();
    Some(CharSheet {
        id: def.into(),
        name: crate::mech::unit::def_name(def),
        r#ref: refs::of_def(def),
        kind: match cd.role() {
            Some(Role::Class) => "class",
            Some(Role::Enemy) => "enemy",
            Some(Role::Defender) => "defender",
            Some(Role::Npc) | None => "npc",
        },
        icon: d.icon.clone(),
        front: d.fighter().row == crate::data::Row::Front,
        stats: a.stats.clone(),
        hp: a.hp,
        atk: a.atk,
        def: a.def,
        spd: a.spd,
        ap: a.ap,
        pp: a.pp,
        traits,
        skills,
        labels: ch.labels.clone(),
        faction: crate::mech::sides::faction(def),
        join: ch.join,
        recruit_as: cd
            .recruit_as
            .as_deref()
            .map(|x| refs::of(RefKind::Class, x)),
        reads,
        writes,
    })
}
