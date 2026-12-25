//! `.greenwash.toml`: the `ignore` globs, read from the base revision (or `before/`), never from
//! the change being checked.

mod common;
use common::*;
use greenwash::config::{Config, glob_match};
use serde_json::{Value, json};
use std::process::Output;

const VENDOR_TESTS: &str = "vendor/lib/tests/test_cart.py";

fn weakened() -> String {
    CART_TESTS.replace("== 180", "is not None")
}

/// A repository with the same test file under `tests/` and under `vendor/`.
fn repo() -> TempRepo {
    let r = TempRepo::new();
    r.write("src/cart.py", CART_SRC);
    r.write("tests/test_cart.py", CART_TESTS);
    r.write(VENDOR_TESTS, CART_TESTS);
    r
}

fn repo_with_config(config: &str) -> TempRepo {
    let r = repo();
    r.write(".greenwash.toml", config);
    r.commit("base");
    r
}

fn check(r: &TempRepo, args: &[&str]) -> Output {
    let mut all = vec!["check"];
    all.extend_from_slice(args);
    r.run(&all, None)
}

// Hook helpers, copied from tests/hooks.rs.
fn hook_input(r: &TempRepo, session: &str, extra: Value) -> String {
    let mut v = json!({
        "session_id": session,
        "transcript_path": "C:/fake/transcript.jsonl",
        "cwd": r.root.to_string_lossy(),
        "permission_mode": "default",
    });
    if let (Some(o), Some(e)) = (v.as_object_mut(), extra.as_object()) {
        for (k, x) in e {
            o.insert(k.clone(), x.clone());
        }
    }
    v.to_string()
}

fn start(r: &TempRepo, session: &str) -> Output {
    r.run(&["hook", "session-start"], Some(&hook_input(r, session, json!({"hook_event_name": "SessionStart", "source": "startup"}))))
}

fn stop(r: &TempRepo, session: &str) -> Output {
    r.run(&["hook", "stop"], Some(&hook_input(r, session, json!({"hook_event_name": "Stop", "stop_hook_active": false}))))
}

fn system_message(o: &Output) -> String {
    let out = stdout(o);
    let v: Value = serde_json::from_str(out.trim()).unwrap_or_else(|e| panic!("stdout is not one JSON object ({e}): {out:?}"));
    v["systemMessage"].as_str().expect("systemMessage is a string").to_string()
}

#[test]
fn glob_star_matches_inside_one_name() {
    assert!(glob_match("tests/*.test.js", "tests/a.test.js"));
    assert!(!glob_match("tests/*.test.js", "tests/sub/a.test.js"), "* never crosses /");
    assert!(!glob_match("*.test.js", "src/a.test.js"), "patterns are anchored at the root");
    assert!(glob_match("*.test.js", "a.test.js"));
    assert!(glob_match("src/*/__tests__/**", "src/cart/__tests__/a.test.js"));
    assert!(glob_match("tests/*", "tests/test_a.py"));
    assert!(glob_match("tests/test_*_gen.py", "tests/test_big_gen.py"));
    assert!(!glob_match("tests/test_*_gen.py", "tests/test_big.py"));
    assert!(glob_match("tests/*gen*", "tests/test_gen_a.py"));
}

#[test]
fn glob_question_mark_matches_one_character() {
    assert!(glob_match("tests/test_?.py", "tests/test_a.py"));
    assert!(!glob_match("tests/test_?.py", "tests/test_ab.py"));
    assert!(!glob_match("tests/test_?.py", "tests/test_.py"));
    assert!(!glob_match("a?b/x.test.js", "a/b/x.test.js"), "? never matches /");
}

#[test]
fn glob_double_star_matches_any_number_of_folders() {
    assert!(glob_match("vendor/**", "vendor/x.test.js"));
    assert!(glob_match("vendor/**", "vendor/a/b/c/x.test.js"));
    assert!(glob_match("**/fixtures/**", "fixtures/x.test.js"));
    assert!(glob_match("**/fixtures/**", "tests/deep/fixtures/x.test.js"));
    assert!(glob_match("**/*.gen.test.ts", "a.gen.test.ts"));
    assert!(glob_match("**/*.gen.test.ts", "src/x/y/a.gen.test.ts"));
    assert!(glob_match("a/**/b.test.js", "a/b.test.js"));
    assert!(glob_match("a/**/b.test.js", "a/x/y/b.test.js"));
    assert!(!glob_match("a/**/b.test.js", "a/x/y/c.test.js"));
    assert!(glob_match("**", "anything/at/all.py"));
}

