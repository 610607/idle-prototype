//! 这个游戏的读写足迹（#215 算子化）：句式的每一步、每个条件读哪些量、写哪些量。
//!
//! 格式和合并、比较在数据层的通用部分（`data::grammar::footprint`）；这里登记这个游戏的：
//! 量是条件式能读的那些（[`Qty`]），外加两样只写不读的状态（[`Field::Stat`]、[`Field::Turn`]）。
//! 每个动词按参数登记；登记的是“这一步自己做的，连同引擎随之必然做的”（比如挂标签时吸收、
//! 溢出），由别的句式接着做的不算（它们有自己的足迹）。战斗里实际写了什么由
//! `mech::battle::audit_footprints` 核对：一步写了没登记的量就报出来（`tests/golden.rs`、
//! `tests/everything.rs` 开着它跑）。
//!
//! 场合（`mech/verbs.rs` 的 `Mode`）现在还会改变一步的意思，这里登记的是各场合的并集。

use super::condition::{Condition, Qty};
use super::grammar::{Footprint, Overlap, Touches};
use super::sentence::{Check, Sentence};
use super::verb::{Of, Outcome, Per};
use super::{content, Cond, Gauge, Tag};

/// 足迹里的一样东西。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Field {
    /// 条件式能读的量。读的时候换成它底下的那个（[`Field::of`]）。`Q(Stacks)` 是所有标签的层数。
    Q(Qty),
    /// 一个标签的层数（可叠加的状态标签）：和 `Q(Stacks)` 碰上，和别的标签不碰。
    Tag(Tag),
    /// 单位的属性（攻击、生命上限、速度、各项属性值）：按比例算的量从这里读。
    Stat,
    /// 行动的次序：再动一次、打断、这一回合的共鸣用过没有。
    Turn,
}

impl Field {
    /// 读一个量实际读的是什么：血量百分比、还站着几个都读血量。
    pub fn of(q: Qty) -> Field {
        match q {
            Qty::HpPct | Qty::Foes => Field::Q(Qty::Hp),
            q => Field::Q(q),
        }
    }

    /// 一个标签的层数算哪个量：反应牌算牌，影子标签（跟着护盾这样的量走的）算它跟着的量，
    /// 别的算这个标签自己的层数。
    pub fn of_tag(t: Tag) -> Field {
        match t.def().backed_by {
            Some(Gauge::Shield) => Field::Q(Qty::Shield),
            None if t.is_card() => Field::Q(Qty::Cards),
            None => Field::Tag(t),
        }
    }

    /// 层数：点了名的是那个标签的，没点名的是所有标签的。
    pub fn stacks(t: Option<Tag>) -> Field {
        t.map_or(Field::Q(Qty::Stacks), Field::of_tag)
    }
}

impl Overlap for Field {
    fn overlaps(&self, other: &Field) -> bool {
        match (self, other) {
            (Field::Q(Qty::Stacks), Field::Tag(_)) | (Field::Tag(_), Field::Q(Qty::Stacks)) => true,
            (a, b) => a == b,
        }
    }
}

type Fp = Footprint<Field>;

fn share(fp: &mut Fp, of: Of) {
    match of {
        Of::MaxHp | Of::Atk => {
            fp.read(Field::Stat);
        }
        Of::Def => {
            fp.read(Field::Q(Qty::Def));
        }
        Of::Event => {}
    }
}

fn per(fp: &mut Fp, p: Per) {
    if let Per::OwnStack(t) = p {
        fp.read(Field::of_tag(t));
    }
}

/// 挂一个标签（不点名是事件里的、或者不止一种）时引擎必然做的：落下（层数），吸收的人存起来
/// （也算这个标签的层数）。
fn lands(fp: &mut Fp, t: Option<Tag>) {
    let f = Field::stacks(t);
    fp.read(f).write(f);
}

