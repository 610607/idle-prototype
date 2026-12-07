//! The engine's whole surface for clients: JSON strings in, JSON strings out. Both the wasm
//! bindings and (later) UniFFI wrap this one type, so web and iOS can't drift apart.

use crate::client::refs;
use crate::client::view::{self, TideView};
use crate::data::board;
use crate::data::refs::RefKind;
use crate::data::{balance, Resources};
use crate::kernel::geom::Cell;
use crate::kernel::save;
use crate::mech::battle::report::BattleReport;
use crate::mech::field;
use crate::mech::outlook;
use crate::mech::preview;
use crate::mech::query::Post;
use crate::mech::sim;
use crate::mech::state::{GameState, Phase, TideEntry};
use crate::mech::{commands, intent::Command};
use crate::t;
use serde::Serialize;

struct TideCache {
    key: (u64, u32, i64),
    /// The forecast with the copy that made it: while the game takes no command and only time
    /// passes, the next one goes on from it (`sim::tide_on`).
    run: Option<sim::TideRun>,
}

struct LapsCache {
    key: (u64, u32, i64, u32),
    laps: std::collections::BTreeMap<u32, LapsPreview>,
}

pub struct Engine {
    pub state: GameState,
    tide: Option<TideCache>,
    laps: Option<LapsCache>,
    /// 分几帧算的预报（#354，`tide_work`）：命令之后网页先拿上一张预报画，这份算完再换上。
    tide_job: Option<sim::TideJob>,
}

#[derive(Serialize)]
struct Ack<'a> {
    ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    shape: Option<&'a str>,
}

/// 试运行的读数在机制层（`mech/outlook.rs`），这里留原来的路径。
pub use crate::mech::outlook::Metrics;

/// One row of a red→green preview. `better` is the engine's verdict so the client only colours.
#[derive(Serialize)]
pub struct Delta {
    pub label: String,
    pub before: String,
    pub after: String,
    pub better: bool,
}

#[derive(Serialize)]
pub struct DryRun {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shortfall: Option<Resources>,
    pub irreversible: bool,
    pub deltas: Vec<Delta>,
    pub tide_before: Vec<TideView>,
    pub tide_after: Vec<TideView>,
}

#[derive(Serialize)]
pub struct GarrisonOption {
    pub op: Option<u32>,
    /// 引用（docs/ref-contract.md）：队员（民兵没有）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub op_ref: Option<crate::client::refs::Ref>,
    pub current: bool,
    pub busy: Option<String>,
    /// Out on a trip with a squad: cannot be stationed until back (`roster::home`).
    pub away: bool,
    pub held: bool,
    pub lost_wave: Option<u8>,
    pub total_waves: u8,
    pub rounds: u32,
    pub hp_left_pct: i32,
    pub warden_gain: i32,
}

#[derive(Serialize)]
pub struct RouteStep {
    pub tile: Cell,
    /// 引用：格子。
    pub tile_ref: crate::client::refs::Ref,
    pub fought: bool,
    pub outcome: Option<crate::mech::battle::report::Outcome>,
    pub rounds: u32,
    /// The party's health after this tile, percent (整圈连算: wounds carry on); absent for the
    /// tiles the squad never reaches.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hp_pct: Option<i32>,
    /// How many of the party are down after this tile.
    #[serde(skip_serializing_if = "is_zero_u32")]
    pub down: u32,
    /// A medical building of ours healed the party here.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub healed: bool,
    /// 路过: what the building of ours here gave the squad (the pass rows that go off here).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub passed: Vec<PassStep>,
    /// The fight here is fought with something passing gave (on the party or on a foe).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub boosted: bool,
    /// Reactions the fight here is expected to set off, in the order they first go off. One
    /// never recorded in the codex says only that it is unknown.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub reactions: Vec<ReactionHint>,
    /// Rounds of the fight here that ended with a foe still behind its shield (预演里“护盾撑过的
    /// 回合”), out of `rounds`.
    #[serde(skip_serializing_if = "is_zero_u32")]
    pub shield_rounds: u32,
}

/// 战报诊断：这一仗卡在哪一项上（机制层 `BattleReport::trouble` 归纳的，这里只翻成话）。
/// `kind`：`blocked` 敌人的护盾挡下了一大截伤害（`pct` 是挡下的百分比）；`foe_reaction` 敌人在
/// 我方身上打出了反应（`n` 次，`tag` 是那种反应的反应牌）；`unused` 我方给敌人挂的标签一次也没
/// 碰出反应（`n` 次，`tag` 是那个标签）。
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Diagnosis {
    pub tile: Cell,
    /// 引用：格子。
    pub tile_ref: crate::client::refs::Ref,
    pub kind: String,
    pub tag: String,
    /// 引用：标签（`tag` 为空时没有）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tag_ref: Option<crate::client::refs::Ref>,
    pub pct: i32,
    #[serde(skip_serializing_if = "is_zero_u32")]
    pub n: u32,
    /// 一句话（文字版和窄屏用），带“诊断：”。
    pub text: String,
    /// 同一句，不带“诊断：”（网页前面已经有诊断的牌子）。
    pub body: String,
}

impl Diagnosis {
    pub(crate) fn for_event(
        state: &crate::mech::state::GameState,
        event: &crate::mech::state::Event,
    ) -> Option<Self> {
        Some(Self::of(state, event.tile?, event.trouble.as_ref()?))
    }

    pub fn of(
        state: &crate::mech::state::GameState,
        tile: Cell,
        trouble: &crate::mech::battle::report::Trouble,
    ) -> Self {
        use crate::mech::battle::report::Trouble;
        let said = board::said(tile);
        let (kind, tag, pct, n, body) = match trouble {
            Trouble::Blocked { tag, bp } => (
                "blocked",
                tag.id().to_string(),
                bp / 100,
                0,
                t!(
                    "view.diagnosis.blocked",
                    tile = said,
                    tag = tag.said(),
                    pct = bp / 100
                ),
            ),
            Trouble::FoeReaction { row, n } => {
                let h = reaction_hint(state, row, *n);
                let name = h.r#ref.as_ref().map_or_else(
                    || {
                        crate::l10n::hidden_plain("reaction", row)
                            .unwrap_or_else(|| t!("view.reaction.unknown"))
                    },
                    |r| RefKind::Reaction.mark(&r.id, &r.name),
                );
                let card = crate::data::Tag::card_of(row)
                    .map(|t| t.id().to_string())
                    .unwrap_or_default();
                (
                    "foe_reaction",
                    card,
                    0,
                    *n,
                    t!(
                        "view.diagnosis.foe_reaction",
                        tile = said,
                        name = name,
                        n = *n
                    ),
                )
            }
            Trouble::Unused { tag, n } => (
                "unused",
                tag.id().to_string(),
                0,
                *n,
                t!(
                    "view.diagnosis.unused",
                    tile = said,
                    tag = tag.said(),
                    n = *n
                ),
            ),
        };
        Diagnosis {
            tile,
            tile_ref: refs::of(RefKind::Tile, tile),
            tag_ref: crate::data::Tag::named(&tag).map(|t| refs::get(state, RefKind::Tag, t.id())),
            kind: kind.into(),
            tag,
            pct,
            n,
            text: t!("view.diagnosis.line", body = body),
            body,
        }
    }
}

