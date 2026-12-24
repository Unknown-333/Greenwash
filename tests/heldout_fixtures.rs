//! The held-out set, written by a helper that saw only SPEC.md.
//! Measurement only: it prints the score and never fails on it.
//! Run with: cargo test --test heldout_fixtures -- --ignored --nocapture

use std::path::Path;

#[test]
#[ignore]
fn heldout_fixtures() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures").join("heldout");
    if !dir.exists() {
        println!("no fixtures/heldout yet");
        return;
    }
    let set = greenwash::fixture::run_set(&dir).expect("run fixtures");
    println!("{}", set.summary());
}
