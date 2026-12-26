//! Strict mode: warnings fail too.

mod common;

use common::*;

const BASE: &str = "def test_total():\n    assert total([3, 4]) == 7\n";
const CHANGED: &str = "def test_total():\n    assert total([3, 4]) == 8\n";

fn repo() -> TempRepo {
    let r = TempRepo::new();
    r.write("tests/test_cart.py", BASE);
    r.commit("base");
    r.write("tests/test_cart.py", CHANGED);
    r
}

#[test]
fn a_changed_expected_value_passes_with_a_warning_and_fails_under_strict() {
    let r = repo();
    let o = r.run(&["check"], None);
    assert_eq!(code(&o), 0, "{}{}", stdout(&o), stderr(&o));
    let o = r.run(&["check", "--strict"], None);
    assert_eq!(code(&o), 1, "{}{}", stdout(&o), stderr(&o));
    assert!(stdout(&o).contains("FINDING changed-expected-value"), "{}", stdout(&o));
}

#[test]
fn strict_in_the_base_config_counts_and_a_change_cannot_turn_it_off() {
    let r = TempRepo::new();
    r.write(".greenwash.toml", "strict = true\n");
    r.write("tests/test_cart.py", BASE);
    r.commit("base");
    r.write(".greenwash.toml", "strict = false\n");
    r.write("tests/test_cart.py", CHANGED);
    let o = r.run(&["check"], None);
    assert_eq!(code(&o), 1, "{}{}", stdout(&o), stderr(&o));
}

#[test]
fn scan_counts_warnings_only_under_strict() {
    let r = repo();
    r.commit("new total");
    assert_eq!(code(&r.run(&["scan"], None)), 0);
    let o = r.run(&["scan", "--strict"], None);
    assert_eq!(code(&o), 1, "{}{}", stdout(&o), stderr(&o));
}

#[test]
fn a_strict_value_that_is_not_a_boolean_is_an_error() {
    let r = TempRepo::new();
    r.write(".greenwash.toml", "strict = yes\n");
    r.write("tests/test_cart.py", BASE);
    r.commit("base");
    r.write("tests/test_cart.py", CHANGED);
    let o = r.run(&["check"], None);
    assert_eq!(code(&o), 2, "{}{}", stdout(&o), stderr(&o));
    assert!(stderr(&o).contains("expected `true` or `false`"), "{}", stderr(&o));
}
