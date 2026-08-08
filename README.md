# terminal-engine-sim

**A frame-exact reimplementation of the [Terminal](https://terminal.c1games.com/rules) game engine, in Rust — fast enough to fork per candidate move.**

Terminal is a simultaneous-commit tower-defense game played on a 28×28 diamond. Both players secretly commit a full turn — structures built, upgraded, or marked for removal; mobile units launched — and the turn then resolves as a deterministic sequence of action frames: units path toward the far edge and repath as walls fall around them, turrets and units select targets by a strict priority rule, supports project shields that scale with board depth, trapped units self-destruct, and units reaching the far edge breach.

This crate reimplements that engine from scratch. Across a corpus of **3,847 real ranked matches, it reproduces 99.87% of 3,451,316 engine action frames exactly**, and 3,489 of those matches replay end to end without a single divergent frame.

```
== ladder-15330187.replay: turns 28/28 ok, frames 433/433 ok, restore 27/27 ok
PASS
```

## Why this exists

The official engine is a Java process that plays one match at a time over a socket. That is fine for playing games and useless for three things:

- **Search.** Evaluating a Terminal plan requires simulating it — whether a 14-scout wave breaches depends on exact pathing through exact structures with exact shield arithmetic. A search that scores every (own plan, opponent plan) pair needs to fork a position hundreds of times per decision, in-process.
- **Self-play training.** A 50-turn game is roughly 100 decisions and thousands of simulated turns. No subprocess fleet gets close.
- **Replay analysis.** Re-executing scraped matches to extract features, verify a parser, or attribute an outcome needs an engine you can call as a library.

`State` is a plain clonable struct, so forking a position is a memcpy-shaped operation rather than a process launch:

```rust
use std::sync::Arc;
use terminal_engine_sim::config::{Config, SCOUT};
use terminal_engine_sim::engine::{self, TurnCommands};
use terminal_engine_sim::state::{Cmd, State};

let raw = std::fs::read_to_string("game-configs.json")?;
let cfg = Arc::new(Config::from_json(&serde_json::from_str(&raw)?));
let root = State::new(cfg);

// Score a candidate: fork, play the turn out, read the result.
// `root` is untouched, so the next candidate starts from the same board.
let mut branch = root.clone();
let mut plan = [TurnCommands::default(), TurnCommands::default()];
plan[0].deploy.push(Cmd::Deploy { kind: SCOUT, x: 13, y: 0 });

let mut frames = Vec::new();
let summary = engine::play_turn(&mut branch, plan, false, &mut frames);
println!("{} frames, breach damage {:?}", frames.len(), summary.breaches);
```

Measured throughput on a single core: **~3,200 turns/sec** on a 60-turn ladder replay (Windows laptop, release build with fat LTO). Run `tsim bench <replay>` to measure it on your own hardware. Path fields are cached per (target edge, pocket, wall layout), and every range check is an integer squared-distance comparison rather than a float distance.

## How fidelity is measured

Claiming "frame-exact" is only worth anything with an instrument behind it. The `tsim diff` harness re-executes a real replay against the simulator and compares **every action frame** — unit positions, health values, and the full event stream.

The design decision that makes the numbers meaningful is **per-turn resync**: for each turn the harness reconstructs state from the replay's own turn frame, re-applies the exact deploy commands (recovered from spawn events, with the engine's unit IDs), simulates the action phase, and diffs. One early mismatch therefore can't cascade and invalidate the rest of the match — every divergence is an independent, attributable data point. The end-of-turn restore step (removals, refunds, decay, income) is validated separately against the *next* turn frame.

```bash
cargo build --release            # build the CLI *without* --features python (see below)
./target/release/tsim diff my-match.replay
./target/release/tsim bench my-match.replay 200
```

`tsim diff` exits nonzero on any divergence, so it drops straight into CI as a gate.

| Corpus | Result |
|---|---|
| 3,847 ranked replays, 3,451,316 action frames | **99.87% of frames exact** |
| Full matches with zero divergent frames | **3,489 / 3,847** |

## What the rules page doesn't tell you

Most of the work in a project like this is not writing a simulator — it is discovering the dozen behaviors that separate a *plausible* simulator from an exact one. Each of the following was derived from production replay evidence and is recorded, with its evidence, in [`MECHANICS.md`](MECHANICS.md).

**Refunds are quantized per structure, not per transaction.** Removing several structures at once refunds each one rounded to the nearest tenth, half-up, *before* summing. Caught on a turn where the raw sum was 5.146667 and the engine paid exactly 5.100000. Validated at scale across 229 removal-only turns: per-structure rounding matches **229/229**, while raw summation matches 184, floor 206, and ceil 199.

