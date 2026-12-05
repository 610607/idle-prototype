//! Idle prototype rules engine (design v1).
//!
//! Everything that decides an outcome lives here; the web and iOS clients only render view models
//! and send commands. All maths is integer (basis points for percentages) and every random roll
//! comes from the seeded [`kernel::rng::Rng`], so the same save and the same commands give the same
//! result on every platform.
//!
//! # Layers
//!
//! Each layer may use only the layers above it in this list (`tests/layers.rs` checks it). The
//! engine layer, the data layer's generic part and the rules layer are what another game reuses
//! (`tests/minigame.rs` is one):
//!
//! | layer | module | what lives there | changes when |
//! |---|---|---|---|
//! | 本地化 | [`l10n`] (+ `locales/`) | text catalogs, `t!` / `txt!`, stored text | wording or a new language |
//! | 引擎 | [`kernel`] | board geometry, seeded random, the discrete-event clock, save envelope, hashing, the entity store | almost never: it knows no game rule |
//! | 数据 | [`data`] (+ `content/`) | the generic sentence grammar ([`data::grammar`]: conditions, events, the verb register's shape), this game's vocabulary, content definitions, the balance table, loading and validation | a new entry (JSON only), or a new effect kind (schema + the mechanic that reads it) |
//! | 规则 | [`rules`] | game-agnostic rule parts: the event bus, reading conditions, running verbs by index, "every so often", entity/container reads and writes | almost never: it knows no game |
//! | 战斗 | [`battle`] | one battle: input and report, scheduling, sentences run in a fight, the fight's events and verbs; a pure function of the input and a rule book ([`battle::Rules`], [`battle::Book`]), knowing no game state, map or tile | a battle rule |
//! | 游戏 | [`mech`] | this game's state and rules: economy, defense, routes, research, the cycle; building a battle's input | a new mechanic |
//! | 客户端 | [`client`] | the `Engine` facade (commands, previews, views), the text client, wasm bindings | a new thing to show or preview |
//!
//! See `docs/architecture.md` for how to add an entry and how to add a mechanic.

pub mod l10n;

pub mod kernel;

pub mod data;

pub mod rules;

pub mod battle;

pub mod mech;

pub mod client;
