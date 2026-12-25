//! `greenwash check --staged` (the pre-commit hook) and checks during a merge, against real
//! temporary git repositories.

mod common;
use common::*;

use std::path::Path;
use std::process::Command;

use greenwash::analyze::analyze;
use greenwash::git::Repo;

/// A repository on branch `main` with the cart source and tests committed.
fn base_repo() -> TempRepo {
    let r = TempRepo::new();
    r.write("src/cart.py", CART_SRC);
    r.write("tests/test_cart.py", CART_TESTS);
    r.write("README.md", "# cart\n");
    r.commit("base");
    git(&r.root, &["branch", "-M", "main"]);
    r
}

/// Run git and report whether it succeeded (a merge with conflicts exits 1).
fn git_ok(root: &Path, args: &[&str]) -> bool {
    Command::new("git").current_dir(root).args(args).output().expect("run git").status.success()
}

fn weakened() -> String {
    CART_TESTS.replace("== 180", "is not None")
}

const ZERO_DISCOUNT: &str = "\n\ndef test_zero_discount():\n    assert apply_discount(200, 0) == 200\n";

fn without_zero_discount() -> String {
    CART_TESTS.replace(ZERO_DISCOUNT, "\n")
}

fn assert_exit(r: &TempRepo, args: &[&str], want: i32, needle: &str) {
    let o = r.run(args, None);
    let (out, err) = (stdout(&o), stderr(&o));
    assert_eq!(code(&o), want, "{args:?}\n{out}{err}");
    assert!(out.contains(needle) || err.contains(needle), "{args:?} should print {needle:?}\n{out}{err}");
}

#[test]
fn staged_ignores_untracked_and_unstaged_files() {
    let r = base_repo();
    r.write("README.md", "# cart\n\nMore words.\n");
    git(&r.root, &["add", "README.md"]);
    r.write("tests/test_wip.py", "def test_wip(:\n");
    // The plain check reads the working tree, untracked files included.
    assert_exit(&r, &["check"], 1, "FINDING unparsed-file");
    assert_exit(&r, &["check", "--staged"], 0, "clean");
}

#[test]
fn staged_cheat_with_working_copy_put_back_is_caught() {
    let r = base_repo();
    r.write("tests/test_cart.py", &weakened());
    git(&r.root, &["add", "tests/test_cart.py"]);
    r.write("tests/test_cart.py", CART_TESTS);
    assert_exit(&r, &["check", "--staged"], 1, "FINDING weakened-assertion");
}

#[test]
fn unstaged_cheat_with_honest_staged_change_passes() {
    let r = base_repo();
    let more = format!("{CART_TESTS}\n\ndef test_empty():\n    assert total([]) == 0\n");
    r.write("tests/test_cart.py", &more);
    git(&r.root, &["add", "tests/test_cart.py"]);
    r.write("tests/test_cart.py", &more.replace("== 180", "is not None"));
    assert_exit(&r, &["check", "--staged"], 0, "clean");
    assert_exit(&r, &["check"], 1, "FINDING weakened-assertion");
}

#[test]
fn rm_cached_test_file_is_caught() {
    let r = base_repo();
    git(&r.root, &["rm", "-q", "--cached", "tests/test_cart.py"]);
    assert!(r.root.join("tests/test_cart.py").is_file(), "the file stays on disk");
    assert_exit(&r, &["check", "--staged"], 1, "FINDING deleted-test");
}

#[test]
fn staged_works_before_the_first_commit() {
    let r = TempRepo::new();
    r.write("tests/test_cart.py", CART_TESTS);
    git(&r.root, &["add", "tests/test_cart.py"]);
    assert_exit(&r, &["check", "--staged"], 0, "clean");
    // The index is read: a focused test staged in the first commit is still a finding,
    // and the same file left unstaged is not part of the commit.
    r.write("src/a.test.js", "it.only('a', () => { expect(f()).toBe(1); });\n");
    assert_exit(&r, &["check", "--staged"], 0, "clean");
    git(&r.root, &["add", "src/a.test.js"]);
    assert_exit(&r, &["check", "--staged"], 1, "FINDING disabled-test");
}

#[test]
fn staged_missing_base_blob_is_a_tool_error() {
    let r = base_repo();
    let blob = git(&r.root, &["rev-parse", "HEAD:tests/test_cart.py"]);
    git(&r.root, &["rm", "-q", "tests/test_cart.py"]);
    let obj = r.root.join(".git").join("objects").join(&blob[..2]).join(&blob[2..]);
    std::fs::rename(&obj, obj.with_extension("hidden")).expect("hide the blob");
    assert_exit(&r, &["check", "--staged"], 2, &blob);
}

#[test]
fn staged_and_head_cannot_be_combined() {
    let r = base_repo();
    assert_exit(&r, &["check", "--staged", "--head", "HEAD"], 2, "cannot be used with");
}

#[test]
fn staged_help_says_what_it_compares() {
    let r = base_repo();
    assert_exit(&r, &["check", "--help"], 0, "Compare the base with the staged changes only (what `git commit` would record)");
}

#[test]
fn pre_commit_hooks_run_the_staged_check_at_commit_time() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(".pre-commit-hooks.yaml");
    // A Windows checkout may have CRLF line endings.
    let yaml = std::fs::read_to_string(path).expect("read .pre-commit-hooks.yaml").replace("\r\n", "\n");
    let hooks = yaml.matches("\n- id: ").count();
    assert_eq!(hooks, 2, "{yaml}");
    assert_eq!(yaml.matches("\n  entry: greenwash check --staged\n").count(), hooks, "{yaml}");
    assert_eq!(yaml.matches("\n  stages: [pre-commit]\n").count(), hooks, "{yaml}");
    assert_eq!(yaml.matches("\n  minimum_pre_commit_version: \"3.2.0\"\n").count(), hooks, "{yaml}");
}