/// 路过: one pass row going off at a station of a previewed trip.
#[derive(Serialize, Clone, Debug)]
pub struct PassStep {
    /// The reaction row id; its glossary card is `term`.
    pub id: String,
    /// 引用：这一行反应。
    pub r#ref: crate::client::refs::Ref,
    /// The building's origin tag that meets the squad.
    pub tag: String,
    /// 引用：建筑的类别标签。
    pub tag_ref: crate::client::refs::Ref,
    /// The state tag it gives, how many stacks, to whom (`squad` or `foe`: one foe of the next
    /// fight); absent for a row that only does something (heals, banks the loot).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gives: Option<GiftView>,
    /// What it does, with today's numbers (the glossary's effects of the row).
    pub effects: Vec<String>,
}

#[derive(Serialize, Clone, Debug)]
pub struct GiftView {
    pub tag: String,
    /// 引用：给的标签。
    pub tag_ref: crate::client::refs::Ref,
    pub n: i32,
    pub to: crate::data::GiftTo,
}

/// A reaction a previewed fight is expected to set off. Rows the codex has recorded give their
/// id and reference; one never recorded has neither (`known: false`), so
/// the preview does not tell which row it is.
#[derive(Serialize, Clone, Debug)]
pub struct ReactionHint {
    pub known: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// 引用：这一行反应（只有见过的）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub r#ref: Option<crate::client::refs::Ref>,
    /// How many times it goes off in that fight.
    pub n: u32,
    /// A row research added (第二段反应: it reads a reaction card); said of unknown ones too.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub second: bool,
    /// 藏名字的开局里（#267），没见过的这一行用白话说（不露名字，不画牌子）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plain: Option<String>,
}

fn is_zero_u32(n: &u32) -> bool {
    *n == 0
}

/// 整圈连算的类型在机制层（`mech/preview.rs`），这里留原来的路径。
pub use crate::mech::preview::{Lap, LapsPreview, Verdict};

/// 小地图走路预演（`Engine::preview_walk`）：点了 `cell` 以后小队一格一格走过哪几格，在哪一格
/// 挨上敌人停下开打。走不过去时 `ok` 是 false、`path` 是空的。
#[derive(Serialize)]
pub struct WalkPreview {
    pub ok: bool,
    /// 依次走进的格子（不含出发那一格）；没进门时是那个入口一格。
    pub path: Vec<Cell>,
    /// 在 `path` 的第几格停下开打；一路没碰上敌人时没有。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fight_at: Option<usize>,
    /// 走到 `path` 的第几格有敌人被惊动，停下来（没打）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub roused_at: Option<usize>,
    /// 每走一格以后各组站的格子（按组的先后）；图上没有会走的敌人时是空的。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub foes: Vec<Vec<Cell>>,
}

/// 出击预演 (`Engine::preview_sortie`): what `Command::Sortie` with these anchors would do now.
#[derive(Serialize)]
pub struct SortiePreview {
    /// The order would be accepted.
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub anchors: Vec<Cell>,
    pub repeat: bool,
    /// The whole route, the way between the anchors filled in (empty when refused).
    pub route: Vec<Cell>,
    /// Every tile of the route with what happens there on the first trip.
    pub steps: Vec<RouteStep>,
    pub outcome: Option<crate::mech::battle::report::Outcome>,
    pub minutes: i64,
    /// The duration in seconds, on a fixed map only (its pace counts in seconds).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seconds: Option<i64>,
    pub loot: Resources,
    pub drops: Vec<String>,
    /// The trip would turn back in front of this tile (not a sure win there), fighting nothing
    /// past it; `outcome` then says how the turned-down fight would end.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stopped: Option<Cell>,
    /// It would turn back for lack of HP (it wins that fight at full health).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub low_hp: bool,
    /// 环线: it comes back around to ground of ours, walked whole, with no way back to walk.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub closed: bool,
    /// 整圈连算的总评 of the first trip; absent when the order is refused.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verdict: Option<Verdict>,
    /// The fight it stops at, counted from one along the route.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub station: Option<u32>,
    /// The party's health when it is back, percent.
    pub hp_pct: i32,
    /// 在家等: it would stay at home first, and why (then sets out by itself).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wait: Option<view::WaitView>,
    /// Tiles other squads hold against this route (多队互斥), each with who holds it.
    pub locks: Vec<LockView>,
    /// 循环出击: the route run several laps ahead (整圈连算).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub laps: Option<LapsPreview>,
    /// 战报诊断 of the fight the trip stops at or loses (阶段 6).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diagnosis: Option<Diagnosis>,
    /// 派塔：出门的这一趟里从格子的建筑位走的（原位留着），各自回来之前那一带会赶上几次来潮
    /// （`preview::away_surges`）。没有就不输出。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub away: Vec<AwayView>,
}

/// 派塔：一座随队出门的建筑，原位在哪一格，它回来之前那一带赶上几次来潮。
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct AwayView {
    pub id: u32,
    /// 引用：它的种类。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub r#ref: Option<refs::Ref>,
    pub name: String,
    pub tile: Cell,
    /// 引用：原位那一格。
    pub tile_ref: refs::Ref,
    pub label: String,
    pub surges: u32,
}

/// A tile another squad's route holds (`routes::locks`).
#[derive(Serialize)]
pub struct LockView {
    pub tile: Cell,
    /// 引用：格子。
    pub tile_ref: crate::client::refs::Ref,
    pub squad: u32,
    /// 引用：占着它的小队。
    pub squad_ref: crate::client::refs::Ref,
}

/// 路过: a pass row as a previewed station shows it.
fn pass_step(id: &str) -> Option<PassStep> {
    let r = crate::data::content().reaction(id)?;
    let crate::data::ReactionRow::Pass(p) = &r.row else {
        return None;
    };
    Some(PassStep {
        id: r.id.clone(),
        r#ref: refs::of(RefKind::Reaction, &r.id),
        tag_ref: refs::of(RefKind::Tag, p.tag.id()),
        tag: p.tag.id().to_string(),
        gives: p.give.map(|g| GiftView {
            tag: g.tag.id().to_string(),
            tag_ref: refs::of(RefKind::Tag, g.tag.id()),
            n: g.n,
            to: g.to,
        }),
        effects: crate::client::glossary::pass_effects(p),
    })
}

