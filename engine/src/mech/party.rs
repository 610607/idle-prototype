//! 一支队伍进一仗、打完写回：每人满血时的战斗规格、一路下来的伤和标签、谁骑在谁的槽上。
//! 小地图（`mech::skirmish`）一仗一仗打时用它。

use crate::data::content;
use crate::mech::battle::report::{Outcome, UnitSpec};
use crate::mech::state::{GameState, Hurt};
use crate::mech::unit;
use crate::mech::unit::entering;

/// Whether lingering tags stay on from one fight to the next now: the map says so and the
/// script entry it names has fired (`MapDef::carry_tags`).
pub fn carries_tags(state: &GameState) -> bool {
    state
        .cycle
        .map
        .as_deref()
        .and_then(|m| content().map(m))
        .and_then(|m| m.carry_tags.as_deref())
        .is_some_and(|id| {
            let script = state.cycle.script.as_ref();
            script.is_some_and(|s| s.fired.iter().any(|x| x == id))
        })
}

/// What lingers (`TagDef::lingers`) on a unit after a fight: of each such tag, what it still
/// carries or what landed on it during the fight, whichever is more (a short fight ends before
/// the stacks wear off; they keep working on the way), at most the tag's cap.
fn lingering(
    end: &crate::data::Stacks,
    received: &crate::data::Stacks,
) -> Vec<(crate::data::Tag, i32)> {
    content()
        .tags
        .iter()
        .filter(|d| d.lingers())
        .map(|d| (d.id, end[d.id.idx()].max(received[d.id.idx()]).min(d.max)))
        .filter(|(_, n)| *n > 0)
        .collect()
}

/// Of the tags that last the trip (`Lasts::Trip`) a member went into a fight with, what is left
/// at its end (no more than went in: what the fight itself put on goes with it).
fn left_of_trip(
    went_in: &[(crate::data::Tag, i32)],
    end: &crate::data::Stacks,
) -> Vec<(crate::data::Tag, i32)> {
    went_in
        .iter()
        .filter(|(t, _)| !t.def().lingers())
        .map(|&(t, n)| (t, n.min(end[t.idx()])))
        .filter(|(_, n)| *n > 0)
        .collect()
}

/// 打完一仗以后每个人身上的伤：倒下的记满伤；站着的记掉的血，`carry` 时带着能留到下一仗的标签
/// （路过给的、这一仗没用掉的也留着）。小地图（`mech::skirmish`）用它。
pub(crate) fn wound(
    party: &mut [Member],
    report: &crate::mech::battle::report::BattleReport,
    carry: bool,
) {
    for m in party.iter_mut() {
        if let Some(u) = report
            .units
            .iter()
            .find(|u| u.entity == Some(crate::kernel::entity::EntityId(m.id)))
        {
            m.hurt = if !u.alive || u.hp <= 0 || report.outcome == Outcome::Wipe {
                Hurt {
                    damage: m.max,
                    down: true,
                    tags: Vec::new(),
                }
            } else {
                let mut tags = if carry {
                    lingering(&u.end_tags, &u.tags_received)
                } else {
                    Vec::new()
                };
                tags.extend(left_of_trip(&m.hurt.tags, &u.end_tags));
                Hurt {
                    damage: (u.max_hp - u.hp).max(0),
                    down: false,
                    tags,
                }
            };
        }
    }
}

/// One operative in the party: their battle spec at full health (without who rides on them), max
/// HP and health so far, and whose slot they ride in.
pub(crate) struct Member {
    pub(crate) id: u32,
    pub(crate) spec: UnitSpec,
    pub(crate) max: i32,
    pub(crate) hurt: Hurt,
    pub(crate) host: Option<u32>,
}

/// `o` joins the party, then whoever rides in its slots (with `o` as their host).
pub(crate) fn join(
    state: &GameState,
    o: &crate::mech::state::Operative,
    host: Option<u32>,
    party: &mut Vec<Member>,
) {
    let mut spec = unit::fielded(&state.cycle, o);
    spec.fitted.clear();
    party.push(Member {
        id: o.id.0,
        spec,
        max: crate::mech::medic::max_hp(state, o),
        hurt: o.fighter().hurt(),
        host,
    });
    for r in state.cycle.riders(o) {
        if let Some(ro) = state.cycle.fighter(r) {
            join(state, ro, Some(o.id.0), party);
        }
    }
}

/// `m` entering a fight with the wounds so far, and those riding on it with theirs.
pub(crate) fn unit_of(party: &[Member], m: &Member) -> Option<UnitSpec> {
    let mut u = entering(&m.spec, &m.hurt)?;
    u.fitted = party
        .iter()
        .filter(|r| r.host == Some(m.id))
        .filter_map(|r| unit_of(party, r))
        .collect();
    Some(u)
}
