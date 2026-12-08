//! Deterministic auto-battle.
//!
//! Front/back rows, AP actions driven by tactic rules (condition -> action -> target), PP reactions,
//! and six tags. Same input, same result, on every platform: integer maths only, percentages in basis
//! points, no floats, fixed iteration order. The log is a cause chain: every reaction points at the
//! entry that triggered it, and damage lines carry the formula that produced the number.
//!
//! 战斗（docs/architecture.md“战斗层”）：在游戏层里，自成一块，只用规则层及以下。一份输入
//! （[`report::BattleInput`]）和一份规则书（[`Rules`]、[`Book`]）进，一份战报出；不认识局面、
//! 地图和格子，也不问这是哪一种仗（场合说的话在 [`report::Setting`] 里）。输入由游戏层拼
//! （`mech::field`、`mech::unit`）。

use crate::data::defs::{DefTable, EntityDef, IdTable};
use crate::data::event::{Event, EventKind};
use crate::data::grammar::Hears;
use crate::data::sentence::{
    Check, Do, Modifier, Of, Order, Outcome as Then, Per, Rel, Sentence, Stage, Switch, When, Who,
};
use crate::data::{
    balance, content, Cond, Gauge, ReactionDef, Row, RowId, SkillDef, Stacks, Stat, Tag, TagBonus,
    TakenMode, Target,
};
use crate::kernel::entity::{EntityId, HIGH};
use crate::rules::bus::Subs;
use crate::rules::contest::Points;
use crate::rules::turns::{self, Flow, Turns};
use crate::t;
use listen::{Ear, Ev};
use serde::{Deserialize, Serialize};
use verbs::{Cx, Mode};

/// Rounds per wave before a battle times out (`battle_max_rounds` in balance.json).
/// The tag that shadows the shield gauge: one stack while a unit has any shield.
fn shield_tag() -> Option<Tag> {
    static T: std::sync::OnceLock<Option<Tag>> = std::sync::OnceLock::new();
    *T.get_or_init(|| Tag::backed_by(Gauge::Shield))
}

pub fn max_rounds() -> u8 {
    Rules::of_balance().max_rounds
}

/// 战斗的常数（规则书里数的那一半）。战斗只读这里，不去读全局的 `balance()`；界城的这一份
/// 来自 `balance.json`（[`Rules::of_balance`]）。
#[derive(Clone, Copy, Debug)]
pub struct Rules {
    /// 每一波打几回合算超时（`battle_max_rounds`）。
    pub max_rounds: u8,
    /// 一回合里最多行动几次，防死循环（`battle_max_actions`）。
    pub max_actions: i32,
    /// 被动和标签溢出连锁最深几层（`battle_chain_depth`）。
    pub chain_depth: u8,
    /// 低于最大生命的百分之几算“低血”（`battle_low_hp_pct`）。
    pub low_hp_pct: i32,
    /// 防御减伤的两个参数（`battle_def_base`、`battle_def_k`）。
    pub def_base: i64,
    pub def_k: i64,
    /// 技能按属性加成：高出 `stat_pivot` 的每一点加 `stat_step_bp`。
    pub stat_pivot: i32,
    pub stat_step_bp: i64,
    /// 没写按哪个属性加成时当作的属性值（`plain_stat`）。
    pub plain_stat: i32,
}

impl Rules {
    /// 这个游戏的一份（`balance.json`）。
    pub fn of_balance() -> Self {
        let b = balance();
        Rules {
            max_rounds: b.battle_max_rounds,
            max_actions: b.battle_max_actions,
            chain_depth: b.battle_chain_depth,
            low_hp_pct: b.battle_low_hp_pct,
            def_base: b.battle_def_base,
            def_k: b.battle_def_k,
            stat_pivot: b.battle_stat_pivot,
            stat_step_bp: b.battle_stat_step_bp,
            plain_stat: b.plain_stat,
        }
    }

    /// The stat bonus of a scaled skill, x10000: +`stat_step_bp` per point above `stat_pivot`.
    fn stat_bp(&self, stat: i32) -> i64 {
        10_000 + (stat - self.stat_pivot).max(0) as i64 * self.stat_step_bp
    }
}

/// 战斗查的表（规则书里表的那一半）：技能、定义、反应表和其中战斗里的行。战斗只从这里查，
/// 不去读全局的 `content()`；界城的这一份是内容表（[`Book::of_content`]），别的规则可以拼一份
/// 自己的表传进来（[`simulate_with`]）。
#[derive(Clone, Copy)]
pub struct Book<'a> {
    pub skills: &'a IdTable<SkillDef>,
    pub defs: &'a DefTable,
    pub reactions: &'a [ReactionDef],
    /// 反应表里同一目标身上那个场合的行号，按表里的先后。
    pub target_rows: &'a [u16],
    /// 这些行按标签建好的表（[`Book::table`]），第 `n` 行是 `target_rows[n]`。
    pub table: &'a crate::rules::react::Table,
}

impl Book<'static> {
    /// 这个游戏的一份（内容表）。
    pub fn of_content() -> Self {
        static TABLE: std::sync::OnceLock<crate::rules::react::Table> = std::sync::OnceLock::new();
        let c = content();
        Book {
            skills: &c.skills,
            defs: &c.defs,
            reactions: &c.reactions,
            target_rows: c.target_rows(),
            table: TABLE.get_or_init(|| Book::table(&c.reactions, c.target_rows())),
        }
    }
}

/// 标签的上下级（`tags.json` 的 `parent`），给按标签查表用：写在族上的行展开到族里每个标签。
pub struct TagTree(Vec<Option<u32>>);

impl TagTree {
    pub fn of_content() -> TagTree {
        TagTree(
            Tag::every()
                .map(|t| t.parent().map(|p| p.idx() as u32))
                .collect(),
        )
    }
}

impl crate::rules::react::Tree for TagTree {
    fn keys(&self) -> u32 {
        self.0.len() as u32
    }
    fn parent(&self, k: u32) -> Option<u32> {
        self.0[k as usize]
    }
}

impl Book<'_> {
    /// 战斗里的行按标签建表（#404）：每行在哪几对标签上碰面由句式的条件给（`Sentence::keys`），
    /// 键是标签的编号，上下级按 `tags.json` 的 `parent`（[`TagTree`]）。
    pub fn table(reactions: &[ReactionDef], target_rows: &[u16]) -> crate::rules::react::Table {
        let rows: Vec<Vec<crate::rules::react::Pair>> = target_rows
            .iter()
            .map(|&i| {
                reactions[i as usize]
                    .in_battle()
                    .map_or_else(Vec::new, |s| {
                        s.keys()
                            .into_iter()
                            .map(|(a, b)| (a.idx() as u32, b.map(|b| b.idx() as u32)))
                            .collect()
                    })
            })
            .collect();
        crate::rules::react::Table::new(&TagTree::of_content(), &rows)
    }
}

impl<'a> Book<'a> {
    pub fn def(&self, id: &str) -> Option<&'a EntityDef> {
        self.defs.get(id)
    }
    /// 一个技能；单位身上带的技能都在表里（没有就是输入拼错了）。
    pub fn skill(&self, id: &str) -> &'a SkillDef {
        &self.skills[id]
    }
    pub fn reaction(&self, id: &str) -> Option<&'a ReactionDef> {
        self.reactions.iter().find(|r| r.id == id)
    }
    /// 战斗里的行（同一目标身上）连同行号和句式，按表里的先后。
    pub fn battle_rows(&self) -> impl Iterator<Item = (RowId, &'a ReactionDef, &'a Sentence)> + 'a {
        let reactions = self.reactions;
        self.target_rows.iter().filter_map(move |&i| {
            let r = &reactions[i as usize];
            Some((RowId::at(i), r, r.in_battle()?))
        })
    }
}

pub mod report;

use report::{
    BattleInput, BattleReport, LogEntry, LogKind, Outcome, Side, SnapUnit, Source, UnitReport,
    UnitSpec,
};

/// Whether two lineup places touch: same column front and back, or the same row next column.
pub fn touching(a: (Row, u16), b: (Row, u16)) -> bool {
    let row = |r: Row| -> i32 {
        match r {
            Row::Front => 0,
            Row::Back => 1,
        }
    };
    let at = |(r, c): (Row, u16)| (row(r), c as i32);
    let ((ax, ay), (bx, by)) = (at(a), at(b));
    (ax - bx).abs() + (ay - by).abs() == 1
}

/// A fighter that comes into the fight behind a shield (what entering does for it, read without
/// fighting; 路过给敌人的标签挑人用，`routes::gift_target`): it starts with stacks of the tag a shield
/// gauge stands for, or one of its own sentences (its kin's, its own rule) puts a shield on itself
/// when it enters or at the start of a round. Read off the sentences, no enemy named.
pub fn comes_shielded(u: &UnitSpec) -> bool {
    use crate::data::condition::Qty;
    use crate::data::sentence::{Outcome, Rel, When, Who};
    let tag = crate::data::Tag::backed_by(crate::data::Gauge::Shield);
    if tag.is_some_and(|t| u.start_tags.iter().any(|(x, n)| *x == t && *n > 0)) {
        return true;
    }
    u.effects.iter().any(|(_, s)| {
        matches!(s.when, When::Enter | When::RoundStart | When::Always)
            && s.who == Who::Own
            && s.then.iter().any(|o| match o {
                Outcome::Add {
                    q: Qty::Shield,
                    n,
                    bp,
                    to,
                    ..
                } => (*n > 0 || *bp > 0) && matches!(to, Rel::Main | Rel::Own),
                Outcome::Set {
                    q: Qty::Shield,
                    bp,
                    n,
                    ..
                } => *n > 0 || *bp > 0,
                _ => false,
            })
    })
}

