//! 飞地 (docs/design-v2-routes.md 六): once the front is a few rings out from headquarters, a
//! squad opens a corridor to a rift two or three steps beyond the territory, claims only the rift
//! (an enclave: it scores as a rift and yields crystal from then on, long before the front gets
//! there) and runs its routes from it, a 环线 around it first. The corridor tiles are left
//! unclaimed: a one-tile-wide strip is border on both sides, more ground for surges to hit, and
//! the automation rule still takes one in as soon as that does not lengthen the border.
//!
//! While the enclave is in alert the ring is put away (`Squad::parked`, the engine's rule): the
//! squad waits for a counter to retake it, at most `WAIT` turns, then goes back to the front.
//! The outpost is over once the enclave joins the ground around headquarters (or its squad finds
//! nothing it wins from there), and the next one can start.
use super::{Bot, Outpost};
use idle_engine::client::api::Engine;
use idle_engine::client::view::View;
use idle_engine::data::board;
use idle_engine::kernel::geom::Cell;
use idle_engine::mech::battle::report::Outcome;
use idle_engine::mech::intent::Command;
use idle_engine::mech::routes;

/// The deepest owned ring at which the bot starts looking for an outpost.
const FROM_RING: i32 = 3;
/// How far beyond the territory (steps to the nearest owned tile) a rift may lie.
const MAX_GAP: i32 = 3;
/// Turns between looks for a new outpost (each look previews a route per candidate).
const EVERY: u32 = 6;
/// Turns a squad waits with its ring put away before it gives the outpost up.
const WAIT: u32 = 24;

/// Owned tiles joined to headquarters over owned ground (alert included, as in
/// `routes::outpost`), by board index.
fn mainland(e: &Engine, n: usize) -> Vec<bool> {
    let cy = &e.state.cycle;
    let hq = idle_engine::mech::cost::hq(cy);
    let mut seen = vec![false; n];
    seen[hq as usize] = true;
    let mut stack = vec![hq];
    while let Some(i) = stack.pop() {
        for k in board::neighbors(i) {
            if (k as usize) < n && cy.is_owned(k) && !seen[k as usize] {
                seen[k as usize] = true;
                stack.push(k);
            }
        }
    }
    seen
}

/// A preview that wins every fight on the way and does not stop.
fn wins(e: &Engine, squad: u32, route: &[Cell]) -> Option<usize> {
    let p = e.preview_sortie(squad, route, true);
    (p.ok && p.stopped.is_none() && p.outcome == Some(Outcome::Victory))
        .then(|| p.steps.iter().filter(|s| s.fought).count())
}

/// The shortest way over unowned passable revealed tiles from next to the territory to `rift`
/// (the rift last), at most `MAX_GAP` tiles.
fn corridor(v: &View, rift: Cell) -> Option<Vec<Cell>> {
    let n = v.tiles.len();
    let open = |i: Cell| {
        let t = &v.tiles[i as usize];
        t.revealed && !t.owned && t.terrain != "barrier"
    };
    let next_to_ours = |i: Cell| {
        board::neighbors(i).any(|k| {
            let t = &v.tiles[k as usize];
            t.owned && !t.alert
        })
    };
    let mut from: Vec<Option<Cell>> = vec![None; n];
    let mut depth = vec![0; n];
    let mut queue = std::collections::VecDeque::from([rift]);
    from[rift as usize] = Some(rift);
    while let Some(i) = queue.pop_front() {
        if i != rift && next_to_ours(i) {
            // Walk back from here to the rift: that is the route, territory side first.
            let mut path = vec![i];
            let mut at = i;
            while at != rift {
                at = from[at as usize].unwrap();
                path.push(at);
            }
            return Some(path);
        }
        if depth[i as usize] + 1 >= MAX_GAP {
            continue;
        }
        for k in board::neighbors(i) {
            if (k as usize) < n && from[k as usize].is_none() && open(k) {
                from[k as usize] = Some(i);
                depth[k as usize] = depth[i as usize] + 1;
                queue.push_back(k);
            }
        }
    }
    None
}

impl Bot {
    /// Corridor tiles the claim pass leaves alone (`Policy::outposts`).
    pub(super) fn corridor(&self) -> &[Cell] {
        self.outpost.as_ref().map_or(&[], |o| &o.corridor)
    }

    /// Whether `squad` is the outpost's (its routes are `outpost_turn`'s).
    pub(super) fn outpost_squad(&self, squad: u32) -> bool {
        self.outpost.as_ref().is_some_and(|o| o.squad == squad)
    }

    /// Ends the outpost when it is over: its squad gone or empty, the enclave joined to the
    /// ground around headquarters, the corridor no longer won, or the rift taken by someone else's
    /// claim (the automation rule) together with the corridor.
    pub(super) fn outpost_upkeep(&mut self, e: &mut Engine) {
        let Some(o) = &self.outpost else { return };
        let v = e.view();
        let Some(sq) = v.squads.iter().find(|s| s.id == o.squad) else {
            self.outpost = None;
            return;
        };
        let rift = &v.tiles[o.rift as usize];
        let over = if !super::manned(sq) {
            true
        } else if rift.owned {
            mainland(e, v.tiles.len())[o.rift as usize]
        } else {
            // Still opening the corridor: it is over when the squad stopped short of the rift.
            sq.last
                .as_ref()
                .is_some_and(|l| l.stopped.is_some() && sq.route.contains(&o.rift))
        };
        if over {
            self.outpost = None;
        }
    }

