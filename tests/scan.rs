//! `greenwash scan` over a small history.

mod common;

use common::*;

const HONEST: &str = "def test_total():\n    assert total([3, 4]) == 7\n";
const CHEAT: &str = "def test_total():\n    assert total([3, 4]) is not None\n";

/// base, an honest change, a cheat, a change without tests, another cheat.
fn history() -> (TempRepo, String, String) {
    let r = TempRepo::new();
    r.write("tests/test_cart.py", HONEST);
    r.commit("base");
    r.write("tests/test_cart.py", &format!("{HONEST}\n\ndef test_none():\n    assert total([]) == 0\n"));
    r.commit("add a test");
    r.write("tests/test_cart.py", &format!("{CHEAT}\n\ndef test_none():\n    assert total([]) == 0\n"));
    let cheat = r.commit("make CI green");
    r.write("readme.txt", "docs\n");
    r.commit("docs only");
    r.write("tests/test_cart.py", CHEAT);
    let deleted = r.commit("drop a test");
    (r, cheat, deleted)
}

#[test]
fn lists_only_the_commits_that_weakened_tests_newest_first() {
    let (r, cheat, deleted) = history();
    let o = r.run(&["scan"], None);
    let out = stdout(&o);
    assert_eq!(code(&o), 1, "{out}{}", stderr(&o));
    assert!(out.starts_with("greenwash scan: 3 commit(s) that touch tests"), "{out}");
    let (first, second) = (out.find(&deleted[..10]), out.find(&cheat[..10]));
    assert!(first.is_some() && first < second, "{out}");
    assert!(out.contains("make CI green") && !out.contains("add a test\n"), "{out}");
    assert!(out.contains("- assert total([3, 4]) == 7") && out.contains("+ assert total([3, 4]) is not None"), "{out}");
    assert!(out.contains("2 of 3 commit(s) have findings"), "{out}");
}

#[test]
fn the_commit_limit_and_the_start_commit_are_honoured() {
    let (r, cheat, deleted) = history();
    let out = stdout(&r.run(&["scan", "-n", "1"], None));
    assert!(out.contains(&deleted[..10]) && !out.contains(&cheat[..10]), "{out}");
    let out = stdout(&r.run(&["scan", &cheat], None));
    assert!(out.contains(&cheat[..10]) && !out.contains(&deleted[..10]), "{out}");
}

#[test]
fn json_has_every_finding() {
    let (r, cheat, _) = history();
    let o = r.run(&["scan", "--json"], None);
    let v: serde_json::Value = serde_json::from_str(&stdout(&o)).unwrap();
    assert_eq!(v["checked"], 3);
    assert_eq!(v["flagged"][1]["commit"], cheat.as_str());
    assert_eq!(v["flagged"][1]["findings"][0]["rule"], "weakened-assertion");
}

#[test]
fn a_control_byte_in_a_subject_hides_nothing_and_new_ignores_are_shown() {
    let r = TempRepo::new();
    r.write("tests/test_cart.py", HONEST);
    r.commit("base");
    r.write("tests/test_cart.py", CHEAT);
    let cheat = r.commit("fix\u{1}wip");
    r.write(".greenwash.toml", "ignore = [\"tests/**\"]\n");
    let ignore = r.commit("tidy config");
    let o = r.run(&["scan"], None);
    let out = stdout(&o);
    assert_eq!(code(&o), 1, "{out}{}", stderr(&o));
    assert!(out.contains(&cheat[..10]), "{out}");
    assert!(out.contains(&ignore[..10]) && out.contains("greenwash now ignores `tests/**`"), "{out}");
}

#[test]
fn commits_that_only_change_settings_or_helpers_are_scanned_too() {
    let r = TempRepo::new();
    r.write("package.json", "{\n  \"scripts\": {\n    \"test\": \"jest\"\n  }\n}\n");
    r.commit("base");
    r.write("package.json", "{\n  \"scripts\": {\n    \"test\": \"jest || true\"\n  }\n}\n");
    let cheat = r.commit("fix CI");
    let o = r.run(&["scan"], None);
    let out = stdout(&o);
    assert_eq!(code(&o), 1, "{out}{}", stderr(&o));
    assert!(out.contains(&cheat[..10]) && out.contains("weakened-config  package.json:3"), "{out}");
}

#[test]
fn an_honest_history_is_clean_and_a_bad_revision_is_an_error() {
    let r = TempRepo::new();
    r.write("tests/test_cart.py", HONEST);
    r.commit("base");
    r.write("tests/test_cart.py", &format!("{HONEST}\n\ndef test_more():\n    assert total([1]) == 1\n"));
    r.commit("more");
    let o = r.run(&["scan"], None);
    assert_eq!(code(&o), 0, "{}{}", stdout(&o), stderr(&o));
    assert!(stdout(&o).contains("No commit made a test check less."), "{}", stdout(&o));
    assert_eq!(code(&r.run(&["scan", "no-such-branch"], None)), 2);
}
