//! Commands in: every player intent is one serialisable command. The same JSON goes through
//! `apply` for real and through `dry_run` on a copy for previews. Which system handles which
//! command is the table `registry::COMMANDS`.

use crate::mech::intent::Command;
use crate::mech::registry::{AFTER_COMMAND, COMMANDS};
use crate::mech::state::{GameState, Phase};
use crate::t;

pub fn apply(state: &mut GameState, cmd: &Command) -> Result<(), String> {
    state.command_shortfall = None;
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
    let r = COMMANDS
        .iter()
        .find_map(|h| h(state, cmd))
        .expect("every command has a handler in registry::COMMANDS");
    if r.is_ok() {
        state.revision += 1;
        for f in AFTER_COMMAND {
            f(state, cmd);
        }
    }
    r
}