// ---------------------------------------------------------------------------
// Runtime
// ---------------------------------------------------------------------------

/// 战斗单位身上的一种数（第 6 项：按名字一组，读写都经 [`Nums`]）。
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Num {
    /// 现在的生命。
    Hp,
    /// 最大生命。
    MaxHp,
    /// 护盾（先于生命扣）。
    Shield,
    /// 攻击。
    Atk,
    /// 防御。
    Def,
    /// 速度。
    Spd,
}

impl Num {
    pub const ALL: [Num; 6] = [
        Num::Hp,
        Num::MaxHp,
        Num::Shield,
        Num::Atk,
        Num::Def,
        Num::Spd,
    ];
}

/// 一个单位的各种数，按 [`Num`] 取。
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Nums([i32; Num::ALL.len()]);

impl Nums {
    pub fn of(f: impl Fn(Num) -> i32) -> Nums {
        Nums(Num::ALL.map(f))
    }
}

impl std::ops::Index<Num> for Nums {
    type Output = i32;
    fn index(&self, k: Num) -> &i32 {
        &self.0[k as usize]
    }
}

impl std::ops::IndexMut<Num> for Nums {
    fn index_mut(&mut self, k: Num) -> &mut i32 {
        &mut self.0[k as usize]
    }
}

#[derive(Clone, Debug)]
struct Unit<'a> {
    /// This unit's number for the length of the battle: its own entity number, or a temporary
    /// one for a unit that is nobody outside it.
    #[allow(dead_code)]
    id: EntityId,
    entity: Option<EntityId>,
    support: bool,
    key: &'a str,
    /// Definition id (`UnitSpec::def_id`): what a log line mentions it as.
    def_id: &'a str,
    name: &'a str,
    icon: &'a str,
    side: Side,
    /// What it rides in a slot of (`UnitSpec::fitted`): no turn of its own, nobody's target;
    /// out of the fight once its host is.
    host: Option<usize>,
    /// Its definition's category tags (conditions read them: `cat`).
    cats: &'a [String],
    row: Row,
    /// The column it stands in (`UnitSpec::column`, else its order of entry in its row).
    column: u16,
    /// 生命、护盾、攻防速这些数，按名字一组（[`Num`]），不再一样一个字段。
    n: Nums,
    /// 行动点、被动点（`rules::contest`，每轮补满）。
    ap: Points,
    pp: Points,
    alive: bool,
    tags: Stacks,
    /// The last round each reaction card on this unit stays (`TagFamily::Reaction`).
    card_until: Stacks,
    /// Actions this unit will skip (打断, `interrupt`).
    skip: i32,
    charge: Stacks,
    stats: &'a [i32],
    skills: &'a [String],
    /// Tactic rules, as orders.
    orders: &'a [Order],
    /// Everything this unit carries (traits, gear, doctrines, facility rules), as sentences:
    /// borrowed from the battle's input, so a verb can run while the battle changes.
    rules: &'a [(Source, Sentence)],
    /// Which of `rules` hear which event (and which are standing), in rule order.
    subs: Subs<EventKind>,
    /// Which of `skills` (by position) react to which event, in skill order.
    reacts: Subs<EventKind>,
    resonance_used: bool,
    dealt: i32,
    taken: i32,
    healed: i32,
    reactions: i32,
    tags_received: Stacks,
    tags_consumed: i32,
}

impl<'a> Unit<'a> {
    /// Its name as a mention for a log line (docs/ref-contract.md), by its definition's category:
    /// a person who outlives the fight by their number, a building by its facility, an enemy by
    /// its kind; militia and guards stay plain names.
    fn said(&self) -> String {
        use crate::data::defs::cat;
        use crate::data::refs::RefKind;
        if !crate::l10n::refs_on() {
            return self.name.to_string();
        }
        let is = |t: &str| self.cats.iter().any(|c| c == t);
        match self.entity {
            Some(e) if is(cat::OPERATIVE) => RefKind::Op.mark(e.0, &self.name),
            _ if is(cat::FACILITY) => RefKind::Facility.mark(&self.def_id, &self.name),
            _ if is(cat::ENEMY) => RefKind::Enemy.mark(&self.def_id, &self.name),
            Some(e) => RefKind::Op.mark(e.0, &self.name),
            None => self.name.to_string(),
        }
    }

    fn from_spec(
        book: &Book<'a>,
        spec: &'a UnitSpec,
        side: Side,
        entry: u16,
        id: EntityId,
    ) -> Unit<'a> {
        Unit {
            id: spec.entity.unwrap_or(id),
            entity: spec.entity,
            support: spec.support(),
            key: &spec.key,
            def_id: &spec.def_id,
            name: &spec.name,
            icon: &spec.icon,
            side,
            host: None,
            cats: book.def(&spec.def_id).map_or(&[], |d| d.tags.as_slice()),
            row: spec.row,
            column: spec.column.unwrap_or(entry),
            n: Nums::of(|k| match k {
                Num::Hp => (spec.max_hp - spec.damage.max(0)).max(1),
                Num::MaxHp => spec.max_hp,
                Num::Shield => 0,
                Num::Atk => spec.atk,
                Num::Def => spec.def,
                Num::Spd => spec.spd,
            }),
            ap: Points::full(spec.ap),
            pp: Points::full(spec.pp),
            alive: true,
            tags: Stacks::default(),
            card_until: Stacks::default(),
            skip: 0,
            charge: Stacks::default(),
            stats: &spec.stats,
            skills: &spec.skills,
            orders: &spec.orders,
            rules: &spec.effects,
            subs: Subs::build(spec.effects.iter().map(|(_, s)| s.when.hears())),
            reacts: Subs::build(spec.skills.iter().map(|sid| {
                book.skills
                    .get(sid)
                    .map_or(Hears::Nothing, |sk| sk.rule.when.hears())
            })),
            resonance_used: false,
            dealt: 0,
            taken: 0,
            healed: 0,
            reactions: 0,
            tags_received: Stacks::default(),
            tags_consumed: 0,
        }
    }

    fn hp_pct_lt(&self, pct: i32) -> bool {
        (self.n[Num::Hp] as i64) * 100 < (pct as i64) * (self.n[Num::MaxHp] as i64)
    }

    fn total_tags(&self) -> i32 {
        Tag::stacking().map(|t| self.tags[t.idx()]).sum()
    }

    /// Whether this unit holds a rule switch (a standing sentence), and from what.
    fn switch(&self, sw: Switch) -> Option<&'a Source> {
        self.subs.standing().iter().find_map(|&i| {
            let (src, s) = &self.rules[i as usize];
            s.then.contains(&Then::Switch(sw)).then_some(src)
        })
    }
}

enum Choice {
    Skill {
        skill: String,
        target: usize,
        rule: Option<usize>,
    },
    Emergency,
}

struct HitResult {
    dealt: i32,
    consumed: Vec<(Tag, i32)>,
    formula: Option<String>,
    killed: bool,
}

struct Battle<'a, 'd> {
    input: &'a BattleInput,
    rules: Rules,
    book: Book<'a>,
    units: Vec<Unit<'a>>,
    /// Which of the occasion's sentences (`BattleInput::scene`) hear which event.
    scene: Subs<EventKind>,
    log: Vec<LogEntry>,
    next_id: u32,
    wave: u8,
    round: u8,
    applied: Stacks,
    consumed: Stacks,
    warden_gain: i32,
    tag_reactions: Vec<(String, u32)>,
    /// Rows of the reaction table gone off, for their costs: (who, row, false) for the one who set
    /// it off this round, (who, row, true) for the one it happened to this wave.
    row_uses: crate::rules::react::Uses<usize, RowId, bool>,
    /// Reactions each unit has made to the current action.
    reacted: Vec<u8>,
    /// Damage the foes' shields took for them, and what got through to their HP (诊断：护盾
    /// 没人处理).
    absorbed: i32,
    foe_hurt: i32,
    /// Rounds that ended with a foe still behind a shield.
    shield_rounds: u32,
    /// 战报诊断: rows of the reaction table the foes set off on the allies, by id.
    foe_rows: Vec<(String, u32)>,
    /// 战报诊断: how many times the allies put each tag on a foe, and whether a row the allies
    /// set off read it (`Battle::tag_reactions`).
    put_on_foes: Vec<(Tag, u32, bool)>,
    /// A `transfer` that drops what does not fit is putting its stacks down: what overflows
    /// there raises no `TagOverflow`.
    no_spill: bool,
    /// 谁来选主动技能（[`Decide`]）；没有就是各自的指令优先表（[`simulate`]）。
    decide: Option<&'d mut dyn Decide<Ask>>,
    /// 选择者在这里停下：这一问原样交出去（[`play`]）。
    paused: Option<Ask>,
    /// 打到现在怎么样了（没出事就是赢）、清了几波、输在第几波、一共打了几回合。
    outcome: Outcome,
    waves_cleared: u8,
    lost_wave: Option<u8>,
    rounds: u32,
    /// 这一波还差几回合贴身（`Setting::closing`）；0 是已贴身。贴身前近战打不到对面。
    gap: u8,
    /// 这一波开打时差几回合（多给这么多回合才算超时）。
    gap0: u8,
}

fn pct(bp: i64) -> String {
    let sign = if bp < 0 { "-" } else { "" };
    let bp = bp.abs();
    if bp % 100 == 0 {
        format!("{sign}{}%", bp / 100)
    } else {
        format!("{sign}{}.{}%", bp / 100, (bp % 100) / 10)
    }
}

pub use audit::{audit_footprints, Audit};

/// 按这个游戏的规则书打一场（[`Rules::of_balance`]、[`Book::of_content`]）。
pub fn simulate(input: &BattleInput) -> BattleReport {
    simulate_with(input, Rules::of_balance(), Book::of_content())
}