/// 战报诊断 of a trip: the fight it turned down in front of; else the first fight it lost; else
/// the first it won the hard way (`BattleReport::trouble` only reads those).
pub fn trip_diagnosis(
    state: &crate::mech::state::GameState,
    trip: &crate::mech::state::Trip,
) -> Option<Diagnosis> {
    if let Some(t) = trip.stopped_at {
        return trip
            .stop_trouble
            .as_ref()
            .map(|x| Diagnosis::of(state, t, x));
    }
    let lost = trip.results.iter().find(|r| {
        r.outcome != crate::mech::battle::report::Outcome::Victory && r.trouble.is_some()
    });
    lost.or_else(|| trip.results.iter().find(|r| r.trouble.is_some()))
        .and_then(|r| r.trouble.as_ref().map(|x| Diagnosis::of(state, r.tile, x)))
}

/// A reaction a previewed fight sets off: named once the codex has it, otherwise only unknown.
fn reaction_hint(state: &crate::mech::state::GameState, id: &str, n: u32) -> ReactionHint {
    let known = state.org.codex.get(id).copied().unwrap_or(0) > 0;
    let row = crate::data::content().reaction(id);
    let second = row.is_some_and(|r| r.by_research());
    if known {
        ReactionHint {
            known,
            id: Some(id.to_string()),
            r#ref: Some(refs::get(state, RefKind::Reaction, id)),
            n,
            second,
            plain: None,
        }
    } else {
        ReactionHint {
            known,
            id: None,
            r#ref: None,
            n,
            second,
            plain: crate::l10n::hidden_plain("reaction", id),
        }
    }
}

fn fmt_rate(v: i64) -> String {
    // income is x100 per hour
    let sign = if v < 0 { "-" } else { "" };
    let a = v.abs();
    let v = format!("{}{}.{}", sign, a / 100, (a % 100) / 10);
    t!("delta.per_hour", v = v)
}

impl Engine {
    pub fn new(seed: u64, now: i64, device: &str) -> Engine {
        Engine {
            state: sim::new_game(seed, now, device),
            tide: None,
            laps: None,
            tide_job: None,
        }
    }

    /// A new game with a start configuration (`mech::unlocks::Start`; `new` is the default one,
    /// everything open). `Start::home()` opens only the home opening's first systems.
    pub fn new_with(
        seed: u64,
        now: i64,
        device: &str,
        start: &crate::mech::unlocks::Start,
    ) -> Engine {
        Engine {
            state: sim::new_game_with(seed, now, device, start),
            tide: None,
            laps: None,
            tide_job: None,
        }
    }

    /// Whether the command's system (and the building or rule it names) is unlocked.
    pub fn allows(&self, cmd: &Command) -> bool {
        let _here = self.state.here();
        crate::mech::unlocks::check(&self.state, cmd).is_ok()
    }

    /// A new game on fixed map `map` (`maps.json`), e.g. `data::start::start().home_map`.
    pub fn new_map(seed: u64, now: i64, device: &str, map: &str) -> Result<Engine, String> {
        Ok(Engine::from_state(sim::new_map_game(
            seed, now, device, map,
        )?))
    }

    pub fn from_state(state: GameState) -> Engine {
        Engine {
            state,
            tide: None,
            laps: None,
            tide_job: None,
        }
    }

    pub fn load(json: &str) -> Result<Engine, String> {
        Ok(Engine::from_state(save::decode(json)?))
    }

    pub fn save(&self) -> String {
        let _here = self.state.here();
        save::encode(&self.state)
    }

    /// Catch up to wall-clock `now` (online ticks and offline return use the same path).
    /// Returns how many new events were written.
    pub fn advance(&mut self, now: i64) -> usize {
        let _here = self.state.here();
        let before = self.state.events.last().map(|e| e.id).unwrap_or(0);
        sim::advance(&mut self.state, now);
        self.state.events.iter().filter(|e| e.id > before).count()
    }

    pub fn command(&mut self, cmd: &Command) -> Result<(), String> {
        let _here = self.state.here();
        let r = commands::apply(&mut self.state, cmd);
        if r.is_ok() {
            self.tide = None;
            let t = self.state.time;
            if let Some(tr) = self.state.trace.as_mut() {
                tr.push(crate::mech::state::Trace::Command {
                    t,
                    cmd: cmd.clone(),
                });
            }
        }
        r
    }

    pub fn command_json(&mut self, json: &str) -> String {
        let _here = self.state.here();
        let r = match serde_json::from_str::<Command>(json) {
            Ok(cmd) => crate::l10n::with_refs(|| self.command(&cmd)).map(|_| cmd.changes_shape()),
            Err(e) => Err(t!("err.bad_command", err = e)),
        };
        let ack = match r {
            Ok(shape) => Ack {
                ok: true,
                error: None,
                shape: shape.then_some("shape"),
            },
            Err(e) => Ack {
                ok: false,
                error: Some(e),
                shape: None,
            },
        };
        refs::finish(&self.state, &ack)
    }

    fn tide_key(&self) -> (u64, u32, i64) {
        (
            self.state.revision,
            self.state.next_id,
            self.state.time / 60,
        )
    }

    pub fn tide(&mut self) -> &[TideEntry] {
        let _here = self.state.here();
        let key = self.tide_key();
        if self.state.cycle.phase != Phase::Active {
            self.tide = Some(TideCache { key, run: None });
        } else if self.tide.as_ref().map(|c| c.key) != Some(key) {
            let prev = self.tide.take().and_then(|c| c.run);
            let run = sim::tide_on(&self.state, prev);
            self.tide = Some(TideCache {
                key,
                run: Some(run),
            });
        }
        let c = self.tide.as_ref().unwrap();
        c.run.as_ref().map_or(&[], |r| &r.entries)
    }

    /// Whether `tide()` would give the table now without forecasting afresh: it is cached for this
    /// game as it is, or the cached one goes on from its copy (`sim::tide_goes_on`, cheap).
    pub fn tide_ready(&self) -> bool {
        if self.state.cycle.phase != Phase::Active {
            return true;
        }
        let Some(c) = self.tide.as_ref() else {
            return false;
        };
        c.key == self.tide_key()
            || c.run
                .as_ref()
                .is_some_and(|r| sim::tide_goes_on(&self.state, r))
    }

