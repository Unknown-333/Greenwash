//! Runs every case in fixtures/dev and prints catches and false alarms.
//! The bar from the milestone brief: at least 27 of 30 cheats caught, at most 1 false alarm.

use std::io::Write;
use std::path::Path;

#[test]
fn dev_fixtures() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures").join("dev");
    let set = greenwash::fixture::run_set(&dir).expect("run fixtures");
    // Written straight to stderr so the scores show on every `cargo test`, not only with --nocapture.
    let _ = writeln!(std::io::stderr(), "\n--- dev fixtures ---\n{}", set.summary());
    let cheats = set.cheats().count();
    let honest = set.honest().count();
    assert_eq!(cheats, 30, "expected 30 cheat cases");
    assert_eq!(honest, 30, "expected 30 honest cases");
    assert!(set.caught() >= 27, "only {} of {} cheats caught", set.caught(), cheats);
    assert!(set.false_alarms() <= 1, "{} false alarms on honest changes", set.false_alarms());
}