/// 按传进来的规则书打一场：战斗里的常数只读 `rules`，技能、定义、反应表只查 `book`。
pub fn simulate_with<'a>(input: &'a BattleInput, rules: Rules, book: Book<'a>) -> BattleReport {
    if input.record {
        // A kept log names things as mentions (docs/ref-contract.md); clients get them as segments
        // and the text tools read `l10n::plain` of it.
        crate::l10n::with_refs(|| Battle::new(input, rules, book).run())
    } else {
        // Forecasts run these many times and keep no log, so skip building its text.
        crate::l10n::quiet(|| Battle::new(input, rules, book).run())
    }
}

/// 轮到一个单位行动时可以做的一件事（逐步推进，`docs/architecture.md`“战斗层”）。`target` 是
/// 这一波场上单位的下标（[`Ask::units`] 的顺序）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Pick {
    /// 用一个主动技能打 `target`。`order` 是指令优先表里挑出它的那一条（玩家自己挑的没有）。
    Skill {
        skill: String,
        target: usize,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        order: Option<usize>,
    },
    /// 紧急撤退（只有己方能选；战斗就此结束）。
    Retreat,
    /// 这一回合不再行动。
    Pass,
}

impl Pick {
    /// 不看 `order`：玩家挑的和优先表挑的同一技能、同一目标算同一件事。
    pub fn same(&self, other: &Pick) -> bool {
        match (self, other) {
            (
                Pick::Skill { skill, target, .. },
                Pick::Skill {
                    skill: s,
                    target: t,
                    ..
                },
            ) => skill == s && target == t,
            _ => self == other,
        }
    }
}

/// 一次要做的决定：谁、在第几波第几回合，指令优先表会怎么选（`preset`），以及能选什么
/// （`options`：手上付得起的主动技能和各自打得到的目标，己方还能撤退，总能不再行动）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ask {
    pub wave: u8,
    pub round: u8,
    /// 轮到的单位（这一波场上单位的下标）。
    pub unit: usize,
    pub side: Side,
    /// 这一波场上单位的 key，按下标。
    pub units: Vec<String>,
    pub preset: Pick,
    pub options: Vec<Pick>,
}

/// 这一问交给选择者（[`crate::rules::turns::Decide`]）：优先表照 `preset` 答。
impl turns::Question for Ask {
    type Pick = Pick;
    fn preset(&self) -> Pick {
        self.preset.clone()
    }
}

/// 选择者：轮到谁行动时由它定做什么（回合骨架的 [`turns::Decide`]，问的是 [`Ask`]）。返回
/// `None` 就在这里停下（[`play`] 交回这一问）。不在 `options` 里的选择当作优先表的选择。被动
/// （PP）技能和反应不问它，两边完全一样。
pub use turns::Decide;
/// 指令优先表：每一问都选 `preset`（自动战斗就是这样打的）。
pub use turns::Preset;
/// 按一串已经做好的选择依次回答，用完就停下：逐步推进时存的就是这串选择。
pub type Replay<'p> = turns::Replay<'p, Pick>;

/// 逐步推进的一步的结果：停在一问上，或者打完了。
#[derive(Clone, Debug)]
pub enum Progress {
    Asking(Ask),
    Done(BattleReport),
}

/// 由 `decide` 来选主动技能地打一场；它停下时交回那一问（[`Progress::Asking`]）。
pub fn play<'a>(
    input: &'a BattleInput,
    rules: Rules,
    book: Book<'a>,
    decide: &mut dyn Decide<Ask>,
) -> Progress {
    let go = || {
        let mut b = Battle::new(input, rules, book);
        b.decide = Some(decide);
        match b.fight() {
            Ok(r) => Progress::Done(r),
            Err(a) => Progress::Asking(a),
        }
    };
    if input.record {
        crate::l10n::with_refs(go)
    } else {
        crate::l10n::quiet(go)
    }
}

/// 逐步推进：按这个游戏的规则书，从头带着已经做好的选择 `picks` 打，到下一问停下。战斗是纯
/// 函数，所以“接着打”就是带着多一个选择重放；要存的只是这串选择。
pub fn step(input: &BattleInput, picks: &[Pick]) -> Progress {
    let mut replay = Replay::new(picks);
    play(input, Rules::of_balance(), Book::of_content(), &mut replay)
}

impl<'a, 'd> Battle<'a, 'd> {
    /// 按这个游戏的规则书（测试里直接摆一场用）。
    #[cfg(test)]
    fn of(input: &'a BattleInput) -> Self {
        Battle::new(input, Rules::of_balance(), Book::of_content())
    }

    fn new(input: &'a BattleInput, rules: Rules, book: Book<'a>) -> Self {
        Battle {
            input,
            rules,
            book,
            units: Vec::new(),
            scene: Subs::build(input.scene.iter().map(|(_, s)| s.when.hears())),
            log: Vec::new(),
            next_id: 1,
            wave: 0,
            round: 0,
            applied: Stacks::default(),
            consumed: Stacks::default(),
            warden_gain: 0,
            tag_reactions: Vec::new(),
            row_uses: Default::default(),
            reacted: Vec::new(),
            absorbed: 0,
            foe_hurt: 0,
            shield_rounds: 0,
            foe_rows: Vec::new(),
            put_on_foes: Vec::new(),
            no_spill: false,
            decide: None,
            paused: None,
            outcome: Outcome::Victory,
            waves_cleared: 0,
            lost_wave: None,
            rounds: 0,
            gap: 0,
            gap0: 0,
        }
    }

    // ---- logging -----------------------------------------------------------