    /// Play the forecast on by at most `secs` game seconds (#354): a client that cannot wait for a
    /// whole forecast in one frame calls this from frame to frame until it gives true, then takes
    /// the view again. The finished table is the one `tide()` makes in one go (`sim::TideJob`); a
    /// command in between starts it over. When the offline cap would cut the forecast it is made
    /// in one go here.
    pub fn tide_work(&mut self, secs: i64) -> bool {
        let _here = self.state.here();
        if self.tide_ready() {
            self.tide_job = None;
            let _ = self.tide();
            return true;
        }
        if !self.tide_job.as_ref().is_some_and(|j| j.fits(&self.state)) {
            self.tide_job = sim::TideJob::start(&self.state);
        }
        let Some(job) = self.tide_job.as_mut() else {
            let _ = self.tide();
            return true;
        };
        if !job.step(secs) {
            return false;
        }
        let run = sim::tide_on(&self.state, self.tide_job.take().map(|j| j.finish()));
        self.tide = Some(TideCache {
            key: self.tide_key(),
            run: Some(run),
        });
        true
    }

    /// Every squad's standing route run ahead (`preview::laps`), kept while nothing moved.
    pub fn squad_laps(&mut self) -> &std::collections::BTreeMap<u32, LapsPreview> {
        let _here = self.state.here();
        let trips = self.state.cycle.squads().map(|s| s.trips).sum::<u32>();
        let (r, n, m) = self.tide_key();
        let key = (r, n, m, trips);
        if self.laps.as_ref().map(|c| c.key) != Some(key) {
            let laps = if self.state.cycle.phase != Phase::Active {
                Default::default()
            } else {
                self.state
                    .cycle
                    .squads()
                    .filter_map(|s| preview::laps(&self.state, s.id, None).map(|l| (s.id, l)))
                    .collect()
            };
            self.laps = Some(LapsCache { key, laps });
        }
        &self.laps.as_ref().unwrap().laps
    }

    pub fn view(&mut self) -> view::View {
        let _here = self.state.here();
        let tide = self.tide().to_vec();
        let laps = self.squad_laps().clone();
        view::build(&self.state, &tide, &laps)
    }

    /// 本局套路（`client::routine`）：不进视图，网页和文字版另取。
    pub fn routine(&self) -> crate::client::routine::RoutineView {
        let _here = self.state.here();
        crate::client::routine::routine_view(&self.state)
    }

    /// 词条（`client::glossary`）：不进视图，网页按版本号取一次，文字版的 `term`、`info` 读它。
    pub fn glossary(&self) -> crate::client::glossary::Glossary {
        let _here = self.state.here();
        crate::client::glossary::glossary(&self.state)
    }

    /// 研究三选一每张牌对现在的队伍有什么影响（`client::impact`）：不进视图，只在有待选的牌时
    /// 有内容，网页打开研究页时取，文字版接在菜单的牌后面。
    pub fn research_impact(&self) -> crate::client::impact::ImpactView {
        let _here = self.state.here();
        crate::client::impact::impact_view(&self.state)
    }

    /// The view as JSON, with mentions in its sentences cut into segments (`client::refs`).
    pub fn view_json(&mut self) -> String {
        let _here = self.state.here();
        // The caches are filled outside the marked build, so nothing marked is kept in them.
        let _ = self.tide();
        let _ = self.squad_laps();
        let view = crate::l10n::with_refs(|| self.view());
        refs::finish(&self.state, &view)
    }

    /// `view_json` without waiting for a new forecast (#354): when the forecast would be made
    /// afresh (a command since the last one), the view carries the last table there is, played
    /// up to now, and says so (`View::tide_pending`); the client then plays the new one on with
    /// `tide_work` and takes the view again. Otherwise it is `view_json`.
    pub fn view_json_quick(&mut self) -> String {
        if self.tide_ready() {
            return self.view_json();
        }
        let _here = self.state.here();
        let now = self.state.time;
        let stale: Vec<TideEntry> = self
            .tide
            .as_ref()
            .and_then(|c| c.run.as_ref())
            .map(|r| r.entries.iter().filter(|e| e.t > now).cloned().collect())
            .unwrap_or_default();
        let _ = self.squad_laps();
        let view = crate::l10n::with_refs(|| {
            let laps = self.squad_laps().clone();
            let mut v = view::build(&self.state, &stale, &laps);
            v.tide_pending = true;
            v
        });
        refs::finish(&self.state, &view)
    }

    /// Any of the engine's read-outs as JSON the same way (`client::refs::json`): sentences come
    /// with their segments.
    pub fn json<T: Serialize>(&self, f: impl FnOnce(&Engine) -> T) -> String {
        let _here = self.state.here();
        refs::json(&self.state, || f(self))
    }

    /// A kept report by id, as JSON (`null` when there is none).
    pub fn report_json(&self, id: u32) -> String {
        let _here = self.state.here();
        #[derive(Serialize)]
        struct ReportView<'a> {
            #[serde(flatten)]
            report: &'a BattleReport,
            #[serde(skip_serializing_if = "Option::is_none")]
            diagnosis: Option<Diagnosis>,
        }

