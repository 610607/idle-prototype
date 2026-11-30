//! Commands in: every player intent is one serialisable command. The same JSON goes through
//! `apply` for real and through `dry_run` on a copy for previews.

use crate::mech::actions;
pub use crate::mech::intent::Command;
use crate::mech::sim;
use crate::mech::state::{GameState, Phase};
use crate::t;

pub fn apply(state: &mut GameState, cmd: &Command) -> Result<(), String> {
    let active = state.cycle.phase == Phase::Active;
    if !active
        && !matches!(
            cmd,
            Command::ChooseMap { .. }
                | Command::SetRule { .. }
                | Command::Archive { .. }
                | Command::ClaimTask { .. }
        )
    {
        return Err(t!("err.choose_map_first"));
    }
    crate::mech::unlocks::check(state, cmd)?;
    let r = match cmd {
        Command::ChooseMap { index } => sim::choose_map(state, *index),
        Command::SetRoute { squad, route } => actions::set_route(state, *squad, route),
        Command::SetSquad { squad, members } => actions::set_squad(state, *squad, members),
        Command::Assault { squad } => actions::assault(state, *squad),
        Command::Garrison { op, tile } => actions::garrison(state, *op, *tile),
        Command::Claim { tile, garrison } => actions::claim_with(state, *tile, *garrison),
        Command::Build { tile, facility } => actions::build(state, *tile, facility.as_deref()),
        Command::Counter { tile } => actions::counter(state, *tile),
        Command::Abandon { tile } => actions::abandon(state, *tile),
        Command::SetDial { tile, dial } => actions::set_dial(state, *tile, *dial),
        Command::Hire { candidate } => actions::hire(state, *candidate),
        Command::Dismiss { candidate } => actions::dismiss(state, *candidate),
        Command::Customize {
            district,
            profession,
            class,
            lock,
            rarity,
        } => actions::customize(
            state,
            *district,
            profession,
            class.as_deref(),
            lock.as_deref(),
            *rarity,
        ),
        Command::Retire { op } => actions::retire(state, *op),
        Command::SetPolicy { district, policy } => {
            actions::set_policy(state, *district, policy.as_deref())
        }
        Command::SetPriority { district, priority } => {
            actions::set_priority(state, *district, priority)
        }
        Command::SetRule { rule, on } => {
            if crate::data::content().rule(rule).is_none() {
                Err(t!("err.no_rule"))
            } else {
                state.org.rules.insert(rule.clone(), *on);
                Ok(())
            }
        }
        Command::SetGambits { op, gambits } => actions::set_gambits(state, *op, gambits.clone()),
        Command::Equip { op, item } => actions::equip(state, *op, item.as_deref()),
        Command::Seal { item, on } => actions::seal(state, item, *on),
        Command::Lock { op, locked } => actions::lock(state, *op, *locked),
        Command::Research => crate::mech::doctrine::research(state),
        Command::Reroll => crate::mech::doctrine::reroll(state),
        Command::PickDoctrine { doctrine } => crate::mech::doctrine::pick(state, doctrine),
        Command::Archive { doctrine, on } => crate::mech::doctrine::archive(state, doctrine, *on),
        Command::ClaimTask { task } => crate::mech::tasks::claim(state, task),
        Command::Upgrade { track } => crate::mech::armory::upgrade(state, track),
        Command::Collapse => sim::collapse(state),
        Command::Carry { op, traits } => actions::carry(state, *op, traits),
        Command::Heal { op, hp } => crate::mech::medic::heal_command(state, *op, *hp),
        Command::SetMedLine {
            on,
            below_pct,
            reserve,
        } => crate::mech::medic::set_med_line(state, *on, *below_pct, *reserve),
        Command::Dispatch { squad, tile } => actions::dispatch(state, *squad, *tile),
        Command::Advance { squad, tile } => crate::mech::advance::advance(state, *squad, *tile),
        Command::StopAdvance { squad } => crate::mech::advance::stop_advance(state, *squad),
        Command::MoveBuilding { from, to } => crate::mech::layout::move_building(state, *from, *to),
        Command::StoreBuilding { tile } => crate::mech::layout::store(state, *tile),
        Command::UpgradeBuilding { tile } => crate::mech::layout::upgrade(state, *tile),
        Command::PlaceBuilding { tile, facility } => {
            crate::mech::layout::place(state, *tile, facility)
        }
        Command::SetFormal { district, on } => {
            crate::mech::zoning::set_formal(state, *district, *on)
        }
        Command::Zone { tile, district } => crate::mech::zoning::zone(state, *tile, *district),
        Command::AutoLayout { district } => crate::mech::layout::auto(state, *district),
        Command::PinBuilding { tile, on } => crate::mech::layout::pin(state, *tile, *on),
        Command::FoundDepartment { department } => crate::mech::unlocks::found(state, department),
        Command::LeaveMap => sim::leave_map(state),
    };
    if r.is_ok() {
        state.revision += 1;
        crate::mech::unlocks::after_command(state, cmd);
        crate::mech::script::refresh(state);
    }
    r
}