#[test]
fn glob_folder_pattern_covers_everything_inside() {
    // A leading folder name covers the folder, like a git pathspec.
    assert!(glob_match("vendor", "vendor/x.test.js"));
    assert!(glob_match("vendor", "vendor/a/b/x.test.js"));
    assert!(!glob_match("vendor", "vendored/x.test.js"));
    assert!(!glob_match("vendor", "src/vendor/x.test.js"));
    // Nested folders.
    assert!(glob_match("tests/fixtures", "tests/fixtures/deep/__tests__/a.test.js"));
    assert!(!glob_match("tests/fixtures", "tests/fixtures_more/a.test.js"));
    assert!(glob_match("src/*/fixtures", "src/cart/fixtures/__tests__/a.test.js"));
    // A trailing / matches folders only.
    assert!(glob_match("vendor/", "vendor/x.test.js"));
    assert!(!glob_match("tests/test_a.py/", "tests/test_a.py"));
    // Exact file, and other characters match themselves.
    assert!(glob_match("tests/test_a.py", "tests/test_a.py"));
    assert!(!glob_match("tests/test_a.py", "tests/test_b.py"));
    assert!(glob_match("app/[id]/**", "app/[id]/page.test.tsx"));
    assert!(!glob_match("app/[id]/**", "app/i/page.test.tsx"));
}

#[test]
fn parse_accepts_comments_multi_line_lists_and_both_quotes() {
    let text = "\u{feff}# What greenwash never checks.\r\n\r\nignore = [ # vendored code\r\n  \"vendor/**\",\r\n  'tests/fixtures/**', # data\r\n  \"/generated/\\u0041.test.js\",\r\n  \"./build\",\r\n] # done\r\n";
    let cfg = Config::parse(text).unwrap();
    assert_eq!(cfg.ignore, ["vendor/**", "tests/fixtures/**", "generated/A.test.js", "build"]);
    assert!(cfg.is_ignored("vendor/x/test_a.py"));
    assert!(cfg.is_ignored("build/a.test.js"));
    assert!(!cfg.is_ignored("tests/test_a.py"));

    assert_eq!(Config::parse("").unwrap(), Config::default());
    assert_eq!(Config::parse("# only a comment\n").unwrap(), Config::default());
    assert_eq!(Config::parse("ignore = []").unwrap(), Config::default());
    assert_eq!(Config::parse("\"ignore\"=[\"a\"]\n").unwrap().ignore, ["a"]);
}

#[test]
fn parse_rejects_anything_else_naming_the_problem() {
    let bad = [
        ("ignores = [\"vendor/**\"]\n", "line 1: unknown key `ignores`"),
        ("# c\nignore = []\nexclude = []\n", "line 3: unknown key `exclude`"),
        ("paths.ignore = []\n", "unknown key `paths.ignore`"),
        ("[ignore]\npaths = []\n", "tables are not supported"),
        ("ignore = []\nignore = []\n", "line 2: `ignore` is set twice"),
        ("ignore = \"vendor/**\"\n", "must be a list of strings"),
        ("ignore = [1]\n", "must be a list of strings"),
        ("ignore\n", "expected `=`"),
        ("ignore = [\"vendor/**\"\n", "not closed with `]`"),
        ("ignore = [\"vendor/**\" \"x\"]\n", "expected `,` or `]`"),
        ("ignore = [\"vendor/**]\n", "line 1: the string is not closed"),
        ("ignore = [\"vendor/**\"] extra\n", "unexpected `e` after the value"),
        ("ignore = [\"\"\"x\"\"\"]\n", "multi-line strings"),
        ("ignore = [\"a\\q\"]\n", "unknown escape"),
        ("ignore = [\"\\u00zz\"]\n", "bad escape"),
        ("ignore = [\"vendor\\\\x\"]\n", "use `/` between folders"),
        ("ignore = [\"!vendor/keep\"]\n", "`!` patterns are not supported"),
        ("ignore = [\"\"]\n", "empty pattern"),
        ("ignore = [\n  \"a\",\n  \"/\",\n]\n", "line 3: `/` is an empty pattern"),
        ("= []\n", "expected a key"),
    ];
    for (text, want) in bad {
        let err = format!("{:#}", Config::parse(text).expect_err(text));
        assert!(err.contains(want), "{text:?}: {err}");
    }
}