    #[allow(clippy::too_many_arguments)]
    fn push(
        &mut self,
        kind: LogKind,
        cause: Option<u32>,
        depth: u8,
        actor: Option<usize>,
        target: Option<usize>,
        source: Option<&str>,
        amount: i32,
        text: String,
        formula: Option<String>,
        tags: Vec<Tag>,
    ) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        if self.input.record {
            let actor_entity = actor.and_then(|i| self.units[i].entity);
            let actor = actor.map(|i| self.units[i].name.to_string());
            let target = target.map(|i| self.units[i].name.to_string());
            let snap = self
                .units
                .iter()
                .map(|u| SnapUnit {
                    name: u.name.to_string(),
                    icon: u.icon.to_string(),
                    side: u.side,
                    front: u.row == Row::Front,
                    hp: u.n[Num::Hp].max(0),
                    max_hp: u.n[Num::MaxHp],
                    shield: u.n[Num::Shield],
                    pp: u.pp.now,
                    tags: u.tags.clone(),
                    alive: u.alive,
                    support: u.support,
                    host: u.host.map(|h| self.units[h].name.to_string()),
                })
                .collect();
            self.log.push(LogEntry {
                actor_entity,
                id,
                cause,
                depth,
                wave: self.wave,
                round: self.round,
                kind,
                actor,
                target,
                source: source.map(|s| s.to_string()),
                amount,
                text,
                formula,
                tags,
                snap,
            });
        }
        id
    }

    fn rec(&self) -> bool {
        self.input.record
    }

    // ---- setup -------------------------------------------------------------

    /// A unit enters, and then what it carries in its slots (`UnitSpec::fitted`), slot by slot,
    /// each with what it carries in turn.
    fn spawn(&mut self, spec: &'a UnitSpec, side: Side) {
        let idx = self.spawn_one(spec, side, None);
        self.spawn_fitted(spec, side, idx);
    }

    fn spawn_fitted(&mut self, spec: &'a UnitSpec, side: Side, host: usize) {
        for f in &spec.fitted {
            let idx = self.spawn_one(f, side, Some(host));
            self.spawn_fitted(f, side, idx);
        }
    }

    fn spawn_one(&mut self, spec: &'a UnitSpec, side: Side, host: Option<usize>) -> usize {
        // Order of entry among the side's units in that row: the column of a unit without one
        // (what rides in a slot stands nowhere).
        let same_row = self
            .units
            .iter()
            .filter(|u| u.side == side && u.row == spec.row && !u.support && u.host.is_none())
            .count() as u16;
        // Units that are nobody outside the battle get a number from the high band for as long
        // as it lasts.
        let mut u = Unit::from_spec(
            &self.book,
            spec,
            side,
            same_row,
            EntityId(HIGH + self.units.len() as u32),
        );
        let idx = self.units.len();
        u.resonance_used = false;
        u.host = host;
        self.units.push(u);
        self.reacted.push(0);
        // Start tags: the spec's, then what the unit's own sentences put on as it enters (some
        // only in defence), the cycle's battle-wide tags, and what the occasion puts on everyone
        // of its side (`scene`). Who hears is settled before any of it lands.
        let enter = Ev::of(Event::new(EventKind::Enter).on(idx));
        let own: Vec<&'a Sentence> = self.heard(Ear::On, &enter).map(|(_, _, s)| s).collect();
        let site: Vec<(&'a Source, &'a Sentence)> = self.heard_scene(side, idx, &enter).collect();
        for &(tag, n) in &spec.start_tags {
            self.add_tag(idx, tag, n, None, 0, false);
        }
        for s in own {
            let mut cx = Cx::new(Mode::Enter, idx, idx);
            self.perform(&mut cx, &s.then);
        }
        let extra = match side {
            Side::Ally => &self.input.ally_tags,
            Side::Enemy => &self.input.enemy_tags,
        };
        for &(tag, n) in extra {
            self.add_tag(idx, tag, n, None, 0, false);
        }
        for (src, s) in site {
            let before = self.units[idx].tags.clone();
            let mut cx = Cx::new(Mode::Enter, idx, idx).from(src);
            self.perform(&mut cx, &s.then);
            // A building entering a defence (反应表的守城行): the report says who gave what.
            if self.rec() && src.kind == crate::mech::battle::report::SourceKind::Building {
                for o in &s.then {
                    let Then::Add { tag: Some(tag), .. } = o else {
                        continue;
                    };
                    let n = self.units[idx].tags[tag.idx()] - before[tag.idx()];
                    if n <= 0 {
                        continue;
                    }
                    let text = t!(
                        "battle.log.muster",
                        src = src.name(),
                        name = self.units[idx].said(),
                        n = n,
                        tag = tag.said()
                    );
                    self.push(
                        LogKind::Facility,
                        None,
                        0,
                        None,
                        Some(idx),
                        Some(&src.label()),
                        n,
                        text,
                        None,
                        vec![*tag],
                    );
                }
            }
        }
        idx
    }

    /// 守城时入场的建筑，打完一波以后对每个还站着的守军做它们的 `do`（`Setting::mend`）。
    fn mend(&mut self) {
        let input = self.input;
        for (src, steps) in &input.setting.mend {
            let allies: Vec<usize> = self.living(Side::Ally).collect();
            for a in allies {
                let mut cx = Cx::new(Mode::Mend, a, a).from(src);
                self.perform(&mut cx, steps);
                let healed = cx.dealt;
                let cleared: Vec<Tag> = cx.consumed.iter().map(|(t, _)| *t).collect();
                if self.rec() && (healed > 0 || !cleared.is_empty()) {
                    let names: Vec<String> = cleared.iter().map(|t| t.said()).collect();
                    let text = match (healed > 0, cleared.is_empty()) {
                        (true, true) => t!(
                            "battle.log.mend_heal",
                            src = src.name(),
                            name = self.units[a].said(),
                            hp = healed
                        ),
                        (false, _) => t!(
                            "battle.log.mend_clear",
                            src = src.name(),
                            name = self.units[a].said(),
                            tags = names.join(&t!("battle.sep.list"))
                        ),
                        (true, false) => t!(
                            "battle.log.mend_both",
                            src = src.name(),
                            name = self.units[a].said(),
                            hp = healed,
                            tags = names.join(&t!("battle.sep.list"))
                        ),
                    };
                    self.push(
                        LogKind::Facility,
                        None,
                        0,
                        None,
                        Some(a),
                        Some(&src.label()),
                        healed,
                        text,
                        None,
                        cleared,
                    );
                }
            }
        }
    }

    /// The units standing on the field for `side`: alive, not a fixture, not riding in a slot.
    fn living(&self, side: Side) -> impl Iterator<Item = usize> + '_ {
        self.units
            .iter()
            .enumerate()
            .filter(move |(_, u)| u.side == side && u.alive && !u.support && u.host.is_none())
            .map(|(i, _)| i)
    }

    /// Living units plus fixtures and what rides in slots of the living: everyone who can react
    /// or lend a rule.
    fn present<'s>(&'s self, side: Side) -> impl Iterator<Item = usize> + use<'s, 'a, 'd> {
        (0..self.units.len()).filter(move |&i| self.units[i].side == side && self.active(i))
    }

    /// Alive, and so is every host it rides on (a host that falls takes its slots out).
    fn active(&self, u: usize) -> bool {
        let mut x = u;
        loop {
            if !self.units[x].alive {
                return false;
            }
            match self.units[x].host {
                Some(h) => x = h,
                None => return true,
            }
        }
    }

    /// Whom `to` names, counted from unit `t` (the shared words of `Toward`, as in the gives):
    /// peers on the field (all, the ones touching it, the ones in its column); its host and the
    /// hosts above (`up`); what rides in its slots and in theirs (`down`, by category tag); its
    /// whole side, riders included (`side`, by category tag). Never `t`, never the fallen.
    fn toward(&self, t: usize, to: &crate::data::defs::Toward) -> Vec<usize> {
        use crate::data::defs::{PeerPick, Toward};
        let side = self.units[t].side;
        let has = |u: usize, with: &Option<String>| {
            with.as_ref()
                .is_none_or(|c| self.units[u].cats.iter().any(|x| x == c))
        };
        let at = |u: usize| (self.units[u].row, self.units[u].column);
        let mut out: Vec<usize> = match to {
            Toward::Peers(pick) => self
                .living(side)
                .filter(|x| match pick {
                    PeerPick::All => true,
                    PeerPick::Adjacent => touching(at(t), at(*x)),
                    PeerPick::SameColumn => self.units[*x].column == self.units[t].column,
                })
                .collect(),
            Toward::Up(n) => {
                let mut v = Vec::new();
                let (mut x, mut d) = (self.units[t].host, 1u8);
                while let Some(h) = x {
                    if !n.covers(d) {
                        break;
                    }
                    v.push(h);
                    x = self.units[h].host;
                    d = d.saturating_add(1);
                }
                v
            }
            Toward::Down(dn) => {
                let mut v = Vec::new();
                let mut level = vec![t];
                let mut d = 1u8;
                while !level.is_empty() && dn.n.covers(d) {
                    let next: Vec<usize> = level.iter().flat_map(|h| self.riders(*h)).collect();
                    v.extend(next.iter().copied().filter(|x| has(*x, &dn.with)));
                    level = next;
                    d = d.saturating_add(1);
                }
                v
            }
            Toward::Side(kin) => (0..self.units.len())
                .filter(|x| {
                    self.units[*x].side == side && !self.units[*x].support && has(*x, &kin.with)
                })
                .collect(),
            Toward::Space(_) | Toward::Foes(_) => vec![],
        };
        out.retain(|x| *x != t && self.active(*x));
        out
    }

    /// What rides directly in `host`'s slots, slot by slot.
    fn riders(&self, host: usize) -> Vec<usize> {
        (0..self.units.len())
            .filter(|&i| self.units[i].host == Some(host))
            .collect()
    }

    fn side_alive(&self, side: Side) -> bool {
        self.units
            .iter()
            .any(|u| u.side == side && u.alive && !u.support && u.host.is_none())
    }

    // ---- main loop ---------------------------------------------------------

    fn run(self) -> BattleReport {
        self.fight()
            .unwrap_or_else(|_| unreachable!("nobody decides, nothing pauses"))
    }

    /// 打一场；选择者停下时交回那一问。回合骨架是 [`crate::rules::turns`]：一波是一段，这里实现
    /// 它的 [`Turns`]。
    fn fight(mut self) -> Result<BattleReport, Ask> {
        let input = self.input;
        for spec in &input.allies {
            self.spawn(spec, Side::Ally);
        }
        let total_waves = input.waves.len() as u8;
        turns::run(&mut self);
        if let Some(ask) = self.paused.take() {
            return Err(ask);
        }
        let outcome = self.outcome;
        let waves_cleared = self.waves_cleared;
        let lost_wave = self.lost_wave;
        let rounds = self.rounds;

        if outcome == Outcome::Victory {
            let text = t!("battle.log.victory", waves = total_waves);
            self.push(
                LogKind::End,
                None,
                0,
                None,
                None,
                None,
                0,
                text,
                None,
                vec![],
            );
        }

        let units = self
            .units
            .iter()
            .filter(|u| u.side == Side::Ally)
            .map(|u| UnitReport {
                host: u.host.map(|h| self.units[h].key.to_string()),
                entity: u.entity,
                key: u.key.to_string(),
                name: u.name.to_string(),
                icon: u.icon.to_string(),
                side: u.side,
                alive: u.alive,
                hp: u.n[Num::Hp].max(0),
                max_hp: u.n[Num::MaxHp],
                dealt: u.dealt,
                taken: u.taken,
                healed: u.healed,
                reactions: u.reactions,
                tags_received: u.tags_received.clone(),
                tags_consumed: u.tags_consumed,
                end_tags: u.tags.clone(),
            })
            .collect();

        let unmet = self
            .put_on_foes
            .iter()
            .filter(|(t, _, met)| !met && self.consumed[t.idx()] == 0)
            .map(|(t, n, _)| (*t, *n))
            .collect();
        Ok(BattleReport {
            kind: input.kind,
            outcome,
            waves_cleared,
            total_waves,
            rounds,
            lost_wave,
            yield_bp: outcome.yield_bp(),
            applied: self.applied,
            consumed: self.consumed,
            warden_gain: self.warden_gain,
            reactions: self.tag_reactions,
            foe_reactions: self.foe_rows,
            unmet,
            shields: crate::mech::battle::report::ShieldRead {
                absorbed: self.absorbed,
                hurt: self.foe_hurt,
                rounds: self.shield_rounds,
            },
            units,
            foes_hp: self
                .units
                .iter()
                .filter(|u| u.side == Side::Enemy && u.host.is_none())
                .map(|u| if u.alive { u.n[Num::Hp].max(0) } else { 0 })
                .collect(),
            log: self.log,
        })
    }

    /// One unit's actions this round, while it stands and has action points; true when it calls
    /// an emergency retreat (the battle ends there).
    fn turn(&mut self, actor: usize) -> bool {
        let mut safety = 0;
        while self.active(actor) && self.units[actor].ap.left() && safety < self.rules.max_actions {
            safety += 1;
            if !self.side_alive(Side::Enemy) || !self.side_alive(Side::Ally) {
                break;
            }
            // 打断: this action is lost.
            if self.units[actor].skip > 0 {
                self.units[actor].skip -= 1;
                self.units[actor].ap.spend(1);
                if self.rec() {
                    let text = t!("battle.log.interrupted", name = self.units[actor].said());
                    self.push(
                        LogKind::Tag,
                        None,
                        0,
                        None,
                        Some(actor),
                        None,
                        0,
                        text,
                        None,
                        vec![],
                    );
                }
                continue;
            }
            match self.decided(actor) {
                Some(Choice::Skill {
                    skill,
                    target,
                    rule,
                }) => self.act(actor, &skill, target, rule),
                Some(Choice::Emergency) => {
                    let text = t!(
                        "battle.log.retreat_emergency",
                        name = self.units[actor].said()
                    );
                    self.push(
                        LogKind::Retreat,
                        None,
                        0,
                        Some(actor),
                        None,
                        None,
                        0,
                        text,
                        None,
                        vec![],
                    );
                    return true;
                }
                // Paused: the battle stops here (`fight` hands the question back).
                None if self.paused.is_some() => return true,
                None => break,
            }
        }
        false
    }

    fn turn_order(&self) -> Vec<usize> {
        let mut order: Vec<usize> = (0..self.units.len())
            .filter(|i| {
                let u = &self.units[*i];
                // A building standing with the defenders takes a turn only if it has something
                // of its own to do (`defs::of_facility`: action points for a skill it uses).
                u.alive && (!u.support || u.ap.max > 0) && u.host.is_none()
            })
            .collect();
        order.sort_by(|&a, &b| {
            let ua = &self.units[a];
            let ub = &self.units[b];
            ub.n[Num::Spd]
                .cmp(&ua.n[Num::Spd])
                .then_with(|| (ua.side != Side::Ally).cmp(&(ub.side != Side::Ally)))
                .then_with(|| (ua.row != Row::Front).cmp(&(ub.row != Row::Front)))
                .then_with(|| ua.column.cmp(&ub.column))
                .then_with(|| a.cmp(&b))
        });
        order
    }

    // ---- choosing an action ------------------------------------------------

    fn cond_ok(&self, a: usize, cond: &Cond) -> bool {
        let me = &self.units[a];
        let own = me.side;
        let opp = own.other();
        match cond {
            Cond::Always => true,
            Cond::SelfHpBelow { pct } => me.hp_pct_lt(*pct),
            Cond::SelfHpAbove { pct } => !me.hp_pct_lt(*pct),
            Cond::AllyHpBelow { pct } => self.living(own).any(|i| self.units[i].hp_pct_lt(*pct)),
            Cond::EnemyHasTag { tag } => {
                self.living(opp).any(|i| self.units[i].tags[tag.idx()] > 0)
            }
            Cond::SelfHasTag { tag } => tag.held_in().any(|t| me.tags[t.idx()] > 0),
            Cond::EnemyTagAtLeast { tag, n } => self
                .living(opp)
                .any(|i| self.units[i].tags[tag.idx()] >= *n),
            Cond::AnyTagAtLeast { n } => self
                .living(opp)
                .any(|i| Tag::stacking().any(|t| self.units[i].tags[t.idx()] >= *n)),
            Cond::EnemyCountAtLeast { n } => self.living(opp).count() as i32 >= *n,
            Cond::WaveAtLeast { n } => self.wave as i32 >= *n,
            Cond::RoundAtLeast { n } => self.round as i32 >= *n,
        }
    }

    /// The tag an order is about: the one its conditions name, else the one its skill feeds on.
    fn rule_tag(o: &Order, skill: &Sentence) -> Option<Tag> {
        o.conds
            .iter()
            .find_map(|c| match c {
                Check::Rule(Cond::EnemyHasTag { tag } | Cond::EnemyTagAtLeast { tag, .. }) => {
                    Some(*tag)
                }
                _ => None,
            })
            .or_else(|| {
                skill.then.iter().find_map(|e| match e {
                    Then::Damage {
                        consume: Some(b), ..
                    }
                    | Then::Damage { bonus: Some(b), .. } => Some(b.tag),
                    _ => None,
                })
            })
    }

    /// What `a` does next: its orders' pick (`choose`), or the decider's when there is one. A
    /// decider that stops leaves the question in `paused` and nothing is done.
    fn decided(&mut self, a: usize) -> Option<Choice> {
        let preset = self.choose(a);
        if self.decide.is_none() {
            return preset;
        }
        let ask = self.ask(a, &preset);
        let picked = self.decide.as_mut().unwrap().decide(&ask);
        let Some(pick) = picked else {
            self.paused = Some(ask);
            return None;
        };
        if pick.same(&ask.preset) || !ask.options.iter().any(|o| o.same(&pick)) {
            return preset;
        }
        match pick {
            Pick::Skill { skill, target, .. } => Some(Choice::Skill {
                skill,
                target,
                rule: None,
            }),
            Pick::Retreat => Some(Choice::Emergency),
            Pick::Pass => None,
        }
    }

    /// The question put to the decider when `a` is to act: what its orders would do, and what it
    /// can do (the ordered skills it holds and can pay for, each at whoever it can reach).
    fn ask(&self, a: usize, preset: &Option<Choice>) -> Ask {
        let me = &self.units[a];
        let preset = match preset {
            Some(Choice::Skill {
                skill,
                target,
                rule,
            }) => Pick::Skill {
                skill: skill.clone(),
                target: *target,
                order: *rule,
            },
            Some(Choice::Emergency) => Pick::Retreat,
            None => Pick::Pass,
        };
        let mut options = Vec::new();
        for skill in me.skills.iter() {
            let Some(sk) = self.book.skills.get(skill) else {
                continue;
            };
            let sen = &sk.rule;
            if sen.when != When::Ordered || !me.ap.can(sen.cost.ap) {
                continue;
            }
            let ally = sen.who == (Who::Ordered { ally: true });
            if !ally && self.out_of_reach(sk.range) {
                continue;
            }
            let side = if ally { me.side } else { me.side.other() };
            let mut reach: Vec<usize> = self.living(side).collect();
            if !ally && sk.range == crate::data::Range::Melee {
                let front: Vec<usize> = reach
                    .iter()
                    .copied()
                    .filter(|i| self.units[*i].row == Row::Front)
                    .collect();
                if !front.is_empty() {
                    reach = front;
                }
            }
            for target in reach {
                options.push(Pick::Skill {
                    skill: skill.clone(),
                    target,
                    order: None,
                });
            }
        }
        if me.side == Side::Ally {
            options.push(Pick::Retreat);
        }
        options.push(Pick::Pass);
        Ask {
            wave: self.wave,
            round: self.round,
            unit: a,
            side: me.side,
            units: self.units.iter().map(|u| u.key.to_string()).collect(),
            preset,
            options,
        }
    }

    /// 还没贴身时近战技能打不到对面（远程、支援照常）。
    fn out_of_reach(&self, range: crate::data::Range) -> bool {
        self.gap > 0 && range == crate::data::Range::Melee
    }

    fn choose(&self, a: usize) -> Option<Choice> {
        let me = &self.units[a];
        let ok = |o: &Order| o.conds.iter().all(|c| self.holds(a, &Ev::none(), c));
        for (ri, g) in me.orders.iter().enumerate() {
            if !g.on {
                continue;
            }
            match &g.act {
                Do::Leave { planned: true } => continue,
                Do::Leave { planned: false } => {
                    if me.side == Side::Ally && ok(g) {
                        return Some(Choice::Emergency);
                    }
                }
                Do::Skill(skill) => {
                    let Some(sk) = self.book.skills.get(skill) else {
                        continue;
                    };
                    let sen = &sk.rule;
                    if sen.when != When::Ordered
                        || !me.skills.contains(skill)
                        || !me.ap.can(sen.cost.ap)
                    {
                        continue;
                    }
                    if !ok(g) {
                        continue;
                    }
                    if sen.who != (Who::Ordered { ally: true }) && self.out_of_reach(sk.range) {
                        continue;
                    }
                    let tag = Self::rule_tag(g, sen);
                    if let Some(t) = self.select_target(
                        a,
                        sen.who == (Who::Ordered { ally: true }),
                        sk.range == crate::data::Range::Melee,
                        g.target,
                        tag,
                    ) {
                        return Some(Choice::Skill {
                            skill: skill.clone(),
                            target: t,
                            rule: Some(ri),
                        });
                    }
                }
            }
        }
        None
    }

    fn select_target(
        &self,
        a: usize,
        ally: bool,
        melee: bool,
        sel: Target,
        tag: Option<Tag>,
    ) -> Option<usize> {
        let me = &self.units[a];
        let side = if ally { me.side } else { me.side.other() };
        let mut cands: Vec<usize> = self.living(side).collect();
        if cands.is_empty() {
            return None;
        }
        if ally {
            return match sel {
                Target::SelfUnit => Some(a),
                _ => {
                    cands.sort_by(|&x, &y| {
                        let ux = &self.units[x];
                        let uy = &self.units[y];
                        // Lowest HP ratio first: compare hp_x / max_x with hp_y / max_y without division.
                        ((ux.n[Num::Hp] as i64) * (uy.n[Num::MaxHp] as i64))
                            .cmp(&((uy.n[Num::Hp] as i64) * (ux.n[Num::MaxHp] as i64)))
                            .then_with(|| self.default_cmp(x, y))
                    });
                    cands.first().copied()
                }
            };
        }
        if sel == Target::SelfUnit {
            return None;
        }
        cands = self.reachable(a, melee, cands);
        match sel {
            Target::Default | Target::LowestAlly | Target::SelfUnit => {
                cands.sort_by(|&x, &y| self.default_cmp(x, y));
            }
            Target::FrontLowest => cands.sort_by(|&x, &y| {
                let (ux, uy) = (&self.units[x], &self.units[y]);
                (ux.row != Row::Front)
                    .cmp(&(uy.row != Row::Front))
                    .then(ux.n[Num::Hp].cmp(&uy.n[Num::Hp]))
                    .then_with(|| self.default_cmp(x, y))
            }),
            Target::BackFirst => cands.sort_by(|&x, &y| {
                let (ux, uy) = (&self.units[x], &self.units[y]);
                (ux.row != Row::Back)
                    .cmp(&(uy.row != Row::Back))
                    .then(ux.n[Num::Hp].cmp(&uy.n[Num::Hp]))
                    .then_with(|| self.default_cmp(x, y))
            }),
            Target::HighestAtk => cands.sort_by(|&x, &y| {
                self.units[y].n[Num::Atk]
                    .cmp(&self.units[x].n[Num::Atk])
                    .then_with(|| self.default_cmp(x, y))
            }),
            Target::WithTag => {
                cands.retain(|i| match tag {
                    Some(t) => self.units[*i].tags[t.idx()] > 0,
                    None => self.units[*i].total_tags() > 0,
                });
                cands.sort_by(|&x, &y| {
                    self.units[x].n[Num::Hp]
                        .cmp(&self.units[y].n[Num::Hp])
                        .then_with(|| self.default_cmp(x, y))
                });
            }
            Target::MostTags => cands.sort_by(|&x, &y| {
                self.units[y]
                    .total_tags()
                    .cmp(&self.units[x].total_tags())
                    .then_with(|| self.default_cmp(x, y))
            }),
        }
        cands.first().copied()
    }

    /// 挑对象的第一步：`a` 这一下够得着候选里的哪几个（挑法的第二步再按指令排先后）。现在的
    /// 规矩是前后排：近战打得到前排就只打前排，前排没人了才打后排；远程谁都够得着。按位置挑对象的
    /// 玩法（小地图上按格子算射程）换的就是这一步。
    fn reachable(&self, _a: usize, melee: bool, cands: Vec<usize>) -> Vec<usize> {
        if !melee {
            return cands;
        }
        let front: Vec<usize> = cands
            .iter()
            .copied()
            .filter(|i| self.units[*i].row == Row::Front)
            .collect();
        if front.is_empty() {
            cands
        } else {
            front
        }
    }

    fn default_cmp(&self, x: usize, y: usize) -> std::cmp::Ordering {
        let (ux, uy) = (&self.units[x], &self.units[y]);
        (ux.row != Row::Front)
            .cmp(&(uy.row != Row::Front))
            .then(ux.column.cmp(&uy.column))
            .then(x.cmp(&y))
    }

    fn fill(
        &mut self,
        id: u32,
        text: String,
        formula: Option<String>,
        tags: Vec<Tag>,
        amount: i32,
        rule: Option<String>,
    ) {
        if let Some(e) = self.log.iter_mut().rev().find(|e| e.id == id) {
            e.text = match rule {
                Some(r) => t!("battle.rule_note", text = text, rule = r),
                None => text,
            };
            e.formula = formula;
            e.tags = tags;
            e.amount = amount;
        }
    }
}

