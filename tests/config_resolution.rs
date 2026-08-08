//! Config-resolution tests over a synthetic ruleset authored for this repo.
//!
//! The competition's own `game-configs.json` is Correlation One's and is not redistributed
//! here, so these tests use invented stat values chosen to exercise the resolver's edges:
//! upgrade inheritance, the range-to-squared-distance thresholds, and the boundary rule
//! that makes an exact-distance shield grant land inside the radius. Tests that assert
//! against real season numbers live in `src/config.rs` behind `TERMINAL_GAME_CONFIG`.

use serde_json::json;
use terminal_engine_sim::config::{Config, DEMOLISHER, INTERCEPTOR, SCOUT, SUPPORT, TURRET, WALL};

/// Six units in engine order: wall, support, turret, scout, demolisher, interceptor.
///
/// The wall carries an `upgrade` block that overrides health but omits `cost1`, which is
/// the case that matters: the engine inherits the *base* cost rather than defaulting to
/// zero. The support's upgrade widens `shieldRange` to exactly 7.0 so the squared-distance
/// boundary at d2 = 49 can be asserted.
fn synthetic_config() -> Config {
    let root = json!({
        "unitInformation": [
            {   // WALL — upgrade omits cost1 on purpose
                "cost1": 3.0, "startHealth": 20.0, "getHitRadius": 0.01,
                "refundPercentage": 0.75, "turnsRequiredToRemove": 1.0,
                "unitCategory": 0,
                "upgrade": { "startHealth": 90.0 }
            },
            {   // SUPPORT — upgrade widens shield range to the 7.0 boundary
                "cost1": 6.0, "startHealth": 25.0, "getHitRadius": 0.01,
                "shieldPerUnit": 3.0, "shieldRange": 2.5, "shieldBonusPerY": 0.4,
                "unitCategory": 0,
                "upgrade": { "cost1": 8.0, "shieldRange": 7.0, "shieldPerUnit": 5.0 }
            },
            {   // TURRET — upgrade DROPS range, as the real ruleset does
                "cost1": 5.0, "startHealth": 80.0, "getHitRadius": 0.01,
                "attackDamageWalker": 10.0, "attackRange": 4.5,
                "unitCategory": 0,
                "upgrade": { "cost1": 7.0, "attackRange": 3.5, "attackDamageWalker": 20.0 }
            },
            {   // SCOUT
                "cost2": 1.0, "startHealth": 12.0, "getHitRadius": 0.01,
                "attackDamageWalker": 2.0, "attackDamageTower": 2.0, "attackRange": 3.5,
                "speed": 1.0, "playerBreachDamage": 1.0, "metalForBreach": 1.0,
                "selfDestructDamageWalker": 12.0, "selfDestructRange": 1.5,
                "selfDestructStepsRequired": 5.0, "unitCategory": 1
            },
            {   // DEMOLISHER
                "cost2": 2.0, "startHealth": 5.0, "getHitRadius": 0.01,
                "attackDamageWalker": 8.0, "attackDamageTower": 8.0, "attackRange": 4.5,
                "speed": 0.5, "playerBreachDamage": 1.0, "metalForBreach": 1.0,
                "unitCategory": 1
            },
            {   // INTERCEPTOR — deals no structure damage
                "cost2": 1.0, "startHealth": 40.0, "getHitRadius": 0.01,
                "attackDamageWalker": 15.0, "attackDamageTower": 0.0, "attackRange": 4.5,
                "speed": 0.25, "playerBreachDamage": 1.0, "metalForBreach": 1.0,
                "unitCategory": 1
            }
        ],
        "resources": {
            "startingHP": 30.0, "startingCores": 40.0, "startingBits": 5.0,
            "coresPerRound": 5.0, "bitsPerRound": 5.0, "bitGrowthRate": 1.0,
            "turnIntervalForBitSchedule": 10.0, "bitDecayPerRound": 0.25,
            "maxBits": 999999.0
        }
    });
    Config::from_json(&root)
}

#[test]
fn upgrade_overrides_only_the_fields_it_names() {
    let c = synthetic_config();
    assert_eq!(c.stats(WALL, false).start_health, 20.0);
    assert_eq!(c.stats(WALL, true).start_health, 90.0);
    // The upgrade block omits cost1, so the upgrade price inherits the base cost.
    // Defaulting to 0.0 here would make upgrades free and silently skew SP accounting.
    assert_eq!(c.stats(WALL, false).upgrade_cost_sp, 3.0);
    assert_eq!(c.stats(SUPPORT, false).upgrade_cost_sp, 8.0);
    // Fields absent from the upgrade block keep their base values.
    assert_eq!(c.stats(SUPPORT, true).shield_bonus_per_y, 0.4);
    assert_eq!(c.stats(WALL, false).refund_pct, 0.75);
}

#[test]
fn upgrading_a_turret_shrinks_its_range() {
    let c = synthetic_config();
    assert_eq!(c.stats(TURRET, false).attack_range, 4.5);
    assert_eq!(c.stats(TURRET, true).attack_range, 3.5);
    assert_eq!(c.stats(TURRET, true).dmg_walker, 20.0);
    assert_eq!(c.stats(INTERCEPTOR, false).dmg_tower, 0.0);
}

#[test]
fn range_resolves_to_squared_distance_thresholds() {
    let c = synthetic_config();
    // (4.5 + 0.01)^2 = 20.34 -> the largest integer d2 inside the radius is 20.
    assert_eq!(c.attack_d2[TURRET as usize][0][SCOUT as usize], 20);
    // (3.5 + 0.01)^2 = 12.32 -> 12.
    assert_eq!(c.attack_d2[TURRET as usize][1][SCOUT as usize], 12);
    assert_eq!(c.attack_d2[DEMOLISHER as usize][0][TURRET as usize], 20);
    // (1.5 + 0.01)^2 = 2.28 -> 2.
    assert_eq!(c.sd_d2[SCOUT as usize][0], 2);
}

#[test]
fn shield_boundary_includes_the_exact_distance() {
    let c = synthetic_config();
    // (2.5 + 0.01)^2 = 6.30 -> 6.
    assert_eq!(c.shield_d2[SUPPORT as usize][0], 6);
    // (7.0 + 0.01)^2 = 49.14, so d2 = 49 is INSIDE the radius. A strict `dist < range`
    // reading excludes it; that experiment regressed a previously frame-exact corpus and
    // was reverted. See MECHANICS.md, "shield boundary".
    assert_eq!(c.shield_d2[SUPPORT as usize][1], 49);
}

#[test]
fn resource_schedule_reads_through() {
    let c = synthetic_config();
    assert_eq!(c.start_hp, 30.0);
    assert_eq!(c.decay, 0.25);
    assert_eq!(c.mp_interval, 10);
    assert_eq!(c.turns_to_remove, 1);
}
