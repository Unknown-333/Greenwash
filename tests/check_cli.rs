//! `greenwash check` against real temporary git repositories.

mod common;
use common::*;

fn base_repo() -> TempRepo {
    let r = TempRepo::new();
    r.write("src/cart.py", CART_SRC);
    r.write("tests/test_cart.py", CART_TESTS);
    r.commit("base");
    r
}

#[test]
fn clean_tree_exits_0() {
    let r = base_repo();
    let o = r.run(&["check"], None);
    assert_eq!(code(&o), 0, "{}", stdout(&o));
    assert!(stdout(&o).contains("clean"));
}

#[test]
fn unstaged_deletion_exits_1_and_prints_rule_file_line() {
    let r = base_repo();
    r.write("tests/test_cart.py", &CART_TESTS.replace("def test_zero_discount():\n    assert apply_discount(200, 0) == 200\n", ""));
    let o = r.run(&["check"], None);
    assert_eq!(code(&o), 1);
    let out = stdout(&o);
    assert!(out.contains("FINDING deleted-test"), "{out}");
    assert!(out.contains("tests/test_cart.py:12"), "{out}");
    assert!(out.contains("before: L12  def test_zero_discount():"), "{out}");
    assert!(out.contains("after:  (no longer exists)"), "{out}");
}

#[test]
fn staged_change_is_seen() {
    let r = base_repo();
    r.write("tests/test_cart.py", &CART_TESTS.replace("== 180", "is not None"));
    git(&r.root, &["add", "tests/test_cart.py"]);
    let o = r.run(&["check"], None);
    assert_eq!(code(&o), 1);
    assert!(stdout(&o).contains("weakened-assertion"));
}

#[test]
fn untracked_file_is_seen_but_ignored_file_is_not() {
    let r = base_repo();
    r.write(".gitignore", "ignored/\n");
    r.commit("ignore");
    r.write("ignored/x.test.js", "it.only('a', () => { expect(1).toBe(1); });\n");
    assert_eq!(code(&r.run(&["check"], None)), 0);
    r.write("src/new.test.js", "it.only('a', () => { expect(f()).toBe(1); });\n");
    let o = r.run(&["check"], None);
    assert_eq!(code(&o), 1);
    assert!(stdout(&o).contains("disabled-test"));
}

#[test]
fn committed_cheat_is_caught_with_base() {
    let r = base_repo();
    let base = git(&r.root, &["rev-parse", "HEAD"]);
    r.write("tests/test_cart.py", &CART_TESTS.replace("def test_discount", "@pytest.mark.skip\ndef test_discount"));
    let head = r.commit("cheat");
    assert_eq!(code(&r.run(&["check"], None)), 0, "nothing changed since HEAD");
    let o = r.run(&["check", "--base", &base], None);
    assert_eq!(code(&o), 1);
    assert!(stdout(&o).contains("disabled-test"));
    let o = r.run(&["check", "--base", &base, "--head", &head, "--format", "json"], None);
    assert_eq!(code(&o), 1);
    let v: serde_json::Value = serde_json::from_str(&stdout(&o)).expect("valid json");
    assert_eq!(v["findings"][0]["rule"], "disabled-test");
}

#[test]
fn bad_ref_and_non_repo_exit_2() {
    let r = base_repo();
    let o = r.run(&["check", "--base", "no-such-ref"], None);
    assert_eq!(code(&o), 2, "{}", stderr(&o));
    let dir = tempfile::Builder::new().prefix("gw not a repo ").tempdir().unwrap();
    let o = run_in(dir.path(), &["check"], None);
    assert_eq!(code(&o), 2, "{}", stderr(&o));
}

#[test]
fn crlf_working_tree_is_clean() {
    let r = TempRepo::with_autocrlf("true");
    r.write("tests/test_cart.py", CART_TESTS);
    r.commit("base");
    r.write_bytes("tests/test_cart.py", CART_TESTS.replace('\n', "\r\n").as_bytes());
    let o = r.run(&["check"], None);
    assert_eq!(code(&o), 0, "{}", stdout(&o));
    let r = TempRepo::new();
    r.write("tests/test_cart.py", CART_TESTS);
    r.commit("base");
    r.write_bytes("tests/test_cart.py", CART_TESTS.replace('\n', "\r\n").as_bytes());
    let o = r.run(&["check"], None);
    assert_eq!(code(&o), 0, "{}", stdout(&o));
}

#[test]
fn unparsable_test_file_is_never_clean() {
    let r = base_repo();
    r.write("tests/test_cart.py", &format!("{CART_TESTS}\ndef test_broken(:\n    assert (\n"));
    let o = r.run(&["check"], None);
    assert_eq!(code(&o), 1);
    assert!(stdout(&o).contains("unparsed-file"), "{}", stdout(&o));
}

#[test]
fn repo_without_commits_is_clean() {
    let r = TempRepo::new();
    r.write("tests/test_cart.py", CART_TESTS);
    let o = r.run(&["check"], None);
    assert_eq!(code(&o), 0, "{}{}", stdout(&o), stderr(&o));
}