impl Touches<Field> for Outcome {
    fn touches(&self, fp: &mut Fp) {
        use Field::{Stat, Turn, Q};
        match self {
            Outcome::Add {
                q, tag, of, per: p, ..
            } => {
                if *q == Qty::Stacks {
                    lands(fp, *tag);
                } else {
                    fp.read(Field::of(*q)).write(Field::of(*q));
                }
                if let Some(of) = of {
                    share(fp, *of);
                }
                per(fp, *p);
            }
            Outcome::Set { q, tags, of, .. } => {
                if *q == Qty::Stacks {
                    for t in tags {
                        lands(fp, Some(*t));
                    }
                } else {
                    fp.read(Field::of(*q)).write(Field::of(*q));
                }
                if let Some(of) = of {
                    share(fp, *of);
                }
            }
            // 事件里的那个标签（可能是任何一个）转成 `to`。
            Outcome::Convert { to, .. } => {
                lands(fp, None);
                lands(fp, Some(*to));
            }
            Outcome::Hurt { of, per: p, .. } => {
                fp.read(Q(Qty::Hp))
                    .read(Q(Qty::Shield))
                    .write(Q(Qty::Hp))
                    .write(Q(Qty::Shield));
                share(fp, *of);
                per(fp, *p);
            }
            Outcome::Heal { of, per: p, .. } => {
                fp.read(Q(Qty::Hp)).write(Q(Qty::Hp)).read(Stat);
                share(fp, *of);
                per(fp, *p);
            }
            // 发一个事件：回应它的人各做各的（它们的足迹）。
            Outcome::Emit { .. } => {
                fp.read(Q(Qty::Hp));
            }
            Outcome::Transfer { tag, .. } => lands(fp, *tag),
            // 常驻的：由用到它的规则去读，自己不写。
            Outcome::Modify(_) | Outcome::Switch(_) => {}
            // 一击：消耗点名的标签；命中时身上的句式挂的标签由它们自己算（`OwnHit`）。
            Outcome::Damage { consume, bonus, .. } => {
                fp.read(Stat)
                    .read(Q(Qty::Def))
                    .read(Q(Qty::Hp))
                    .read(Q(Qty::Shield))
                    .write(Q(Qty::Hp))
                    .write(Q(Qty::Shield));
                if let Some(c) = consume {
                    lands(fp, Some(c.tag));
                }
                // 攻防两边身上的标签都改伤害；挨打掉层的标签（`lose_on_hit`）会掉。
                fp.read(Q(Qty::Stacks));
                for t in Tag::stacking().filter(|t| t.def().lose_on_hit > 0) {
                    lands(fp, Some(t));
                }
                if let Some(b) = bonus {
                    fp.read(Field::of_tag(b.tag));
                }
            }
            Outcome::Guard {} => {}
            Outcome::ExtraAction {} | Outcome::Interrupt {} => {
                fp.read(Turn).write(Turn);
            }
            Outcome::Spread { tag } => lands(fp, Some(*tag)),
            Outcome::Amplify { .. } => lands(fp, None),
            Outcome::Leave { .. } => {
                fp.write(Q(Qty::Hp));
            }
            Outcome::Swap {} => {
                fp.write(Q(Qty::Row)).write(Q(Qty::Column));
            }
            // 再打一次：引出它的那条反应（反应表里战斗的行）的步，除了清层数和再打一次。
            Outcome::Echo {} => {
                fp.read(Q(Qty::Cards));
                for r in &content().reactions {
                    if let Some(rule) = r.in_battle() {
                        for o in &rule.then {
                            if !matches!(o, Outcome::Set { .. } | Outcome::Echo {}) {
                                o.touches(fp);
                            }
                        }
                    }
                }
            }
        }
    }
}

