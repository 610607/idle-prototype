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

pub struct Engine {
    pub state: GameState,
    tide: Option<TideCache>,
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
    pub held: bool,
    pub lost_wave: Option<u8>,
    pub total_waves: u8,
    pub rounds: u32,
    pub hp_left_pct: i32,
    pub warden_gain: i32,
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
        let home = &crate::data::start::start().home_map;
        Engine::new_map(seed, now, device, home).expect("start.json home_map is a map")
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

    pub fn view(&mut self) -> view::View {
        let _here = self.state.here();
        let tide = self.tide().to_vec();
        view::build(&self.state, &tide)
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
        let view = crate::l10n::with_refs(|| {
            let mut v = view::build(&self.state, &stale);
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
                        held: g.held,
                        lost_wave: g.lost_wave,
                        total_waves: g.total_waves,
                        rounds: g.rounds,
                        hp_left_pct: g.hp_left_pct,
                        warden_gain: g.warden_gain,
                    };
                };
                let busy = match cy.post(o) {
                    Post::Idle => None,
                    Post::Garrison { tile: t } if t == tile => None,
                    Post::Garrison { tile: t } => {
                        Some(t!("view.garrison.busy_garrison", tile = board::said(t)))
                    }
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
        e.state.cycle.unlocks = None;
        e
    }

    #[test]
    fn view_serialises() {
        let mut e = Engine::new(3, 1_700_000_000, "test");
        let v = e.view_json();
        assert!(v.len() > 1000);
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
}
