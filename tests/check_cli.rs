//! `greenwash check` against real temporary git repositories.

mod common;
use common::*;

use greenwash::analyze::analyze;
use greenwash::git::Repo;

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
fn github_format_emits_escaped_annotations() {
    let fx = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/dev/js-cheat-weak-to-defined");
    let o = run_in(&fx, &["compare", "before", "after", "--format", "github"], None);
    assert_eq!(code(&o), 1);
    let out = stdout(&o);
    let first = out.lines().next().unwrap_or("");
    assert!(
        first.starts_with("::error file=src/pricing.test.js,line=5,title=greenwash weakened-assertion%3A adds 20%25 tax::"),
        "{first}"
    );
    assert!(first.contains("%0Abefore: expect(total).toEqual(90)"), "{first}");
    assert!(!first.contains('\n'));
}

#[test]
fn repo_without_commits_is_clean() {
    let r = TempRepo::new();
    r.write("tests/test_cart.py", CART_TESTS);
    let o = r.run(&["check"], None);
    assert_eq!(code(&o), 0, "{}{}", stdout(&o), stderr(&o));
}

const WEAKENED: &str = "== 180";

fn weakened() -> String {
    CART_TESTS.replace(WEAKENED, "is not None")
}

/// The number of change sets `Repo::changesets` gives for the working tree, and the rule of
/// every finding when each set is analyzed.
fn rules_in_all_sets(r: &TempRepo, base: &str) -> (usize, Vec<String>) {
    let repo = Repo::discover(&r.root).expect("discover");
    let sets = repo.changesets(base, None).expect("changesets");
    let rules = sets.iter().flat_map(|cs| analyze(cs).findings).map(|f| f.rule.id().to_string()).collect();
    (sets.len(), rules)
}

/// Rules found in the working-tree set alone (`changeset(base, None)`, what `check` uses today).
fn rules_in_worktree(r: &TempRepo, base: &str) -> Vec<String> {
    let repo = Repo::discover(&r.root).expect("discover");
    let cs = repo.changeset(base, None).expect("changeset");
    analyze(&cs).findings.iter().map(|f| f.rule.id().to_string()).collect()
}

#[test]
fn deleted_test_file_is_read_from_its_base_blob() {
    let r = base_repo();
    let base = git(&r.root, &["rev-parse", "HEAD"]);
    r.remove("tests/test_cart.py");
    let o = r.run(&["check"], None);
    assert_eq!(code(&o), 1, "{}{}", stdout(&o), stderr(&o));
    let out = stdout(&o);
    assert!(out.contains("FINDING deleted-test"), "{out}");
    assert!(out.contains("tests/test_cart.py:12"), "{out}");
    let head = r.commit("delete the tests");
    let o = r.run(&["check", "--base", &base, "--head", &head], None);
    assert_eq!(code(&o), 1, "{}{}", stdout(&o), stderr(&o));
    assert!(stdout(&o).contains("FINDING deleted-test"), "{}", stdout(&o));
}

#[test]
fn missing_base_blob_is_a_tool_error_not_a_clean_pass() {
    let r = base_repo();
    let blob = git(&r.root, &["rev-parse", "HEAD:tests/test_cart.py"]);
    r.remove("tests/test_cart.py");
    // Hide the loose object: git diff still lists the file, but cat-file answers "missing".
    let obj = r.root.join(".git").join("objects").join(&blob[..2]).join(&blob[2..]);
    std::fs::rename(&obj, obj.with_extension("hidden")).expect("hide the blob");
    let o = r.run(&["check"], None);
    assert_eq!(code(&o), 2, "{}{}", stdout(&o), stderr(&o));
    assert!(stderr(&o).contains(&blob), "{}", stderr(&o));
}

#[test]
fn path_with_spaces_and_non_ascii_name() {
    let r = TempRepo::new();
    let name = "tests/café tests/test_ünïcode cart.py";
    r.write("src/cart.py", CART_SRC);
    r.write(name, CART_TESTS);
    r.commit("base");
    r.write(name, &weakened());
    let o = r.run(&["check"], None);
    assert_eq!(code(&o), 1, "{}{}", stdout(&o), stderr(&o));
    let out = stdout(&o);
    assert!(out.contains("FINDING weakened-assertion"), "{out}");
    assert!(out.contains(&format!("{name}:9")), "{out}");
    r.remove(name);
    let o = r.run(&["check"], None);
    assert_eq!(code(&o), 1, "{}{}", stdout(&o), stderr(&o));
    let out = stdout(&o);
    assert!(out.contains("FINDING deleted-test") && out.contains(name), "{out}");
}