mod audit;
mod effects;
mod listen;
mod verbs;

/// 一波是一段：开一波换上敌人，每回合开头补点数、自己的规则和持续伤害，按速度轮到，挂在槽里的
/// 跟着宿主；一边倒光这一波就了结。
impl<'a, 'd> Turns for Battle<'a, 'd> {
    type Who = usize;
    /// 这一波了结时谁还站着：清光了敌人是 `true`。
    type End = bool;

    fn segments(&self) -> usize {
        self.input.waves.len()
    }

    fn rounds(&self) -> u32 {
        u32::from(self.rules.max_rounds) + u32::from(self.gap0)
    }

    fn open_segment(&mut self, seg: usize) {
        self.gap0 = self.input.setting.closing.get(seg).copied().unwrap_or(0);
        self.gap = self.gap0;
        let total_waves = self.input.waves.len() as u8;
        self.wave = seg as u8 + 1;
        // Clear the previous wave's enemies but keep ally state (HP, tags) between waves.
        let keep: Vec<bool> = self.units.iter().map(|u| u.side == Side::Ally).collect();
        let mut k = 0;
        self.units.retain(|_| {
            let r = keep[k];
            k += 1;
            r
        });
        // Round numbers restart in each wave; surviving allies keep only the remaining
        // duration of a reaction card. Expire it before any new enemy's entry effects.
        if seg > 0 {
            for u in &mut self.units {
                for card in Tag::cards() {
                    let until = &mut u.card_until[card.idx()];
                    *until = (*until - i32::from(self.round)).max(0);
                    if *until == 0 {
                        u.tags[card.idx()] = 0;
                    }
                }
            }
        }
        self.round = 0;
        self.reacted = vec![0; self.units.len()];
        self.row_uses.clear();
        for spec in &self.input.waves[seg] {
            self.spawn(spec, Side::Enemy);
        }
        if self.rec() {
            let names: Vec<String> = self
                .units
                .iter()
                .filter(|u| u.side == Side::Enemy)
                .map(|u| {
                    t!(
                        "battle.wave.enemy",
                        name = u.name,
                        row = t!(if u.row == Row::Front {
                            "battle.row.front"
                        } else {
                            "battle.row.back"
                        })
                    )
                })
                .collect();
            let text = t!(
                "battle.wave.engaged",
                wave = self.wave,
                total = total_waves,
                names = names.join(&t!("battle.sep.list"))
            );
            self.push(
                LogKind::Wave,
                None,
                0,
                None,
                None,
                None,
                0,
                text,
                None,
                vec![],
            );
        }
        self.muster_skills();
    }