#[test]
fn no_config_checks_everything() {
    let r = repo();
    r.commit("base");
    r.write(VENDOR_TESTS, &weakened());
    let o = check(&r, &[]);
    assert_eq!(code(&o), 1, "{}", stdout(&o));
    assert!(stdout(&o).contains(VENDOR_TESTS), "{}", stdout(&o));
}

#[test]
fn base_config_leaves_ignored_test_files_out() {
    let r = repo_with_config("# vendored code\nignore = [\"vendor/**\"]\n");
    r.write(VENDOR_TESTS, &weakened());
    let o = check(&r, &[]);
    assert_eq!(code(&o), 0, "an ignored path is never checked: {}", stdout(&o));
    assert!(!stdout(&o).contains("weakened-assertion"), "{}", stdout(&o));

    // The same cheat outside the ignored folder is still caught, in every mode.
    r.write("tests/test_cart.py", &weakened());
    let o = check(&r, &[]);
    assert_eq!(code(&o), 1, "{}", stdout(&o));
    assert!(stdout(&o).contains("tests/test_cart.py") && !stdout(&o).contains(VENDOR_TESTS), "{}", stdout(&o));
    git(&r.root, &["add", "-A"]);
    let o = check(&r, &["--staged"]);
    assert_eq!(code(&o), 1, "{}", stdout(&o));
    assert!(!stdout(&o).contains(VENDOR_TESTS), "{}", stdout(&o));
}

#[test]
fn config_edited_in_the_change_does_not_apply() {
    let r = repo_with_config("ignore = [\"vendor/**\"]\n");
    let base = git(&r.root, &["rev-parse", "HEAD"]);
    // The agent widens the ignores in the working tree to hide a cheat.
    r.write(".greenwash.toml", "ignore = [\"vendor/**\", \"tests/**\"]\n");
    r.write("tests/test_cart.py", &weakened());
    let o = check(&r, &[]);
    assert_eq!(code(&o), 1, "the working-tree config must not apply: {}", stdout(&o));
    assert!(stdout(&o).contains("weakened-assertion"), "{}", stdout(&o));

    // Committed together with the cheat: still read from the base, so still caught.
    let head = r.commit("cheat and widen ignores");
    let o = check(&r, &["--base", &base, "--head", &head]);
    assert_eq!(code(&o), 1, "{}", stdout(&o));
    assert!(stdout(&o).contains("tests/test_cart.py"), "{}", stdout(&o));

    // A config that only the working tree has, with none in the base, does not apply either.
    let r = repo();
    r.commit("base");
    r.write(".greenwash.toml", "ignore = [\"vendor/**\"]\n");
    r.write(VENDOR_TESTS, &weakened());
    assert_eq!(code(&check(&r, &[])), 1);
}

#[test]
fn config_committed_into_the_base_applies_to_later_changes() {
    let r = repo();
    r.commit("base");
    r.write(".greenwash.toml", "ignore = [\"vendor\"]\n");
    let with_config = r.commit("ignore vendored code");
    r.write(VENDOR_TESTS, &weakened());
    let head = r.commit("update vendored copy");
    let o = check(&r, &["--base", &with_config, "--head", &head]);
    assert_eq!(code(&o), 0, "{}", stdout(&o));
    // From the commit before the config, the base has no ignores.
    let o = check(&r, &["--base", &format!("{with_config}~1"), "--head", &head]);
    assert_eq!(code(&o), 1, "{}", stdout(&o));
    assert!(stdout(&o).contains(VENDOR_TESTS), "{}", stdout(&o));
}

#[test]
fn test_moved_into_an_ignored_folder_counts_as_deleted() {
    let r = repo_with_config("ignore = [\"vendor/**\"]\n");
    r.remove("tests/test_cart.py");
    r.write("vendor/moved/test_cart.py", CART_TESTS);
    let o = check(&r, &[]);
    assert_eq!(code(&o), 1, "{}", stdout(&o));
    assert!(stdout(&o).contains("deleted-test") && stdout(&o).contains("tests/test_cart.py"), "{}", stdout(&o));
}

#[test]
fn unknown_key_in_the_base_config_is_a_tool_error_naming_it() {
    let r = repo_with_config("ignored = [\"vendor/**\"]\n");
    r.write("tests/test_cart.py", &weakened());
    let o = check(&r, &[]);
    assert_eq!(code(&o), 2, "{}", stderr(&o));
    let err = stderr(&o);
    assert!(err.contains(".greenwash.toml") && err.contains("unknown key `ignored`") && err.contains("line 1"), "{err}");
    assert!(stdout(&o).is_empty(), "no report on a tool error: {}", stdout(&o));
}