    /// Opens an outpost: the nearest rift `MAX_GAP` steps out at most, whose corridor the last
    /// manned squad wins every fight of.
    pub(super) fn outpost_start(&mut self, e: &mut Engine) {
        if !self.policy.outposts
            || self.outpost.is_some()
            || !self.every(EVERY)
            || crate::game::deepest_owned(&e.state) < FROM_RING
        {
            return;
        }
        let v = e.view();
        let Some(squad) = v
            .squads
            .iter()
            .rev()
            .find(|s| super::manned(s) && !s.once)
            .map(|s| s.id)
        else {
            return;
        };
        let owned: Vec<Cell> = v.tiles.iter().filter(|t| t.owned).map(|t| t.i).collect();
        let mut rifts: Vec<(i32, i32, Cell)> = v
            .tiles
            .iter()
            .filter(|t| t.revealed && !t.owned && !t.claimable && t.terrain == "rift")
            .filter_map(|t| {
                let gap = owned
                    .iter()
                    .map(|&o| board::manhattan(o, t.i) as i32)
                    .min()?;
                (2..=MAX_GAP).contains(&gap).then_some((gap, t.ring, t.i))
            })
            .collect();
        rifts.sort();
        for (_, _, rift) in rifts {
            let Some(route) = corridor(&v, rift) else {
                continue;
            };
            if wins(e, squad, &route).is_none() {
                continue;
            }
            let cmd = Command::Sortie {
                squad,
                anchors: route.clone(),
                repeat: true,
            };
            if self.act(e, &cmd).is_ok() {
                let corridor = route[..route.len() - 1].to_vec();
                self.outpost = Some(Outpost {
                    squad,
                    rift,
                    corridor,
                    parked: 0,
                });
                return;
            }
        }
    }

    /// The outpost squad's turn: keep opening the corridor; once the rift is ours, run a ring
    /// from the enclave (else a one-tile route from it), and wait out an enclave in alert.
    /// Returns false when the outpost ended here and the squad goes back to the usual routing.
    pub(super) fn outpost_turn(&mut self, e: &mut Engine, squad: u32) -> bool {
        let Some(o) = self.outpost.as_mut() else {
            return false;
        };
        let rift = o.rift;
        let v = e.view();
        let Some(sq) = v.squads.iter().find(|s| s.id == squad) else {
            return false;
        };
        if !v.tiles[rift as usize].owned {
            return true;
        }
        if !sq.parked.is_empty() {
            o.parked += 1;
            if o.parked <= WAIT {
                return true;
            }
            // Given up: call the squad home (the ring put away goes) before routing it anew.
            self.outpost = None;
            let _ = self.act(e, &Command::Recall { squad });
            return false;
        }
        o.parked = 0;
        let main = mainland(e, v.tiles.len());
        let enclave = |i: Cell| {
            let t = &v.tiles[i as usize];
            t.owned && !t.alert && !main[i as usize]
        };
        let based = routes::outpost(&e.state.cycle, &sq.route).is_some();
        let stale = sq.route.is_empty()
            || sq
                .route
                .iter()
                .all(|t| v.tiles[*t as usize].owned || v.tiles[*t as usize].claimable);
        let wall = sq.last.as_ref().is_some_and(|l| l.stopped.is_some());
        if based && !stale && !wall {
            return true;
        }
        // Targets next to the enclave, nearest ring first.
        let mut targets: Vec<(i32, Cell)> = v
            .tiles
            .iter()
            .filter(|t| {
                t.revealed
                    && !t.owned
                    && !t.claimable
                    && t.terrain != "barrier"
                    && !t.enemies.is_empty()
                    && board::neighbors(t.i).any(enclave)
            })
            .map(|t| (t.ring, t.i))
            .collect();
        targets.sort();
        // A ring around the enclave first (no way back to walk), the one that fights the most.
        let mut best: Option<(usize, Vec<Cell>)> = None;
        for &(_, t) in &targets {
            for r in routes::rings(&e.state.cycle, t) {
                if !routes::anchor(&e.state.cycle, &r).is_some_and(enclave) {
                    continue;
                }
                if let Some(n) = wins(e, squad, &r) {
                    if best.as_ref().is_none_or(|b| n > b.0) {
                        best = Some((n, r));
                    }
                }
            }
        }
        // Else a single tile that only the enclave touches.
        let route = best.map(|b| b.1).or_else(|| {
            targets
                .iter()
                .map(|&(_, t)| vec![t])
                .filter(|r| !board::neighbors(r[0]).any(|k| main[k as usize]))
                .find(|r| wins(e, squad, r).is_some())
        });
        match route {
            Some(r) if r == sq.route || r == sq.anchors => true,
            Some(r) => self
                .act(
                    e,
                    &Command::Sortie {
                        squad,
                        anchors: r,
                        repeat: true,
                    },
                )
                .is_ok(),
            None => {
                self.outpost = None;
                false
            }
        }
    }
}