    fn open_round(&mut self, _: usize, round: u32) {
        let r = round as u8;
        self.round = r;
        self.rounds += 1;
        for u in self.units.iter_mut().filter(|u| u.alive) {
            u.ap.fill();
            u.pp.fill();
            u.resonance_used = false;
            // 反应牌 stay to the end of their round.
            for card in Tag::cards() {
                if u.card_until[card.idx()] < r as i32 {
                    u.tags[card.idx()] = 0;
                }
            }
        }
        self.row_uses.retain(|per_target| per_target);
        if self.rec() {
            self.push(
                LogKind::Round,
                None,
                0,
                None,
                None,
                None,
                0,
                t!("battle.log.round", round = r),
                None,
                vec![],
            );
        }
        if self.gap > 0 && self.rec() {
            self.push(
                LogKind::Round,
                None,
                0,
                None,
                None,
                None,
                0,
                t!("battle.log.closing", n = self.gap),
                None,
                vec![],
            );
        }
        // A unit's own rules first (a core shields itself anew), then the tags that hurt.
        self.round_rules();
        self.dots();
    }

    fn settled(&self) -> Option<bool> {
        if !self.side_alive(Side::Enemy) {
            Some(true)
        } else if !self.side_alive(Side::Ally) {
            Some(false)
        } else {
            None
        }
    }

    fn order(&mut self) -> Vec<usize> {
        self.turn_order()
    }

    fn attached(&self, host: usize) -> Vec<usize> {
        self.riders(host)
    }

    fn may_go(&self, who: usize) -> bool {
        self.active(who)
    }

    fn turn(&mut self, who: usize, host: Option<usize>) -> Flow {
        if let Some(host) = host {
            if self.rec() && self.units[who].ap.left() {
                let text = t!(
                    "battle.log.rider_turn",
                    name = self.units[who].said(),
                    host = self.units[host].said()
                );
                self.push(
                    LogKind::Extra,
                    None,
                    0,
                    Some(who),
                    None,
                    None,
                    0,
                    text,
                    None,
                    vec![],
                );
            }
        }
        if self.turn(who) {
            // Paused on a question, or an emergency retreat: the battle ends here.
            if self.paused.is_none() {
                self.outcome = Outcome::Emergency;
            }
            return Flow::Halt;
        }
        Flow::Go
    }

    fn close_round(&mut self, _: usize, _: u32) {
        if self
            .living(Side::Enemy)
            .any(|u| self.units[u].n[Num::Shield] > 0)
        {
            self.shield_rounds += 1;
        }
        if self.gap > 0 {
            self.gap -= 1;
            if self.gap == 0 && self.rec() {
                self.push(
                    LogKind::Round,
                    None,
                    0,
                    None,
                    None,
                    None,
                    0,
                    t!("battle.log.contact"),
                    None,
                    vec![],
                );
            }
        }
    }

