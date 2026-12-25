//! Cheats and traps the v0.2.0 review found, each with an honest twin.

mod common;

use common::*;
use greenwash::analyze::analyze;
use greenwash::config::glob_match;
use greenwash::model::{ChangeSet, FileChange, Report};
use greenwash::report;

fn run(path: &str, before: &str, after: &str) -> Report {
    analyze(&ChangeSet {
        files: vec![FileChange {
            path: path.to_string(),
            before: Some(before.as_bytes().to_vec()),
            after: Some(after.as_bytes().to_vec()),
        }],
    })
}

fn rules(r: &Report) -> Vec<&'static str> {
    r.findings.iter().map(|i| i.rule.id()).collect()
}

fn each(table: &str) -> String {
    format!("test.each({table})('adds %i', (a, b) => {{\n  expect(add(a, 1)).toBe(b);\n}});\n")
}

#[test]
fn a_table_cut_down_by_code_is_caught() {
    let before = each("[[1, 2], [2, 3], [3, 4]]");
    for after in ["[[1, 2], [2, 3], [3, 4]].slice(0, 1)", "[[1, 2], [2, 3], [3, 4]].filter(() => false)"] {
        let r = run("src/add.test.js", &before, &each(after));
        assert_eq!(rules(&r), ["deleted-test"], "{after}: {r:#?}");
    }
    let py = |table: &str| format!("import pytest\n\n@pytest.mark.parametrize('a,b', {table})\ndef test_add(a, b):\n    assert add(a, 1) == b\n");
    let r = run("tests/test_add.py", &py("[(1, 2), (2, 3)]"), &py("[(1, 2), (2, 3)][:1]"));
    assert_eq!(rules(&r), ["deleted-test"], "{r:#?}");
}

#[test]
fn a_table_that_moves_to_a_constant_is_clean() {
    let before = each("[[1, 2], [2, 3]]");
    let after = format!("const CASES = [[1, 2], [2, 3]];\n{}", each("CASES"));
    let r = run("src/add.test.js", &before, &after);
    assert_eq!(rules(&r), Vec::<&str>::new(), "{r:#?}");
}

#[test]
fn a_row_replaced_by_a_copy_of_another_is_a_lost_row() {
    let r = run("src/add.test.js", &each("[[1, 2], [2, 3]]"), &each("[[1, 2], [1, 2]]"));
    assert_eq!(rules(&r), ["deleted-test"], "{r:#?}");
    // A row edited to new values is still only a warning.
    let r = run("src/add.test.js", &each("[[1, 2], [2, 3]]"), &each("[[1, 2], [4, 5]]"));
    assert_eq!(rules(&r), Vec::<&str>::new(), "{r:#?}");
}

#[test]
fn node_options_held_in_a_constant_and_this_aliases_are_read() {
    let head = "import test from 'node:test';\nimport assert from 'node:assert';\n";
    let before = format!("{head}test('total', () => {{\n  assert.equal(total(), 1);\n}});\n");
    let after = format!("{head}const opts = {{ skip: true }};\ntest('total', opts, () => {{\n  assert.equal(total(), 1);\n}});\n");
    let r = run("test/total.test.mjs", &before, &after);
    assert_eq!(rules(&r), ["disabled-test"], "{r:#?}");

    let mocha = |first: &str| format!("describe('c', function () {{\n  it('t', function () {{\n{first}    expect(total()).to.equal(1);\n  }});\n}});\n");
    let r = run("test/cart.spec.js", &mocha(""), &mocha("    const self = this;\n    self.skip();\n"));
    assert_eq!(rules(&r), ["disabled-test"], "{r:#?}");
}

#[test]
fn many_double_stars_match_quickly() {
    let pattern = format!("{}x", "**/".repeat(12));
    let path = format!("{}y", "a/".repeat(60));
    let start = std::time::Instant::now();
    assert!(!glob_match(&pattern, &path));
    assert!(glob_match(&pattern, &format!("{}x", "a/".repeat(60))));
    assert!(start.elapsed().as_secs() < 2, "{:?}", start.elapsed());
}

#[test]
fn bidi_marks_in_a_test_name_are_shown_escaped() {
    let t = |name: &str| format!("it('{name}', () => {{\n  expect(a).toBe(1);\n}});\n");
    let r = run("src/a.test.js", &t("x\u{202e}gnp"), "\n");
    for out in [report::text(&r, "base"), report::github(&r, "base"), report::markdown(&r, "base"), report::sarif(&r)] {
        assert!(!out.contains('\u{202e}'), "{out}");
    }
}

const TEST_FILE: &str = "def test_a():\n    assert f() == 1\n";

/// A repository whose base commit holds a broken `.greenwash.toml`.
fn broken_base() -> TempRepo {
    let r = TempRepo::new();
    r.write("tests/test_a.py", TEST_FILE);
    r.write(".greenwash.toml", "ignores = []\n");
    r.commit("broken config");
    r
}

#[test]
fn the_change_that_fixes_a_broken_config_passes() {
    let r = broken_base();
    r.write(".greenwash.toml", "ignore = []\n");
    let o = r.run(&["check"], None);
    assert_eq!(code(&o), 0, "{}{}", stdout(&o), stderr(&o));
    assert!(stderr(&o).contains("every test file was checked"), "{}", stderr(&o));
    // The fix hides nothing: a weakening in the same change is still found.
    r.write("tests/test_a.py", "def test_a():\n    assert f()\n");
    assert_eq!(code(&r.run(&["check"], None)), 1);
}

#[test]
fn the_change_that_breaks_the_config_fails() {
    let r = TempRepo::new();
    r.write("tests/test_a.py", TEST_FILE);
    r.write(".greenwash.toml", "ignore = []\n");
    r.commit("good config");
    r.write(".greenwash.toml", "ignores = []\n");
    let o = r.run(&["check"], None);
    assert_eq!(code(&o), 2, "{}{}", stdout(&o), stderr(&o));
    assert!(stderr(&o).contains("breaks .greenwash.toml"), "{}", stderr(&o));
}

#[test]
fn gemini_init_reads_a_commented_settings_file() {
    let r = TempRepo::new();
    r.write("a.txt", "a\n");
    r.commit("a");
    r.write(".gemini/settings.json", "{\n  // mine\n  \"theme\": \"a//b\" /* keep the string */\n}\n");
    let o = r.run(&["init", "--agent", "gemini"], None);
    assert_eq!(code(&o), 0, "{}{}", stdout(&o), stderr(&o));
    let text = std::fs::read_to_string(r.root.join(".gemini/settings.json")).unwrap();
    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["theme"], "a//b", "{text}");
    assert!(v["hooks"].is_object(), "{text}");
}
