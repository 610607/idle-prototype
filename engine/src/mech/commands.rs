//! Commands in: every player intent is one serialisable command. The same JSON goes through
//! `apply` for real and through `dry_run` on a copy for previews. Which system handles which
//! command is the table `registry::COMMANDS`.

use crate::mech::intent::Command;
use crate::mech::registry::{AFTER_COMMAND, COMMANDS};
use crate::mech::state::GameState;

pub fn apply(state: &mut GameState, cmd: &Command) -> Result<(), String> {
    let _here = state.here();
    state.command_shortfall = None;
    crate::mech::unlocks::available(state, cmd)?;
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