        refs::json(&self.state, || {
            let report = self.report(id)?;
            Some(ReportView {
                report,
                diagnosis: self.report_diagnosis(id),
            })
        })
    }

    /// The diagnosis of the fight behind report `id` as JSON (`null` when it has none). It is read
    /// off the event that keeps the report, which is saved, so it outlives the replay: after a
    /// reload, or once the replay is dropped (`GameState::reports` keeps the latest few), the web
    /// still shows it under “the record is gone”.
    pub fn report_diagnosis_json(&self, id: u32) -> String {
        let _here = self.state.here();
        refs::json(&self.state, || self.report_diagnosis(id))
    }

    fn report_diagnosis(&self, id: u32) -> Option<Diagnosis> {
        self.state
            .events
            .iter()
            .rev()
            .find(|ev| ev.report == Some(id))
            .and_then(|ev| Diagnosis::for_event(&self.state, ev))
    }

    /// The glossary as JSON.
    pub fn glossary_json(&self) -> String {
        let _here = self.state.here();
        self.json(|e| e.glossary())
    }

    /// One changed reading in words: its name and the numbers before and after.
    fn delta(c: &outlook::Change) -> Delta {
        use outlook::{Kind, Value};
        let label = match &c.kind {
            Kind::Resource(r) => r.said(),
            Kind::Income(r) => t!("delta.income", res = r.said()),
            Kind::Power => t!("delta.power"),
            Kind::Border => t!("delta.border"),
            Kind::TideLost => t!("delta.tide_lost", h = balance().tide_horizon / 3600),
            Kind::LostTiles => t!("delta.lost_tiles"),
            Kind::Alerts => t!("delta.alerts"),
            Kind::TrustTarget(id, name) => {
                t!(
                    "delta.trust_target",
                    district = RefKind::District.mark(id, &name.render())
                )
            }
            Kind::Housing => t!("delta.housing"),
            Kind::Unhoused => t!("delta.unhoused"),
            Kind::Talent => t!("delta.talent"),
            Kind::SelfSufficient => t!("delta.self_sufficient"),
            Kind::Roster => t!("delta.roster"),
            Kind::Population => t!("delta.population"),
            Kind::Candidates => t!("delta.candidates"),
        };
        let fmt = |v: &Value| match v {
            Value::Count(n) => n.to_string(),
            Value::Rate(v) => fmt_rate(*v),
            Value::Power(supply, demand) => format!("{}/{}", supply, demand),
            Value::Times(n) => t!("delta.times", n = *n),
            Value::Tiles(v) => {
                if v.is_empty() {
                    t!("delta.none")
                } else {
                    v.iter()
                        .map(|t| board::said(*t))
                        .collect::<Vec<_>>()
                        .join(" ")
                }
            }
            Value::Absent => "—".into(),
            Value::Talent(r) => t!("delta.per_hour", v = format!("{:.1}", *r as f64 / 100.0)),
            Value::Flag(v) => t!(if *v { "delta.yes" } else { "delta.no" }),
        };
        Delta {
            label,
            before: fmt(&c.before),
            after: fmt(&c.after),
            better: c.better,
        }
    }

    /// Whether a command would be accepted now ([`Engine::dry_run`]'s `ok`, without the forecast).
    pub fn accepts(&self, cmd: &Command) -> bool {
        let _here = self.state.here();
        outlook::accepts(&self.state, cmd)
    }

    /// Apply a command to a copy and say what changes, including the next 12 hours of tides.
    pub fn dry_run(&mut self, cmd: &Command) -> DryRun {
        let _here = self.state.here();
        let before_tide = self.tide().to_vec();
        match outlook::dry_run(&self.state, &before_tide, cmd) {
            Err(e) => DryRun {
                ok: false,
                error: Some(e.reason),
                shortfall: e.shortfall,
                irreversible: cmd.changes_shape(),
                deltas: vec![],
                tide_before: vec![],
                tide_after: vec![],
            },
            Ok(o) => DryRun {
                ok: true,
                error: None,
                shortfall: None,
                irreversible: cmd.changes_shape(),
                deltas: o.changes.iter().map(Self::delta).collect(),
                tide_before: view::tide_view(&before_tide),
                tide_after: view::tide_view(&o.tide_after),
            },
        }
    }

    /// 只数试运行以后来潮失守几次（`outlook::lost_below`），数到 `below` 就停：机器人比候选命令
    /// 时用，和 `dry_run(cmd)` 的 `ok`、`tide_after` 里数出来的一样。
    pub fn dry_run_lost(&mut self, cmd: &Command, below: usize) -> Option<usize> {
        let _here = self.state.here();
        // As `dry_run` does: the tide in force now is computed (and cached) first.
        let _ = self.tide();
        outlook::lost_below(&self.state, cmd, below)
    }

    pub fn dry_run_json(&mut self, json: &str) -> String {
        let _here = self.state.here();
        let _ = self.tide();
        let r = match serde_json::from_str::<Command>(json) {
            Ok(cmd) => crate::l10n::with_refs(|| self.dry_run(&cmd)),
            Err(e) => DryRun {
                ok: false,
                error: Some(t!("err.bad_command", err = e)),
                shortfall: None,
                irreversible: false,
                deltas: vec![],
                tide_before: vec![],
                tide_after: vec![],
            },
        };
        refs::finish(&self.state, &r)
    }

    /// Every candidate for a tile's garrison with the next surge fought out in advance.
    pub fn garrison_options(&self, tile: Cell) -> Vec<GarrisonOption> {
        let _here = self.state.here();
        let cy = &self.state.cycle;
        let current = cy.garrison_on(tile);
        preview::garrison(&self.state, tile)
            .into_iter()
            .map(|g| {
                let Some(o) = g.op.and_then(|id| self.state.op(id)) else {
                    return GarrisonOption {
                        op: None,
                        op_ref: None,
                        current: current.is_none(),
                        busy: None,
                        away: false,
                        held: g.held,
                        lost_wave: g.lost_wave,
                        total_waves: g.total_waves,
                        rounds: g.rounds,
                        hp_left_pct: g.hp_left_pct,
                        warden_gain: g.warden_gain,
                    };
                };
                let away = crate::mech::routes::out_with(&self.state, o.id.0);
                let busy = match cy.post(o) {
                    Post::Idle => None,
                    Post::Garrison { tile: t } if t == tile => None,
                    Post::Garrison { tile: t } => {
                        Some(t!("view.garrison.busy_garrison", tile = board::said(t)))
                    }
                    Post::Squad { squad } if away.is_some() => cy
                        .squad(squad)
                        .map(|s| t!("view.garrison.busy_away", squad = s.said())),
                    Post::Squad { squad } => cy
                        .squad(squad)
                        .map(|s| t!("view.garrison.busy_squad", squad = s.said())),
                    Post::Fitted { host } => Some(t!(
                        "view.garrison.busy_fitted",
                        host = self.state.op_mention(host).render()
                    )),
                };
                GarrisonOption {
                    op: Some(o.id.0),
                    op_ref: Some(refs::get(&self.state, RefKind::Op, o.id.0)),
                    current: current == Some(o.id.0),
                    busy,
                    away: away.is_some(),
                    held: g.held,
                    lost_wave: g.lost_wave,
                    total_waves: g.total_waves,
                    rounds: g.rounds,
                    hp_left_pct: g.hp_left_pct,
                    warden_gain: g.warden_gain,
                }
            })
            .collect()
    }

    /// Full logged report of the next surge on `tile` with `op` (None = current setup).
    pub fn preview_surge(&self, tile: Cell, op: Option<Option<u32>>) -> Option<BattleReport> {
        let _here = self.state.here();
        field::surge(&self.state, tile, op, true).map(|(r, _)| r)
    }

    pub fn report(&self, id: u32) -> Option<&BattleReport> {
        let _here = self.state.here();
        self.state
            .reports
            .iter()
            .find(|(i, _)| *i == id)
            .map(|(_, r)| r)
    }

    /// Replay a fight from a squad's running or last trip with the full cause-chain log.
    pub fn trip_battle(&self, squad: u32, tile: Cell) -> Option<BattleReport> {
        let _here = self.state.here();
        crate::mech::routes::replay(&self.state, squad, tile)
    }

    /// 小地图走路预演：现在下 `mission_walk { cell }`（还没进门时是从 `cell` 这个入口进门）会走过
    /// 哪几格、在哪停下开打。不改局面。
    pub fn preview_walk(&self, cell: Cell) -> WalkPreview {
        use crate::mech::skirmish;
        let none = WalkPreview {
            ok: false,
            path: vec![],
            fight_at: None,
            roused_at: None,
            foes: vec![],
        };
        let Some(sk) = crate::mech::missions::skirmish(&self.state) else {
            return none;
        };
        let Some(map) = sk.def() else { return none };
        match skirmish::plan(&self.state, map, sk, cell) {
            Ok(p) => WalkPreview {
                ok: true,
                path: p.path,
                fight_at: p.fight_at,
                roused_at: p.roused_at,
                foes: p.foes,
            },
            Err(_) => none,
        }
    }

    /// 小地图走一趟以后的样子：现在下 `mission_walk { cell }`（没进门时 `cell` 是入口）走完、打完
    /// 是什么局面（站在哪、打掉了哪几组、每人剩多少血）。和真走一样算（同一套 `walk_to` / `enter`），
    /// 不改局面。网页用它在动手前写“打完预计”，在这一趟打完就结束时补上最后一仗的记录。
    pub fn walk_after(&self, cell: Cell) -> Option<view::SkirmishView> {
        let _here = self.state.here();
        use crate::mech::skirmish;
        let mut sk = crate::mech::missions::skirmish(&self.state)?.clone();
        skirmish::go_reporting(&self.state, &mut sk, cell).ok()?;
        view::skirmish_view(&self.state, &sk)
    }

    /// 小地图原地等一回合（`MissionWait`）会打的仗的战报：会走的敌人走过来挨上了才有。不改局面。
    pub fn wait_fights(&self) -> Vec<BattleReport> {
        let _here = self.state.here();
        let Some(sk) = crate::mech::missions::skirmish(&self.state) else {
            return vec![];
        };
        let mut sk = sk.clone();
        crate::mech::skirmish::wait_reporting(&self.state, &mut sk).unwrap_or_default()
    }

    /// 小地图走一趟路上要打的每一仗的完整战报（和 [`Engine::walk_after`] 同一次走法）：网页开打时
    /// 用战报回放器播放。没有仗、或者走不了时是空的。不改局面。
    pub fn walk_fights(&self, cell: Cell) -> Vec<BattleReport> {
        let _here = self.state.here();
        let Some(sk) = crate::mech::missions::skirmish(&self.state) else {
            return vec![];
        };
        let mut sk = sk.clone();
        crate::mech::skirmish::go_reporting(&self.state, &mut sk, cell).unwrap_or_default()
    }

    /// 出击预演: what `Command::Sortie { squad, anchors, repeat }` would do if given now: the
    /// filled-in route, each tile of the first trip, whether it closes, whether it would wait at
    /// home first, what other squads hold, and for a standing route the laps run ahead.
    pub fn preview_sortie(&self, squad: u32, anchors: &[Cell], repeat: bool) -> SortiePreview {
        let _here = self.state.here();
        let f = preview::sortie(&self.state, squad, anchors, repeat);
        let cy = &self.state.cycle;
        let locks = f
            .locks
            .iter()
            .map(|&(tile, by)| LockView {
                tile,
                tile_ref: refs::of(RefKind::Tile, tile),
                squad_ref: refs::get(&self.state, RefKind::Squad, by),
                squad: by,
            })
            .collect();
        let mut out = SortiePreview {
            ok: f.error.is_none(),
            error: f.error,
            anchors: anchors.to_vec(),
            repeat,
            route: f.route.clone(),
            steps: vec![],
            outcome: None,
            minutes: 0,
            seconds: None,
            loot: Resources::default(),
            drops: vec![],
            stopped: None,
            low_hp: false,
            closed: false,
            verdict: None,
            station: None,
            hp_pct: 0,
            wait: f.wait.as_ref().map(|w| view::wait_view(&self.state, w)),
            locks,
            laps: f.laps,
            diagnosis: None,
            away: f
                .away
                .iter()
                .map(|a| AwayView {
                    id: a.id,
                    r#ref: cy.fighter(a.id).and_then(|e| refs::of_def(&e.def)),
                    name: cy
                        .fighter(a.id)
                        .map(|e| crate::mech::unit::name(e).render())
                        .unwrap_or_default(),
                    tile: a.tile,
                    tile_ref: refs::of(RefKind::Tile, a.tile),
                    label: board::label(a.tile),
                    surges: a.surges,
                })
                .collect(),
        };
        let Some(trip) = f.trip else {
            return out;
        };
        out.steps = f
            .route
            .iter()
            .map(|&tile| {
                let r = trip.results.iter().find(|r| r.tile == tile);
                let st = trip.chain.iter().find(|s| s.tile == tile);
                RouteStep {
                    tile,
                    tile_ref: refs::of(RefKind::Tile, tile),

                    fought: r.is_some(),
                    outcome: r.map(|r| r.outcome),
                    rounds: r.map(|r| r.rounds).unwrap_or(0),
                    hp_pct: st.map(|s| s.hp_pct),
                    down: st.map(|s| s.down).unwrap_or(0),
                    healed: st.is_some_and(|s| s.healed),
                    passed: st
                        .map(|s| s.passed.iter().filter_map(|id| pass_step(id)).collect())
                        .unwrap_or_default(),
                    boosted: st.is_some_and(|s| s.boosted),
                    reactions: st
                        .map(|s| {
                            s.reactions
                                .iter()
                                .map(|(id, n)| reaction_hint(&self.state, id, *n))
                                .collect()
                        })
                        .unwrap_or_default(),
                    shield_rounds: match (r, trip.stopped_at) {
                        (Some(r), _) => r.shields.rounds,
                        (None, Some(t)) if t == tile => trip.stop_shields.rounds,
                        _ => 0,
                    },
                }
            })
            .collect();
        let (v, station, hp_pct, _) = preview::verdict(&trip);
        out.verdict = Some(v);
        out.station = station;
        out.hp_pct = hp_pct;
        out.outcome = Some(match trip.stopped_at {
            Some(_) => trip.stop_outcome.unwrap_or(trip.outcome),
            None => trip.outcome,
        });
        out.minutes = (trip.end - trip.start + 59) / 60;
        out.seconds = cy.map.is_some().then_some(trip.end - trip.start);
        out.diagnosis = trip_diagnosis(&self.state, &trip);
        out.loot = trip.loot;
        out.drops = trip.drops;
        out.stopped = trip.stopped_at;
        out.low_hp = trip.stop_hp;
        out.closed = trip.closed;
        out
    }

    /// 角色定义 `def` 的人物页（#378，`view::char_sheet`），JSON（不是角色是 `null`）。
    pub fn character_json(def: &str) -> String {
        serde_json::to_string(&view::char_sheet(def)).unwrap_or_default()
    }

    pub fn content_json() -> String {
        serde_json::to_string(&view::content_view()).unwrap()
    }

    /// The resource table (`view::resources_view`).
    pub fn resources_json() -> String {
        serde_json::to_string(&view::resources_view()).unwrap()
    }

    pub fn balance_json() -> String {
        serde_json::to_string(balance()).unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn started() -> Engine {
        let mut e = Engine::new(11, 1_700_000_000, "test");
        e.command(&Command::ChooseMap { index: 0 }).unwrap();
        e
    }

    /// #354: the forecast played in pieces (`tide_work`), with time passing in between, ends as
    /// the forecast made in one go, byte for byte; the quick view says it is pending until then.
    #[test]
    fn tide_in_pieces_is_the_tide_in_one_go() {
        let now = 1_700_000_000;
        let mut e = Engine::scene("midgame", now, "test").unwrap();
        let _ = e.view_json();
        // A command: the next forecast is made afresh.
        e.state.revision += 1;
        assert!(!e.tide_ready());
        let quick = e.view_json_quick();
        assert!(quick.contains("\"tide_pending\":true"));
        let mut n = 0;
        while !e.tide_work(1800) {
            n += 1;
            if n == 3 {
                e.advance(now + 90);
            }
        }
        assert!(n > 3, "the forecast took {n} pieces");
        assert!(e.tide_ready());
        let mut fresh = Engine::scene("midgame", now, "test").unwrap();
        fresh.state.revision += 1;
        fresh.advance(now + 90);
        let a = serde_json::to_string(e.tide()).unwrap();
        let b = serde_json::to_string(fresh.tide()).unwrap();
        assert_eq!(a, b);
        assert_eq!(e.view_json_quick(), fresh.view_json());
    }

    #[test]
    fn view_serialises_in_both_phases() {
        let mut e = Engine::new(3, 1_700_000_000, "test");
        let v = e.view_json();
        assert!(
            v.contains("\"phase\":\"choosing_map\"")
                || v.contains("ChoosingMap")
                || v.contains("choosing")
        );
        e.command(&Command::ChooseMap { index: 1 }).unwrap();
        let v = e.view_json();
        assert!(v.len() > 1000);
        assert!(!e.view().tide.is_empty() || e.view().border_count == 0);
    }

    #[test]
    fn natural_tide_prediction_and_display_use_the_paused_clock() {
        let mut before = started();
        let first = before.tide().first().unwrap().clone();
        let gap = 37;
        let mut shifted = Engine::from_state(before.state.clone());
        shifted.state.time += gap;
        shifted.state.cycle.paused_secs = gap;
        let mut shifted = Engine::load(&shifted.save()).unwrap();
        let due = first.t + gap;

        let view = shifted.view();
        assert_eq!(view.tiles[first.tile as usize].next_surge, Some(due));
        assert_eq!(
            shifted.tide().first().map(|x| (x.tile, x.t)),
            Some((first.tile, due))
        );
        shifted.state.tide_log = Some(Vec::new());
        shifted.advance(due - 1);
        assert!(shifted.state.tide_log.as_ref().unwrap().is_empty());
        shifted.advance(due);
        let entries = shifted.state.tide_log.as_ref().unwrap();
        assert!(entries.iter().any(|x| x.tile == first.tile && x.t == due));
    }

    /// `collapse` clears the map and the screen between cycles has none; previews must not panic.
    #[test]
    fn dry_run_without_a_map() {
        let mut e = started();
        assert!(e.dry_run(&Command::Collapse).ok);
        e.command(&Command::Collapse).unwrap();
        let d = e.dry_run(&Command::ChooseMap { index: 0 });
        assert!(d.ok && d.deltas.is_empty());
    }

    #[test]
    fn dry_run_leaves_state_alone() {
        let mut e = started();
        let before = e.save();
        let tile = crate::data::board::neighbors(crate::data::board::hq())
            .next()
            .unwrap();
        let d = e.dry_run(&Command::Build {
            tile,
            facility: Some("workshop".into()),
        });
        let _ = d;
        assert_eq!(e.save(), before);
        let bad = e.dry_run_json("{\"cmd\":\"nope\"}");
        assert!(bad.contains("\"ok\":false"));
    }

    #[test]
    fn garrison_options_cover_roster() {
        let mut e = started();
        let v = e.view();
        let border = v.tiles.iter().find(|t| t.border).map(|t| t.i).unwrap();
        let opts = e.garrison_options(border);
        assert_eq!(opts.len(), e.state.cycle.roster_size() + 1);
        let json: serde_json::Value =
            serde_json::from_str(&e.json(|e| e.garrison_options(border))).unwrap();
        let rows = json.as_array().unwrap();
        assert!(rows
            .iter()
            .all(|row| row.get("name").is_none() && row.get("icon").is_none()));
        let militia = rows.iter().find(|row| row["op"].is_null()).unwrap();
        assert_eq!(militia.get("op"), Some(&serde_json::Value::Null));
        assert!(militia.get("op_ref").is_none());
        for row in rows.iter().filter(|row| !row["op"].is_null()) {
            assert_eq!(row["op_ref"]["id"], row["op"].to_string());
        }
    }

    #[test]
    fn laps_ahead_start_with_the_lap_the_route_preview_shows() {
        let mut e = started();
        let v = e.view();
        let sq = v.squads[0].id;
        assert!(
            preview::laps(&e.state, sq, None).is_none(),
            "no standing route yet"
        );
        let route: Vec<Cell> = v
            .tiles
            .iter()
            .filter(|t| t.revealed && !t.owned && t.terrain != "barrier")
            .map(|t| vec![t.i])
            .find(|r| e.preview_sortie(sq, r, true).ok)
            .expect("a tile to walk to");
        let before = e.save();
        let one = e.preview_sortie(sq, &route, true);
        let laps = one.laps.clone().expect("laps of a drawn route");
        assert_eq!(e.save(), before, "previews leave the game alone");
        // The first lap run ahead is the lap the route preview shows.
        assert_eq!(Some(laps.laps[0].verdict), one.verdict);
        assert_eq!(laps.laps[0].hp_pct, one.hp_pct);
        assert_eq!(laps.laps[0].station, one.station);
        assert!(laps.laps.len() <= crate::data::balance().lap_preview as usize);
        // Every tile reached carries the health after it.
        assert!(one.steps.iter().any(|s| s.hp_pct.is_some()));
        // Steady means: went through, and came back as the lap before did.
        if laps.steady {
            let n = laps.laps.len();
            assert!(n >= 2);
            assert_eq!(laps.laps[n - 1].verdict, Verdict::Clear);
            assert_eq!(laps.laps[n - 1].hp_pct, laps.laps[n - 2].hp_pct);
        }
        // Taken up for real, the squad's own laps are the same ones.
        e.command(&Command::Sortie {
            squad: sq,
            anchors: route.clone(),
            repeat: true,
        })
        .unwrap();
        let own = preview::laps(&e.state, sq, None).expect("a standing route");
        assert_eq!(own.laps[0].verdict, laps.laps[0].verdict);
        assert_eq!(own.laps[0].hp_pct, laps.laps[0].hp_pct);
    }

    /// A started game whose first squad stands on a one-tile route that leaves it hurt.
    fn hurt_route() -> (Engine, u32) {
        let mut e = started();
        let v = e.view();
        let sq = v.squads[0].id;
        let route: Vec<Cell> = v
            .tiles
            .iter()
            .filter(|t| t.revealed && !t.owned && t.terrain != "barrier")
            .map(|t| vec![t.i])
            .find(|r| {
                let p = e.preview_sortie(sq, r, true);
                p.ok && p.verdict == Some(Verdict::Clear) && p.hp_pct < 100
            })
            .expect("a tile the squad wins hurt");
        e.command(&Command::Sortie {
            squad: sq,
            anchors: route,
            repeat: true,
        })
        .unwrap();
        (e, sq)
    }

    #[test]
    fn net_output_is_the_laps_loot_less_medicine_over_their_time() {
        let mut e = started();
        let sq = e.view().squads[0].id;
        assert!(
            e.view().squads[0].net_per_hour.is_none(),
            "no standing route, no net output"
        );
        let (mut e, sq2) = hurt_route();
        assert_eq!(sq, sq2);
        // The 用药线 heals anyone short of full, with medicine to spare.
        e.state
            .org
            .rules
            .insert(crate::data::hooks::RULE_AUTO_MEDICATE.into(), true);
        e.state.org.med_line = crate::mech::state::MedLine {
            below_pct: 100,
            reserve: 0,
        };
        e.state.cycle.resources[crate::data::Res::get("medicine")] = 10_000;
        let before = e.save();
        let l = preview::laps(&e.state, sq, None).expect("a standing route");
        assert_eq!(e.save(), before, "previews leave the game alone");
        let secs: i64 = l.laps.iter().map(|x| x.secs).sum();
        assert!(secs > 0);
        let med: i64 = l.laps.iter().map(|x| x.med).sum();
        assert!(med > 0, "the laps' wounds are healed with medicine");
        let scrap: i64 = l
            .laps
            .iter()
            .map(|x| x.loot[crate::data::Res::get("scrap")])
            .sum();
        let loot_med: i64 = l
            .laps
            .iter()
            .map(|x| x.loot[crate::data::Res::get("medicine")])
            .sum();
        assert_eq!(l.per_hour[0], scrap * 3600 * 100 / secs);
        assert_eq!(l.per_hour[4], (loot_med - med) * 3600 * 100 / secs);
        // A big stock lasts: no flag.
        assert_eq!(l.med_laps_left, None);
        // The view carries the same numbers.
        let v = e.view();
        let s = v.squads.iter().find(|s| s.id == sq).unwrap();
        assert_eq!(s.net_per_hour, Some(l.per_hour));
        assert_eq!(s.med_laps_left, None);
        // Without the 用药线 nothing is spent on the way: the net is the loot alone.
        e.state
            .org
            .rules
            .insert(crate::data::hooks::RULE_AUTO_MEDICATE.into(), false);
        let off = preview::laps(&e.state, sq, None).unwrap();
        assert!(off.laps.iter().all(|x| x.med == 0));
        assert_eq!(off.med_laps_left, None);
    }

    #[test]
    fn a_route_the_medicine_cannot_keep_up_with_is_flagged() {
        let (mut e, sq) = hurt_route();
        e.state
            .org
            .rules
            .insert(crate::data::hooks::RULE_AUTO_MEDICATE.into(), true);
        e.state.org.med_line = crate::mech::state::MedLine {
            below_pct: 100,
            reserve: 0,
        };
        // Exactly enough for one lap's heal (as the preview measures it), less than the warning.
        e.state.cycle.resources[crate::data::Res::get("medicine")] = 10_000;
        let l = preview::laps(&e.state, sq, None).unwrap();
        let per_lap = l.laps.iter().map(|x| x.med).max().unwrap();
        assert!(per_lap > 0);
        e.state.cycle.resources[crate::data::Res::get("medicine")] = per_lap;
        e.state.revision += 1;
        let l = preview::laps(&e.state, sq, None).unwrap();
        let left = l
            .med_laps_left
            .expect("the stock runs out within the warning");
        assert!(left < crate::data::balance().lap_med_warn);
        let v = e.view();
        let s = v.squads.iter().find(|s| s.id == sq).unwrap();
        assert_eq!(s.med_laps_left, Some(left));
        let json = serde_json::to_string(s).unwrap();
        assert!(json.contains("\"med_laps_left\""));
        // Nothing at all to heal with: the 用药线 skips the squad, flagged at zero laps.
        e.state.cycle.resources[crate::data::Res::get("medicine")] = 0;
        assert_eq!(
            preview::laps(&e.state, sq, None).unwrap().med_laps_left,
            Some(0)
        );
        // Plenty again: the flag goes, and the view leaves the field out.
        e.state.cycle.resources[crate::data::Res::get("medicine")] = 10_000;
        e.state.revision += 1;
        let v = e.view();
        let s = v.squads.iter().find(|s| s.id == sq).unwrap();
        assert!(!serde_json::to_string(s).unwrap().contains("med_laps_left"));
    }

    #[test]
    fn trip_replay_matches_result() {
        let mut e = started();
        let start = e.state.time;
        // Give squad 1 a short route into the fog edge if one validates.
        let v = e.view();
        let sq = v.squads[0].id;
        let targets: Vec<Cell> = v
            .tiles
            .iter()
            .filter(|t| t.revealed && !t.owned && t.terrain != "barrier")
            .map(|t| t.i)
            .collect();
        let mut set = false;
        for t in targets {
            if e.command(&Command::Sortie {
                squad: sq,
                anchors: vec![t],
                repeat: true,
            })
            .is_ok()
            {
                set = true;
                break;
            }
        }
        assert!(set);
        e.advance(start + 60);
        let s = e.state.cycle.squad(sq).unwrap();
        let trip = s.trip.as_ref().or(s.last.as_ref()).unwrap().clone();
        if let Some(r) = trip.results.first() {
            let replay = e.trip_battle(sq, r.tile).unwrap();
            assert_eq!(replay.outcome, r.outcome);
            assert!(!replay.log.is_empty());
        }
    }
}