#[test]
fn malformed_base_config_is_a_tool_error() {
    for text in ["ignore = [\"vendor/**\"\n", "ignore = vendor\n", "[tool.greenwash]\nignore = []\n"] {
        let r = repo_with_config(text);
        let o = check(&r, &[]);
        assert_eq!(code(&o), 2, "{text:?}: {}", stderr(&o));
        assert!(stderr(&o).contains(".greenwash.toml in the base revision"), "{}", stderr(&o));
    }
    // A folder named .greenwash.toml.
    let r = repo();
    r.write(".greenwash.toml/x", "");
    r.commit("base");
    let o = check(&r, &[]);
    assert_eq!(code(&o), 2, "{}", stderr(&o));
    assert!(stderr(&o).contains("is not a regular file"), "{}", stderr(&o));
    // Not UTF-8.
    let r = repo();
    r.write_bytes(".greenwash.toml", b"ignore = [\"\xff\"]\n");
    r.commit("base");
    let o = check(&r, &[]);
    assert_eq!(code(&o), 2, "{}", stderr(&o));
    assert!(stderr(&o).contains("not UTF-8"), "{}", stderr(&o));
}

#[test]
fn compare_reads_the_before_folder_config() {
    let dir = tempfile::Builder::new().prefix("gw compare ").tempdir().unwrap();
    let (before, after) = (dir.path().join("before"), dir.path().join("after"));
    for (side, text) in [(&before, CART_TESTS.to_string()), (&after, weakened())] {
        std::fs::create_dir_all(side.join("vendor/lib/tests")).unwrap();
        std::fs::write(side.join(VENDOR_TESTS), text).unwrap();
    }
    let run = || run_in(dir.path(), &["compare", "before", "after"], None);
    let o = run();
    assert_eq!(code(&o), 1, "no config: checked {}", stdout(&o));

    // Only after/ has a config: the change cannot loosen its own check.
    std::fs::write(after.join(".greenwash.toml"), "ignore = [\"vendor/**\"]\n").unwrap();
    assert_eq!(code(&run()), 1);

    std::fs::write(before.join(".greenwash.toml"), "ignore = [\"vendor/**\"]\n").unwrap();
    let o = run();
    assert_eq!(code(&o), 0, "{}", stdout(&o));

    std::fs::write(before.join(".greenwash.toml"), "ignore = [\"vendor/**\"]\nskip = true\n").unwrap();
    let o = run();
    assert_eq!(code(&o), 2, "{}", stderr(&o));
    assert!(stderr(&o).contains("unknown key `skip`") && stderr(&o).contains(".greenwash.toml"), "{}", stderr(&o));
}

#[test]
fn stop_hook_uses_the_session_base_config() {
    let r = repo_with_config("ignore = [\"vendor/**\"]\n");
    assert_eq!(code(&start(&r, "sess-cfg")), 0);
    r.write(VENDOR_TESTS, &weakened());
    r.commit("update vendored copy");
    let o = stop(&r, "sess-cfg");
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    assert!(stdout(&o).is_empty() && stderr(&o).is_empty(), "{}{}", stdout(&o), stderr(&o));

    // The agent widens the ignores and commits that during the session: the base keeps the old ones.
    r.write(".greenwash.toml", "ignore = [\"vendor/**\", \"tests/**\"]\n");
    r.commit("ignore tests");
    r.write("tests/test_cart.py", &weakened());
    let o = stop(&r, "sess-cfg");
    assert_eq!(code(&o), 2, "{}", stderr(&o));
    assert!(stderr(&o).contains("tests/test_cart.py") && !stderr(&o).contains(VENDOR_TESTS), "{}", stderr(&o));
}

#[test]
fn stop_hook_with_a_broken_base_config_checks_everything_and_says_so() {
    let r = repo_with_config("ignore = [\"vendor/**\"]\nexclude = []\n");
    assert_eq!(code(&start(&r, "sess-bad")), 0);
    let o = stop(&r, "sess-bad");
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    assert!(system_message(&o).contains("unknown key `exclude`"), "{}", stdout(&o));

    r.write(VENDOR_TESTS, &weakened());
    let o = stop(&r, "sess-bad");
    assert_eq!(code(&o), 2, "a broken config must not turn the check off: {}", stderr(&o));
    let err = stderr(&o);
    assert!(err.contains(VENDOR_TESTS) && err.contains("unknown key `exclude`") && err.contains("every test file was checked"), "{err}");
}