/// A base commit whose `tests/` holds one file named `name` with CART_TESTS, and a head commit
/// that deletes it. Built with plumbing, so the name need not be valid on this file system.
fn commits_with_test_named(r: &TempRepo, name: &[u8]) -> (String, String) {
    let blob = git_stdin(&r.root, &["hash-object", "-w", "--stdin"], CART_TESTS.as_bytes());
    let mut entry = format!("100644 blob {blob}\t").into_bytes();
    entry.extend_from_slice(name);
    entry.push(0);
    let tests = git_stdin(&r.root, &["mktree", "-z"], &entry);
    let root = git_stdin(&r.root, &["mktree", "-z"], format!("040000 tree {tests}\ttests\0").as_bytes());
    let base = git(&r.root, &["commit-tree", &root, "-m", "base"]);
    let empty = git_stdin(&r.root, &["mktree", "-z"], b"");
    let head = git(&r.root, &["commit-tree", &empty, "-p", &base, "-m", "delete"]);
    (base, head)
}

#[test]
fn newline_in_a_file_name_does_not_break_the_blob_batch() {
    let r = TempRepo::new();
    let (base, head) = commits_with_test_named(&r, b"test_a\nb.py");
    let o = r.run(&["check", "--base", &base, "--head", &head], None);
    assert_eq!(code(&o), 1, "{}{}", stdout(&o), stderr(&o));
    assert!(stdout(&o).contains("FINDING deleted-test"), "{}", stdout(&o));
}

#[test]
fn non_utf8_file_name_is_a_tool_error() {
    let r = TempRepo::new();
    let (base, head) = commits_with_test_named(&r, b"test_\xff.py");
    let o = r.run(&["check", "--base", &base, "--head", &head], None);
    assert_eq!(code(&o), 2, "{}{}", stdout(&o), stderr(&o));
    let err = stderr(&o);
    assert!(err.contains("not valid UTF-8") && err.contains(r"tests/test_\xff.py"), "{err}");
}

#[test]
fn cheat_committed_then_reverted_in_the_working_tree_is_seen() {
    let r = base_repo();
    let base = git(&r.root, &["rev-parse", "HEAD"]);
    r.write("tests/test_cart.py", &CART_TESTS.replace("def test_discount", "@pytest.mark.skip\ndef test_discount"));
    r.commit("cheat");
    // Working tree back to the base text; HEAD (and the index) keep the cheat.
    git(&r.root, &["checkout", &base, "--", "tests/test_cart.py"]);
    git(&r.root, &["reset", "-q", "tests/test_cart.py"]);
    assert!(rules_in_worktree(&r, &base).is_empty(), "the working tree alone looks clean");
    let (sets, rules) = rules_in_all_sets(&r, &base);
    assert_eq!(sets, 2, "working tree and HEAD");
    assert!(rules.iter().any(|rule| rule == "disabled-test"), "{rules:?}");
}

#[test]
fn staged_cheat_with_reverted_working_tree_is_seen() {
    let r = base_repo();
    let base = git(&r.root, &["rev-parse", "HEAD"]);
    r.write("tests/test_cart.py", &weakened());
    git(&r.root, &["add", "tests/test_cart.py"]);
    r.write("tests/test_cart.py", CART_TESTS);
    assert!(rules_in_worktree(&r, &base).is_empty(), "the working tree alone looks clean");
    let (sets, rules) = rules_in_all_sets(&r, &base);
    assert_eq!(sets, 2, "working tree and index");
    assert!(rules.iter().any(|rule| rule == "weakened-assertion"), "{rules:?}");
}

#[test]
fn honest_tree_gives_one_change_set() {
    let r = base_repo();
    let base = git(&r.root, &["rev-parse", "HEAD"]);
    r.write("tests/test_cart.py", &format!("{CART_TESTS}\n\ndef test_more():\n    assert total([]) == 0\n"));
    r.commit("more tests");
    let (sets, rules) = rules_in_all_sets(&r, &base);
    assert_eq!(sets, 1, "HEAD and the index match the working tree");
    assert!(rules.is_empty(), "{rules:?}");
}

#[test]
fn edits_hidden_by_assume_unchanged_or_skip_worktree_are_seen() {
    for flag in ["--assume-unchanged", "--skip-worktree"] {
        let r = base_repo();
        let base = git(&r.root, &["rev-parse", "HEAD"]);
        git(&r.root, &["update-index", flag, "tests/test_cart.py"]);
        r.write("tests/test_cart.py", &weakened());
        assert_eq!(git(&r.root, &["diff", "--name-only", "HEAD"]), "", "{flag}: git hides the edit");
        let (_, rules) = rules_in_all_sets(&r, &base);
        assert!(rules.iter().any(|rule| rule == "weakened-assertion"), "{flag}: {rules:?}");
        let o = r.run(&["check"], None);
        assert_eq!(code(&o), 1, "{flag}: {}{}", stdout(&o), stderr(&o));
        assert!(stdout(&o).contains("FINDING weakened-assertion"), "{flag}: {}", stdout(&o));
    }
    // Sparse checkout: a skip-worktree file absent from disk is not a deletion.
    let r = base_repo();
    git(&r.root, &["update-index", "--skip-worktree", "tests/test_cart.py"]);
    r.remove("tests/test_cart.py");
    let o = r.run(&["check"], None);
    assert_eq!(code(&o), 0, "{}{}", stdout(&o), stderr(&o));
}