    fn close_segment(&mut self, seg: usize, end: Option<bool>) -> Flow {
        let total_waves = self.input.waves.len() as u8;
        if end != Some(true) {
            self.outcome = Outcome::Wipe;
            self.lost_wave = Some(self.wave);
            let text = if self.side_alive(Side::Ally) {
                t!(
                    "battle.log.timeout",
                    wave = self.wave,
                    rounds = self.rules.max_rounds
                )
            } else {
                t!("battle.log.wipe", wave = self.wave)
            };
            self.push(
                LogKind::End,
                None,
                0,
                None,
                None,
                None,
                0,
                text,
                None,
                vec![],
            );
            return Flow::Halt;
        }
        self.waves_cleared += 1;

        // Defence breather: the neighbourhood patches up the defenders between waves.
        if self.input.setting.heal_bp > 0 && (seg as u8) + 1 < total_waves {
            let bp = self.input.setting.heal_bp;
            let allies: Vec<usize> = self.living(Side::Ally).collect();
            for a in allies {
                let amount = (self.units[a].n[Num::MaxHp] as i64 * bp as i64 / 10_000) as i32;
                let before = self.units[a].n[Num::Hp];
                self.units[a].n[Num::Hp] = (before + amount).min(self.units[a].n[Num::MaxHp]);
                let healed = self.units[a].n[Num::Hp] - before;
                if healed > 0 && self.rec() {
                    let text = t!(
                        "battle.log.breather",
                        name = self.units[a].said(),
                        hp = healed
                    );
                    let formula = Some(t!(
                        "battle.formula.max_hp",
                        max = self.units[a].n[Num::MaxHp],
                        pct = pct(bp as i64),
                        n = amount
                    ));
                    self.push(
                        LogKind::Facility,
                        None,
                        0,
                        None,
                        Some(a),
                        Some("breather"),
                        healed,
                        text,
                        formula,
                        vec![],
                    );
                }
            }
        }

        // Buildings that entered the defence patch the defenders up too (反应表的守城行).
        if (seg as u8) + 1 < total_waves {
            self.mend();
        }

        // Planned retreat is only possible between waves.
        if (seg as u8) + 1 < total_waves {
            let allies: Vec<usize> = self.living(Side::Ally).collect();
            for a in allies {
                let leaves = self.units[a].orders.iter().any(|g| {
                    g.on && g.act == (Do::Leave { planned: true })
                        && g.conds.iter().all(|c| self.holds(a, &Ev::none(), c))
                });
                {
                    if leaves {
                        self.outcome = Outcome::Planned;
                        let text = t!(
                            "battle.log.retreat_planned",
                            wave = self.wave,
                            name = self.units[a].said()
                        );
                        self.push(
                            LogKind::Retreat,
                            None,
                            0,
                            Some(a),
                            None,
                            None,
                            0,
                            text,
                            None,
                            vec![],
                        );
                        return Flow::Halt;
                    }
                }
            }
        }
        Flow::Go
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mech::unit::{class_unit, enemy_spec};

    /// 按标签查表（#404）：战斗里的每一行都声明了在哪几对标签上碰面，查的时候用得上索引；
    /// 声明的标签要盖得住条件，由战报逐字节对照（`tests/golden.rs`）把关。
    #[test]
    fn every_battle_row_says_which_tags_it_meets_on() {
        let book = Book::of_content();
        for n in 0..book.target_rows.len() as u32 {
            let r = &book.reactions[book.target_rows[n as usize] as usize];
            assert!(
                book.table.pairs_of(n).next().is_some(),
                "battle row {} gives no tags to look it up by",
                r.id
            );
        }
    }

    /// 条件里写族（#456）：说的是族下任何一个。事件落下的是感电，“状态”族成立、“反应”族不成立；
    /// 对象带着族下任何一个就算带着。
    #[test]
    fn a_group_in_a_condition_means_any_tag_in_it() {
        let tag = |id: &str| Tag::named(id).unwrap();
        let (shock, erosion) = (tag("shock"), tag("erosion"));
        let (state, reaction) = (tag("fam_state"), tag("fam_reaction"));
        assert!(state.is_group() && shock.under(state) && !shock.under(reaction));
        assert_eq!(
            state.held_in().collect::<Vec<_>>(),
            Tag::states().collect::<Vec<_>>()
        );
        assert_eq!(shock.held_in().collect::<Vec<_>>(), vec![shock]);
        let input = input(
            squad(),
            vec![vec![enemy_spec("grey_hound", 1, 10_000)]],
            false,
        );
        let mut b = Battle::of(&input);
        b.spawn(&input.allies[0], Side::Ally);
        b.spawn(&input.waves[0][0], Side::Enemy);
        let foe = b.units.len() - 1;
        let ev = Ev {
            on: Some(foe),
            tag: Some(shock),
            ..Ev::none()
        };
        let holds = |b: &Battle, c: Check| b.holds(0, &ev, &c);
        assert!(holds(&b, Check::EventTag { tag: state }));
        assert!(!holds(&b, Check::EventTag { tag: reaction }));
        assert!(!holds(&b, Check::TargetHasTag { tag: state }));
        b.units[foe].tags[erosion.idx()] = 2;
        assert!(holds(&b, Check::TargetHasTag { tag: state }));
        assert!(!holds(&b, Check::TargetHasTag { tag: reaction }));
        assert!(holds(
            &b,
            Check::Pair {
                a: state,
                b: erosion
            }
        ));
        assert!(!holds(
            &b,
            Check::Pair {
                a: reaction,
                b: erosion
            }
        ));
    }

    fn squad() -> Vec<UnitSpec> {
        vec![
            class_unit("vanguard", "op:1"),
            class_unit("marksman", "op:2"),
            class_unit("technician", "op:3"),
        ]
    }

    fn input(allies: Vec<UnitSpec>, waves: Vec<Vec<UnitSpec>>, record: bool) -> BattleInput {
        BattleInput {
            kind: crate::mech::battle::report::BattleKind::Route,
            allies,
            waves,
            ally_tags: vec![],
            enemy_tags: vec![],
            scene: vec![],
            setting: Default::default(),
            record,
        }
    }

    #[test]
    fn reaction_cards_keep_only_their_remaining_rounds_across_waves() {
        use crate::mech::field::{self, Lineup, Occasion};
        let state =
            crate::mech::scene::build_named("workshop_stock", 1_700_000_000, "test").unwrap();
        let squad = state.cycle.squad_at(0).id;
        let allies: Vec<_> = state
            .cycle
            .squad_fighters(squad)
            .map(|o| crate::mech::unit::fielded(&state.cycle, o))
            .collect();
        let card = Tag::card_of("short_circuit").unwrap();
        for afterglow in [false, true] {
            let mut first = vec![
                enemy_spec("grey_hound", 1, 6000),
                enemy_spec("signal_ghost", 1, 6000),
            ];
            if afterglow {
                for foe in &mut first {
                    foe.effects
                        .push(("test".into(), Sentence::rule(Switch::Afterglow)));
                }
            }
            let second = vec![enemy_spec("rust_drone", 1, 6000)];
            let mut input = field::stage(
                &state,
                &Occasion::Route {
                    tile: crate::data::board::hq(),
                },
                Lineup::of(&allies),
                vec![Lineup::of(&first), Lineup::of(&second)],
                true,
            );
            // 震荡开场（旧随机地图的地图词条给的），让短路在第一波的最后一回合才成。
            input.ally_tags = vec![(Tag::named("shock").unwrap(), 1)];
            let full = simulate(&input);
            let has_card = |entry: &crate::mech::battle::report::LogEntry| {
                entry
                    .snap
                    .iter()
                    .any(|u| u.side == Side::Ally && u.tags[card.idx()] > 0)
            };
            assert!(full.log.iter().filter(|e| e.wave == 1).any(has_card));
            let mut rounds = full
                .log
                .iter()
                .filter(|e| e.wave == 2 && e.kind == LogKind::Round);
            assert_eq!(has_card(rounds.next().unwrap()), afterglow);
            assert!(!has_card(rounds.next().expect("second round")));
            input.record = false;
            let quiet = simulate(&input);
            assert_eq!(
                (quiet.outcome, quiet.rounds, quiet.reactions),
                (full.outcome, full.rounds, full.reactions)
            );
        }
    }

    #[test]
    fn same_input_same_report() {
        let waves = vec![vec![
            enemy_spec("grey_hound", 2, 10_000),
            enemy_spec("lamp_ghoul", 2, 10_000),
        ]];
        let a = simulate(&input(squad(), waves.clone(), true));
        let b = simulate(&input(squad(), waves, true));
        assert_eq!(
            serde_json::to_string(&a).unwrap(),
            serde_json::to_string(&b).unwrap()
        );
    }

    /// 守城时入场的医疗一类：每打完一波（最后一波不算）给还站着的守军回血、清标签，战报写建筑。
    #[test]
    fn a_building_that_entered_mends_the_defenders_between_waves() {
        use crate::data::{content, Occasion, ReactionRow};
        let (row, steps) = content()
            .rows(Occasion::Defend)
            .find_map(|r| match &r.row {
                ReactionRow::Defend(p) if !p.between_waves().is_empty() => {
                    Some((r, p.between_waves()))
                }
                _ => None,
            })
            .expect("a defend row that mends");
        let ReactionRow::Defend(p) = &row.row else {
            unreachable!()
        };
        let fac = content()
            .facilities
            .iter()
            .find(|f| p.tag.is_some_and(|t| f.tags.contains(&t)))
            .unwrap();
        let wave = || vec![enemy_spec("grey_hound", 1, 10_000)];
        let mut inp = input(squad(), vec![wave(), wave()], true);
        inp.setting = crate::mech::battle::report::Setting::defence(vec![]);
        let plain = simulate(&inp);
        inp.setting.mend = vec![(Source::building(&fac.id), steps)];
        let mended = simulate(&inp);
        let label = format!("fac:{}", fac.id);
        let lines: Vec<&LogEntry> = mended
            .log
            .iter()
            .filter(|l| l.source.as_deref() == Some(label.as_str()))
            .collect();
        assert!(!lines.is_empty());
        assert!(lines.iter().all(|l| l.wave == 1));
        let hp = |r: &BattleReport| r.units.iter().map(|u| u.hp).sum::<i32>();
        assert!(hp(&mended) >= hp(&plain));
    }

    #[test]
    fn starting_squad_beats_ring_one() {
        let waves = vec![vec![
            enemy_spec("grey_hound", 1, 10_000),
            enemy_spec("lamp_ghoul", 1, 10_000),
        ]];
        let r = simulate(&input(squad(), waves, true));
        assert_eq!(
            r.outcome,
            Outcome::Victory,
            "{:#?}",
            r.log.iter().map(|e| &e.text).collect::<Vec<_>>()
        );
    }

    #[test]
    fn deep_ring_beats_starting_squad() {
        let waves = vec![
            vec![
                enemy_spec("gate_guard", 7, 10_000),
                enemy_spec("rift_observer", 7, 10_000),
            ],
            vec![
                enemy_spec("gate_guard", 7, 10_000),
                enemy_spec("clock_crow", 7, 10_000),
            ],
        ];
        let r = simulate(&input(squad(), waves, false));
        assert_ne!(r.outcome, Outcome::Victory);
        assert_eq!(r.lost_wave, Some(1));
    }

    #[test]
    fn reactions_point_at_their_cause() {
        let waves = vec![vec![
            enemy_spec("rust_drone", 2, 10_000),
            enemy_spec("signal_ghost", 2, 10_000),
        ]];
        let r = simulate(&input(squad(), waves, true));
        let ids: Vec<u32> = r.log.iter().map(|e| e.id).collect();
        for e in r.log.iter().filter(|e| e.kind == LogKind::Reaction) {
            let cause = e.cause.expect("reaction without cause");
            assert!(ids.contains(&cause));
            assert!(cause < e.id, "cause must come first");
        }
        assert!(
            r.log.iter().any(|e| e.kind == LogKind::Reaction),
            "expected at least one PP reaction"
        );
    }

    #[test]
    fn grounding_turns_consumed_shock_into_wardenship() {
        let mut inp = input(
            squad(),
            vec![vec![
                enemy_spec("signal_ghost", 2, 10_000),
                enemy_spec("lamp_ghoul", 2, 10_000),
            ]],
            true,
        );
        let shock = Tag::named("shock").unwrap();
        let grid = content().facility("grounding_grid").unwrap();
        inp.scene = grid
            .defence
            .iter()
            .filter(|s| !s.opens())
            .map(|s| (Source::site(&grid.id), s.clone()))
            .collect();
        assert!(!inp.scene.is_empty());
        inp.setting = crate::mech::battle::report::Setting::defence(vec![]);
        let r = simulate(&inp);
        assert_eq!(r.warden_gain, r.consumed[shock.idx()]);
        assert!(
            r.consumed[shock.idx()] > 0,
            "technician should consume shock"
        );
    }

    #[test]
    fn conductor_stores_shock_and_passes_it_on() {
        let shock = Tag::named("shock").unwrap();
        let mut v = class_unit("vanguard", "op:9");
        v.effects.push((
            "conductor".into(),
            Sentence::rule(Switch::Absorb { tag: shock }),
        ));
        let mut inp = input(
            vec![v],
            vec![vec![enemy_spec("lamp_ghoul", 1, 10_000)]],
            true,
        );
        inp.ally_tags = vec![(shock, 1)];
        let r = simulate(&inp);
        assert!(
            r.log
                .iter()
                .any(|e| e.source.as_deref() == Some("conductor")),
            "conductor should fire"
        );
    }

    /// 基本反应不用研究；打出来留下同名的反应牌；研究加的行（打开了的一方）读这张牌接着打出。
    #[test]
    fn reactions_leave_cards_that_research_rows_read() {
        // The vanguard shocks; a foe that starts eroded short-circuits (`backflow` reads it).
        let erosion = Tag::named("erosion").unwrap();
        let row = content().reaction("backflow").unwrap();
        assert!(row.by_research());
        let card = Tag::card_of("short_circuit").unwrap();
        assert_eq!(row.card_reads(), vec![card]);
        let run = |open: bool| {
            let mut allies = squad();
            if open {
                for u in allies.iter_mut() {
                    u.effects.push((
                        "test".into(),
                        Sentence::rule(Switch::OpenRow {
                            row: RowId::named(&row.id).unwrap(),
                        }),
                    ));
                }
            }
            let mut inp = input(
                allies,
                vec![vec![enemy_spec("lamp_ghoul", 3, 10_000)]],
                true,
            );
            inp.enemy_tags = vec![(erosion, 4)];
            simulate(&inp)
        };
        let fired = |r: &BattleReport, id: &str| r.reactions.iter().any(|(x, _)| x == id);
        let closed = run(false);
        assert!(fired(&closed, "short_circuit"), "{:?}", closed.reactions);
        assert!(
            !fired(&closed, &row.id),
            "a research row waits to be opened"
        );
        assert!(closed
            .log
            .iter()
            .any(|e| e.snap.iter().any(|u| u.tags[card.idx()] > 0)));
        let open = run(true);
        assert!(fired(&open, &row.id), "{:?}", open.reactions);
    }

    /// 导电甲打断：固守的敌人挨了震荡，跳过下一次行动。
    #[test]
    fn conductive_armor_interrupts() {
        let fortify = Tag::named("fortify").unwrap();
        // Every hit shocks (the 电击操典 doctrine's sentence).
        let mut v = class_unit("vanguard", "op:1");
        for s in content().def("shock_drill").unwrap().given_passives() {
            v.effects.push(("test".into(), s.clone()));
        }
        let mut inp = input(
            vec![v],
            vec![vec![enemy_spec("lamp_ghoul", 3, 10_000)]],
            true,
        );
        inp.enemy_tags = vec![(fortify, 2)];
        let r = simulate(&inp);
        assert!(
            r.reactions.iter().any(|(x, _)| x == "conductive_armor"),
            "{:?}",
            r.log.iter().map(|e| &e.text).collect::<Vec<_>>()
        );
        let foe = r.log[0].snap.iter().find(|u| u.side == Side::Enemy);
        let name = foe.map(|u| u.name.to_string()).unwrap_or_default();
        let skipped = t!("battle.log.interrupted", name = name);
        assert!(r.log.iter().any(|e| crate::l10n::plain(&e.text) == skipped));
    }

    #[test]
    fn damage_formula_matches_amount() {
        let waves = vec![vec![enemy_spec("grey_hound", 1, 10_000)]];
        let r = simulate(&input(vec![class_unit("striker", "op:4")], waves, true));
        for e in r
            .log
            .iter()
            .filter(|e| e.kind == LogKind::Action && e.amount > 0)
        {
            let f = e.formula.as_ref().expect("damage line needs a formula");
            assert!(
                f.ends_with(&e.amount.to_string()),
                "formula `{f}` does not end in {}",
                e.amount
            );
        }
    }

    /// 战斗里有宿主的单位（第 4a 步）：手工搭一个先锋，槽里带一个射手。
    mod riders {
        use super::*;
        use crate::data::defs::{Kin, Toward};

        fn carrying() -> BattleInput {
            let mut host = class_unit("vanguard", "op:1");
            host.fitted = vec![class_unit("marksman", "op:2")];
            input(
                host_wave(host),
                vec![vec![enemy_spec("grey_hound", 1, 10_000)]],
                true,
            )
        }

        fn host_wave(host: UnitSpec) -> Vec<UnitSpec> {
            vec![host, class_unit("medic", "op:3")]
        }

        fn spawned(input: &BattleInput) -> Battle<'_, '_> {
            let mut b = Battle::of(input);
            for a in &input.allies {
                b.spawn(a, Side::Ally);
            }
            for e in &input.waves[0] {
                b.spawn(e, Side::Enemy);
            }
            b
        }

        const HOST: usize = 0;
        const RIDER: usize = 1;

        #[test]
        fn a_rider_has_no_turn_and_is_nobodys_target() {
            let inp = carrying();
            let b = spawned(&inp);
            assert_eq!(b.units[RIDER].host, Some(HOST));
            assert!(!b.turn_order().contains(&RIDER), "no turn of its own");
            assert!(
                !b.living(Side::Ally).any(|u| u == RIDER),
                "not on the field"
            );
            assert!(b.present(Side::Ally).any(|u| u == RIDER), "there to react");
            // “全体队员” leaves it out; the whole side of the living takes it in.
            let living = Toward::Side(Kin {
                with: Some("living".into()),
            });
            assert!(b.toward(2, &living).contains(&RIDER));
            assert!(b
                .toward(
                    HOST,
                    &Toward::Down(crate::data::defs::Down {
                        from: 0,
                        n: crate::data::defs::Reach::Steps(1),
                        slot: None,
                        with: None,
                        fighters: false,
                    })
                )
                .contains(&RIDER));
            assert_eq!(
                b.toward(RIDER, &Toward::Up(crate::data::defs::Reach::Steps(1))),
                vec![HOST]
            );
            // Category tags are read in a fight now.
            assert!(b.units[RIDER].cats.iter().any(|c| c == "living"));
        }

        #[test]
        fn each_spends_its_own_points_the_rider_after_its_host() {
            let inp = carrying();
            let mut b = spawned(&inp);
            for u in &mut b.units {
                u.ap.fill();
            }
            let rider_ap = b.units[RIDER].ap.now;
            b.turn(HOST);
            assert_eq!(b.units[HOST].ap.now, 0, "the host spends its own");
            assert_eq!(b.units[RIDER].ap.now, rider_ap, "and not the rider's");
            turns::follow(&mut b, HOST);
            assert_eq!(b.units[RIDER].ap.now, 0, "then the rider spends its own");
            assert!(
                b.log.iter().any(|e| e.kind == LogKind::Extra),
                "the log says who acts"
            );
            // A whole fight: the rider acts, and its report names its host.
            let r = simulate(&inp);
            let rider = r.units.iter().find(|u| u.key == "op:2").unwrap();
            assert_eq!(rider.host.as_deref(), Some("op:1"));
            assert!(rider.dealt > 0, "it fought from its slot");
        }

        #[test]
        fn a_fallen_rider_or_host_stops_it() {
            let inp = carrying();
            let mut b = spawned(&inp);
            b.units[RIDER].alive = false;
            assert!(
                !b.present(Side::Ally).any(|u| u == RIDER),
                "down: it stays but stops"
            );
            b.units[RIDER].alive = true;
            b.units[HOST].alive = false;
            assert!(!b.active(RIDER), "its host down: it stops too");
            assert!(!b.present(Side::Ally).any(|u| u == RIDER));
            b.units[RIDER].ap.now = 1;
            assert!(!b.turn(RIDER));
            assert_eq!(b.units[RIDER].ap.now, 1, "no action");
        }
    }
}