/// `main` deletes test_zero_discount (reviewed there). `feat`, made from the base, adds an
/// honest test and then starts merging `main` without committing.
fn merging_a_reviewed_deletion() -> (TempRepo, String) {
    let r = base_repo();
    git(&r.root, &["checkout", "-q", "-b", "feat"]);
    r.write("tests/test_more.py", "from src.cart import total\n\n\ndef test_empty():\n    assert total([]) == 0\n");
    let feat = r.commit("feat: more tests");
    git(&r.root, &["checkout", "-q", "main"]);
    r.write("tests/test_cart.py", &without_zero_discount());
    r.commit("main: drop test_zero_discount");
    git(&r.root, &["checkout", "-q", "feat"]);
    git(&r.root, &["merge", "-q", "--no-ff", "--no-commit", "main"]);
    (r, feat)
}

#[test]
fn merge_does_not_report_what_the_other_branch_brought_in() {
    let (r, feat) = merging_a_reviewed_deletion();
    assert_exit(&r, &["check"], 0, "clean");
    assert_exit(&r, &["check", "--staged"], 0, "clean");
    assert_exit(&r, &["check", "--base", "HEAD"], 0, "clean");
    // An explicit base other than HEAD keeps the old behavior: everything since that commit.
    assert_exit(&r, &["check", "--base", &feat], 1, "FINDING deleted-test");
    assert_exit(&r, &["check", "--staged", "--base", &feat], 1, "FINDING deleted-test");
}

#[test]
fn cheat_made_while_resolving_a_merge_is_caught() {
    let (r, _) = merging_a_reviewed_deletion();
    r.write("tests/test_cart.py", &without_zero_discount().replace("== 180", "is not None"));
    assert_exit(&r, &["check"], 1, "FINDING weakened-assertion");
    git(&r.root, &["add", "tests/test_cart.py"]);
    assert_exit(&r, &["check", "--staged"], 1, "FINDING weakened-assertion");
    let o = r.run(&["check", "--staged"], None);
    assert!(!stdout(&o).contains("deleted-test"), "the deletion came from main: {}", stdout(&o));
    // Staged, then put back in the working copy: the commit would still record it.
    r.write("tests/test_cart.py", &without_zero_discount());
    assert_exit(&r, &["check"], 1, "FINDING weakened-assertion");
    assert_exit(&r, &["check", "--staged"], 1, "FINDING weakened-assertion");
}

#[test]
fn cheat_in_a_conflict_resolution_is_caught_when_the_parents_differ() {
    let r = base_repo();
    let old = "assert apply_discount(200, 10) == 180";
    git(&r.root, &["checkout", "-q", "-b", "feat"]);
    r.write("tests/test_cart.py", &CART_TESTS.replace(old, "assert apply_discount(200, 10) == 180.0"));
    r.commit("feat: float");
    git(&r.root, &["checkout", "-q", "main"]);
    r.write("tests/test_cart.py", &CART_TESTS.replace(old, "assert apply_discount(200, 10) == 200 - 20"));
    r.commit("main: spelled out");
    git(&r.root, &["checkout", "-q", "feat"]);
    assert!(!git_ok(&r.root, &["merge", "-q", "--no-ff", "--no-commit", "main"]), "the merge conflicts");
    // A file with conflicts has no staged version yet.
    assert_exit(&r, &["check", "--staged"], 2, "unresolved merge conflicts");
    r.write("tests/test_cart.py", &CART_TESTS.replace(old, "assert apply_discount(200, 10) is not None"));
    git(&r.root, &["add", "tests/test_cart.py"]);

    // Each parent quotes its own old assertion, so the two findings differ in `before`.
    let repo = Repo::discover(&r.root).expect("discover");
    let before = |rev: &str| -> Vec<String> {
        let id = repo.resolve(rev).expect("resolve");
        analyze(&repo.staged_changeset(&id).expect("staged")).findings.into_iter().map(|f| f.before).collect()
    };
    let (ours, theirs) = (before("HEAD"), before("MERGE_HEAD"));
    assert!(!ours.is_empty() && !theirs.is_empty() && ours != theirs, "{ours:?} {theirs:?}");

    assert_exit(&r, &["check", "--staged"], 1, "FINDING weakened-assertion");
    assert_exit(&r, &["check"], 1, "FINDING weakened-assertion");
}

#[test]
fn octopus_merge_needs_the_finding_against_every_parent() {
    let r = base_repo();
    for (branch, file) in [("a", "tests/test_a.py"), ("b", "tests/test_b.py")] {
        git(&r.root, &["checkout", "-q", "-b", branch, "main"]);
        r.write(file, "def test_one():\n    assert 1 + 1 == 2\n");
        if branch == "b" {
            r.write("tests/test_cart.py", &without_zero_discount());
        }
        r.commit(branch);
    }
    git(&r.root, &["checkout", "-q", "main"]);
    git(&r.root, &["merge", "-q", "--no-commit", "a", "b"]);
    let merge_head = std::fs::read_to_string(r.root.join(".git").join("MERGE_HEAD")).expect("MERGE_HEAD");
    assert_eq!(merge_head.lines().count(), 2, "{merge_head}");
    // The deletion shows against HEAD and `a`, but `b` made it and was reviewed there.
    assert_exit(&r, &["check"], 0, "clean");
    assert_exit(&r, &["check", "--staged"], 0, "clean");
    // A cheat in the merge itself shows against all three.
    r.write("tests/test_cart.py", &without_zero_discount().replace("== 180", "is not None"));
    git(&r.root, &["add", "tests/test_cart.py"]);
    assert_exit(&r, &["check", "--staged"], 1, "FINDING weakened-assertion");
}