impl Touches<Field> for Cond {
    fn touches(&self, fp: &mut Fp) {
        use Field::Q;
        match self {
            Cond::Always => {}
            Cond::SelfHpBelow { .. } | Cond::SelfHpAbove { .. } | Cond::AllyHpBelow { .. } => {
                fp.read(Q(Qty::Hp));
            }
            Cond::EnemyHasTag { tag }
            | Cond::SelfHasTag { tag }
            | Cond::EnemyTagAtLeast { tag, .. } => {
                fp.read(Field::of_tag(*tag));
            }
            Cond::AnyTagAtLeast { .. } => {
                fp.read(Q(Qty::Stacks));
            }
            Cond::EnemyCountAtLeast { .. } => {
                fp.read(Q(Qty::Hp));
            }
            Cond::WaveAtLeast { .. } => {
                fp.read(Q(Qty::Wave));
            }
            Cond::RoundAtLeast { .. } => {
                fp.read(Q(Qty::Round));
            }
        }
    }
}

impl Touches<Field> for Check {
    fn touches(&self, fp: &mut Fp) {
        use Field::Q;
        match self {
            Check::Rule(c) => c.touches(fp),
            Check::Defending => {
                fp.read(Q(Qty::Defending));
            }
            Check::TargetHasTag { tag } | Check::SelfHasTag { tag } => {
                fp.read(Field::of_tag(*tag));
            }
            Check::Pair { a, b } => {
                fp.read(Field::of_tag(*a)).read(Field::of_tag(*b));
            }
            Check::AnyTagReached { .. } => {
                fp.read(Q(Qty::Stacks));
            }
            // 读的是眼前这件事，不是局面里的量。
            Check::EventTag { .. } => {}
            Check::Kind { .. } => {
                fp.read(Q(Qty::Cat));
            }
            Check::General(c) => {
                for c in c.walk() {
                    if let Condition::Read(r) = c {
                        fp.read(if r.q == Qty::Stacks {
                            Field::stacks(r.tag)
                        } else {
                            Field::of(r.q)
                        });
                    }
                }
            }
        }
    }
}

impl Touches<Field> for Sentence {
    fn touches(&self, fp: &mut Fp) {
        for c in &self.conds {
            c.touches(fp);
        }
        if self.cost.pp != 0 {
            fp.read(Field::Q(Qty::Pp)).write(Field::Q(Qty::Pp));
        }
        if self.cost.ap != 0 {
            fp.read(Field::Turn).write(Field::Turn);
        }
        for o in &self.then {
            o.touches(fp);
        }
    }
}

/// 战斗里的句式，连同从哪来（技能、特质、装备和学说给的、反应表战斗的行）：
/// `examples/footprints.rs` 按它列足迹和“先后会影响结果”的对。
pub fn battle_sentences() -> Vec<(String, &'static Sentence)> {
    let c = content();
    let mut out: Vec<(String, &'static Sentence)> = Vec::new();
    out.extend(
        c.skills
            .values()
            .map(|s| (format!("skill {}", s.id), &s.rule)),
    );
    for t in c.traits.values() {
        out.extend(t.effects.iter().map(|e| (format!("trait {}", t.id), e)));
    }
    for d in c.defs.values() {
        out.extend(d.given_passives().map(|e| (format!("gives {}", d.id), e)));
    }
    for d in &c.doctrines {
        out.extend(d.effects.iter().map(|e| (format!("doctrine {}", d.id), e)));
    }
    for r in &c.reactions {
        if let Some(s) = r.in_battle() {
            out.push((format!("reaction {}", r.id), s));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::Tag;

    #[test]
    fn a_hit_and_a_shock_clash_but_two_reads_do_not() {
        let hit = Outcome::Damage {
            power: 10_000,
            scale: None,
            consume: None,
            bonus: None,
        }
        .footprint();
        let tag = Outcome::Add {
            q: Qty::Stacks,
            tag: Tag::named("shock"),
            n: 1,
            bp: 0,
            of: None,
            per: Per::Once,
            to: crate::data::verb::Rel::Main,
        }
        .footprint();
        assert!(
            hit.clashes(&tag),
            "a hit consumes stacks, the add puts one on"
        );
        let mut r1 = Footprint::new();
        r1.read(Field::Q(Qty::Hp));
        let mut r2 = Footprint::new();
        r2.read(Field::Q(Qty::Hp));
        assert!(!r1.clashes(&r2));
        assert_eq!(Field::of(Qty::HpPct), Field::Q(Qty::Hp));
    }
}
