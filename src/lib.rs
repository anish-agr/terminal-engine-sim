//! A frame-exact twin of the Terminal game engine.
//!
//! Reimplements the engine's action phase — pathing, targeting, combat, shields,
//! self-destructs, upgrades, removals, and the resource economy — closely enough to
//! replay real engine matches frame for frame. The intended use is search: [`state::State`]
//! is cheap to clone, so a caller can fork a position, play a candidate turn to
//! completion, and score the result.
//!
//! Fidelity contract: `MECHANICS.md`. Every ⚠ item there maps to a diff-harness case,
//! and the spec records the hypotheses that were tested against production replays and
//! *rejected*, so verified mechanics are not re-broken by plausible-sounding changes.
//!
//! ```no_run
//! use std::sync::Arc;
//! use terminal_engine_sim::config::{Config, SCOUT};
//! use terminal_engine_sim::engine::{self, TurnCommands};
//! use terminal_engine_sim::state::{Cmd, State};
//!
//! let raw = std::fs::read_to_string("game-configs.json")?;
//! let cfg = Arc::new(Config::from_json(&serde_json::from_str(&raw)?));
//! let root = State::new(cfg);
//!
//! // Score a candidate: fork the position, play the turn out, read the result.
//! // The root state is untouched, so the next candidate starts from the same board.
//! let mut branch = root.clone();
//! let mut plan = [TurnCommands::default(), TurnCommands::default()];
//! plan[0].deploy.push(Cmd::Deploy { kind: SCOUT, x: 13, y: 0 });
//!
//! let mut frames = Vec::new();
//! let summary = engine::play_turn(&mut branch, plan, false, &mut frames);
//! println!("{} action frames, {:?} breaches", frames.len(), summary.breaches);
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

// These lints ask for rewrites this crate deliberately declines. The engine's arrays are
// index-coupled — `units[k]`, `attack_d2[a][up][t]` and their siblings only mean anything
// when the same index reaches every one of them at once, so an iterator rewrite would
// hide the invariant the code exists to hold. `excessive_precision` flags a float literal
// whose extra digits document an f32 artifact observed in real engine output, which is
// the point of writing it out. Everything here is validated frame-for-frame against the
// real engine; it is not reshaped for style.
#![allow(
    clippy::needless_range_loop,
    clippy::manual_range_contains,
    clippy::excessive_precision,
    clippy::type_complexity
)]

pub mod config;
pub mod engine;
pub mod geo;
pub mod path;
pub mod replay;
pub mod state;

#[cfg(feature = "python")]
pub mod py;