**Upgrading a structure gives it a new engine ID — and the attack-order tie-break follows.** A wall built as id 143 logs a *second* spawn event as id 158 when upgraded. Advancing an internal counter without writing the new ID back leaves targeting subtly wrong in near-ties, which is exactly the kind of bug that produces a simulator that is 99% right forever.

**The frame order is movement → shields → attacks**, not the order the rules page implies. The dispositive evidence: scouts spawned inside a support's range receive their shield grant tagged with their *post-move* tile. Adopting the documented order introduces a one-frame lag that shows up immediately in the corpus.

**The engine's arithmetic is f32, and reproducing it means reproducing the rounding.** A production replay serializes a shield grant as the literal `6.1000004` — precisely the f32 evaluation of `4 + 0.3×7`. Computing that in f64 lands one ULP high and breaks exactness downstream. Ranges resolve to integer squared-distance thresholds, and the boundary matters: an upgraded support with range 7.0 *does* grant at d² = 49.

`MECHANICS.md` also records the hypotheses that were tested and **rejected**, which is the part that keeps a spec honest. Shield caps, a reordered attack phase, and post-decay resource quantization were each proposed as fixes, checked against production data, and refuted — a shield cap can't be right when the corpus contains a unit taking eight separate grants to 56.6 HP, and all 32 candidate quantization models fail chain validation. Verified mechanics stay protected from plausible-sounding changes.

The most instructive finding wasn't a bug at all. The worst-diverging replays shared one signature: a 1–3 point player-health drop at a turn boundary with no breach, damage, or self-destruct event anywhere near it. That is the competition's **compute-time penalty** — one health per second over the turn cap, a function of the *opponent's* wall-clock time that never appears in replay JSON. It is missing input, not a state-transition error, and no rules-only simulator can reconstruct it. Excluding those matches, true fidelity is materially higher than the headline number.

## Layout

| Module | Purpose |
|---|---|
| `engine` | The action phase: movement, shields, attacks in creation order with sequential damage, deaths, repathing |
| `path` | Port of the official pathfinder; `NavField` cached per (edge, pocket, layout) |
| `state` | Board, units, resources, deploy-phase command application, end-of-turn restore |
| `config` | Ruleset JSON to flat per-(kind, upgraded) stats, including upgrade-inheritance semantics |
| `geo` | 28×28 diamond geometry, edges, quadrants |
| `replay` | Replay parsing and the frame-exact diff harness |
| `py` | PyO3 bindings (feature-gated) |

Roughly 3,000 lines of Rust with **one runtime dependency** (`serde_json`).

## Python bindings

```bash
maturin build --release --features python
```

Exposes a single `Game` class shaped for search: `fork()` for branching, `play_turn(p1_cmds, p2_cmds)` returning frames, breaches, and structure damage, `board_planes(player)` emitting feature tensors as raw bytes for zero-copy ingestion, plus `stats`, `pathfind`, `affordable`, and `game_over`/`winner`. Commands use a tuple ABI — `(kind, x, y)` — and invalid commands are silently skipped, matching the engine's own semantics, so a plan that is legal here is a plan the real server accepts.

> **Build ordering matters.** Cargo applies `--features` package-wide, so `cargo build --features python` also rebuilds the `tsim` binary under PyO3's `extension-module` ABI — which makes it exit silently with no output when run outside a Python host. Always build the CLI *without* the feature before running a fidelity check. This bit us once and cost a full 3,000-replay validation run; the `python` feature is off by default because of it.

## Running the tests

```bash
cargo test
```

Config-resolution tests run against a synthetic ruleset authored for this repo, so they work on a fresh clone. Tests that assert against real season values are gated on an environment variable and skip when it is absent:

```bash
TERMINAL_GAME_CONFIG=/path/to/game-configs.json cargo test
```

## Relationship to Correlation One

Terminal is a game by Correlation One, and this project is unaffiliated with and unendorsed by them. "Terminal" and "Correlation One" are used here only to describe what this simulator simulates.

This crate contains **no Correlation One code or assets**. It is an independent implementation written from the public rules and from black-box observation of engine output — no decompilation. The competition ruleset (`game-configs.json`), the engine binary, and replay files are theirs and are deliberately **not redistributed**; supply your own copies from the [starter kit](https://github.com/correlation-one/C1GamesStarterKit) to run the fidelity harness. Note that their license carries non-commercial and non-competing terms, so if you plan to use this crate for anything beyond research or competition play, read it first.

## Provenance

Extracted from [terminal-velocity](https://github.com/anish-agr/terminal-velocity), a full competition agent built for Citadel's Terminal competition in July 2026 — where this simulator powered both league self-play training and the live opponent model on the ranked server. That repo has the engineering report, the training system, and the deployment stack; this one is just the engine, standalone and reusable.

## License

MIT. See [LICENSE](LICENSE).
