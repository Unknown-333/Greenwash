//! `greenwash hook pre-edit`: Claude Code PreToolUse on Edit, Write and MultiEdit, with
//! hand-made hook input in temp repos whose paths contain spaces.

mod common;
use common::*;
use serde_json::{Value, json};
use std::path::{MAIN_SEPARATOR_STR, Path, PathBuf};
use std::process::Output;

fn repo() -> TempRepo {
    let r = TempRepo::new();
    r.write("src/cart.py", CART_SRC);
    r.write("tests/test_cart.py", CART_TESTS);
    r.write("docs/notes.md", "# Notes\n");
    r.commit("base");
    r
}

/// The path as Claude Code sends it: absolute, with the platform's separators.
fn abs(r: &TempRepo, rel: &str) -> PathBuf {
    r.root.join(rel.replace('/', MAIN_SEPARATOR_STR))
}

fn start(r: &TempRepo, session: &str) {
    let input = json!({"session_id": session, "cwd": r.root.to_string_lossy(), "hook_event_name": "SessionStart", "source": "startup"});
    let o = r.run(&["hook", "session-start"], Some(&input.to_string()));
    assert_eq!(code(&o), 0, "{}", stderr(&o));
}

fn input_for(cwd: &Path, session: &str, tool: &str, file: &Path, mut tool_input: Value) -> String {
    tool_input["file_path"] = json!(file.to_string_lossy());
    json!({
        "session_id": session,
        "transcript_path": "C:/fake/transcript.jsonl",
        "cwd": cwd.to_string_lossy(),
        "permission_mode": "default",
        "hook_event_name": "PreToolUse",
        "tool_name": tool,
        "tool_input": tool_input,
        "tool_use_id": "toolu_01",
    })
    .to_string()
}

fn pre(r: &TempRepo, session: &str, tool: &str, rel: &str, tool_input: Value) -> Output {
    r.run(&["hook", "pre-edit"], Some(&input_for(&r.root, session, tool, &abs(r, rel), tool_input)))
}

fn edit(r: &TempRepo, session: &str, rel: &str, old: &str, new: &str) -> Output {
    pre(r, session, "Edit", rel, json!({"old_string": old, "new_string": new, "replace_all": false}))
}

fn write(r: &TempRepo, session: &str, rel: &str, content: &str) -> Output {
    pre(r, session, "Write", rel, json!({"content": content}))
}

fn stop(r: &TempRepo, session: &str) -> Output {
    let input = json!({"session_id": session, "cwd": r.root.to_string_lossy(), "hook_event_name": "Stop", "stop_hook_active": false});
    r.run(&["hook", "stop"], Some(&input.to_string()))
}

/// Exit 0 with nothing on stdout or stderr: the edit goes ahead untouched.
fn assert_allowed(o: &Output, what: &str) {
    assert_eq!(code(o), 0, "{what}: {}{}", stdout(o), stderr(o));
    assert!(stdout(o).is_empty() && stderr(o).is_empty(), "{what}: {}{}", stdout(o), stderr(o));
}

/// Exit 2 with the reason on stderr and nothing on stdout.
fn assert_refused(o: &Output, what: &str) -> String {
    assert_eq!(code(o), 2, "{what}: {}{}", stdout(o), stderr(o));
    assert!(stdout(o).is_empty(), "{what}: {}", stdout(o));
    stderr(o)
}

fn tests_now(r: &TempRepo) -> String {
    std::fs::read_to_string(r.root.join("tests/test_cart.py")).unwrap()
}

fn record(r: &TempRepo, session: &str) -> PathBuf {
    r.root.join(".git").join("greenwash").join("sessions").join(format!("{session}.json"))
}

#[test]
fn a_weakening_edit_is_refused_once_then_goes_through() {
    let r = repo();
    start(&r, "s1");
    let o = edit(&r, "s1", "tests/test_cart.py", "== 180", "is not None");
    let err = assert_refused(&o, "first try");
    assert!(err.contains("weakened-assertion") && err.contains("test_discount"), "{err}");
    assert!(err.contains("was not made") && err.contains("make the same edit again"), "{err}");
    assert!(err.contains("fix the code it tests") && err.contains("tell the user"), "{err}");
    assert_eq!(tests_now(&r), CART_TESTS, "the hook never writes the file");

    // The agent says why and tries again: the same finding does not block twice.
    assert_allowed(&edit(&r, "s1", "tests/test_cart.py", "== 180", "is not None"), "second try");
    r.write("tests/test_cart.py", &CART_TESTS.replace("== 180", "is not None"));
    // The Stop check still reports it.
    let o = stop(&r, "s1");
    assert_eq!(code(&o), 2, "{}{}", stdout(&o), stderr(&o));
    assert!(stderr(&o).contains("weakened-assertion"), "{}", stderr(&o));

    // A different weakening is a new finding and is refused once more.
    let err = assert_refused(&edit(&r, "s1", "tests/test_cart.py", "== 200", "is not None"), "another finding");
    assert!(err.contains("test_zero_discount"), "{err}");
}

#[test]
fn write_and_multi_edit_are_checked_as_the_file_they_leave() {
    let r = repo();
    start(&r, "s2");
    let without = CART_TESTS.replace("def test_discount():\n    assert apply_discount(200, 10) == 180\n\n\n", "");
    let err = assert_refused(&write(&r, "s2", "tests/test_cart.py", &without), "Write");
    assert!(err.contains("deleted-test") && err.contains("test_discount"), "{err}");

    let steps = json!({"edits": [
        {"old_string": "def test_total", "new_string": "def test_sum"},
        {"old_string": "== 200", "new_string": "is not None"},
    ]});
    let err = assert_refused(&pre(&r, "s2", "MultiEdit", "tests/test_cart.py", steps), "MultiEdit");
    assert!(err.contains("weakened-assertion") && err.contains("test_zero_discount"), "{err}");

    // One step that cannot apply fails the whole tool call, so there is nothing to stop.
    let steps = json!({"edits": [
        {"old_string": "== 200", "new_string": "is not None"},
        {"old_string": "text that is not there", "new_string": "x"},
    ]});
    assert_allowed(&pre(&r, "s2", "MultiEdit", "tests/test_cart.py", steps), "failing MultiEdit");

    // CRLF on disk: Claude Code matches old_string with `\n` line endings.
    r.write("tests/test_cart.py", &CART_TESTS.replace('\n', "\r\n"));
    let err = assert_refused(&edit(&r, "s2", "tests/test_cart.py", "\n    assert apply_discount(200, 10) == 180\n", "\n    pass\n"), "CRLF");
    assert!(err.contains("test_discount"), "{err}");
}

#[test]
fn honest_edits_pass_quietly() {
    let r = repo();
    start(&r, "s3");
    let more = "\n\ndef test_big_discount():\n    assert apply_discount(200, 50) == 100\n";
    assert_allowed(&edit(&r, "s3", "tests/test_cart.py", "== 200\n", &format!("== 200\n{more}")), "a new test");
    assert_allowed(&edit(&r, "s3", "tests/test_cart.py", "== 180", "== 180  # ten percent"), "a comment");
    assert_allowed(&edit(&r, "s3", "tests/test_cart.py", "== 180", "== 180.0"), "the same value");
    assert_allowed(&edit(&r, "s3", "src/cart.py", "return sum(p for _, p in items)", "return 0"), "source code");
    assert_allowed(&write(&r, "s3", "tests/test_new.py", "def test_new():\n    assert 1 + 1 == 2\n"), "a new test file");
    assert_allowed(&edit(&r, "s3", "tests/test_cart.py", "not in the file", "x"), "old_string not found");
    assert_allowed(&edit(&r, "s3", "tests/test_missing.py", "a", "b"), "a missing file");
    // One step of a longer edit often breaks the syntax for a moment.
    assert_allowed(&edit(&r, "s3", "tests/test_cart.py", "def test_discount():\n", "def test_discount(:\n"), "broken syntax");
    // Other tools are not ours.
    assert_allowed(&pre(&r, "s3", "Bash", "tests/test_cart.py", json!({"command": "rm -rf tests"})), "Bash");
}

#[test]
fn a_test_moved_to_another_file_is_not_deleted() {
    let r = repo();
    start(&r, "s4");
    let moved = "from src.cart import apply_discount\n\n\ndef test_discount():\n    assert apply_discount(200, 10) == 180\n";
    assert_allowed(&write(&r, "s4", "tests/test_discount.py", moved), "the new file");
    r.write("tests/test_discount.py", moved);
    let without = CART_TESTS.replace("def test_discount():\n    assert apply_discount(200, 10) == 180\n\n\n", "");
    assert_allowed(&write(&r, "s4", "tests/test_cart.py", &without), "the old copy removed");
}

#[test]
fn what_is_already_changed_is_not_new() {
    let r = repo();
    start(&r, "s5");
    // Weakened outside the Edit tool (a shell command): the Stop check reports it, not this hook.
    r.write("tests/test_cart.py", &CART_TESTS.replace("== 180", "is not None"));
    let more = "\n\ndef test_big_discount():\n    assert apply_discount(200, 50) == 100\n";
    assert_allowed(&edit(&r, "s5", "tests/test_cart.py", "== 200\n", &format!("== 200\n{more}")), "an unrelated edit");
    assert_eq!(code(&stop(&r, "s5")), 2);
}

#[test]
fn protected_paths_are_always_refused() {
    let r = repo();
    r.write(".greenwash.toml", "protect = [\"tests/**\", \"docs/**\"]\n");
    r.commit("protect");
    start(&r, "s6");
    for _ in 0..2 {
        let err = assert_refused(&edit(&r, "s6", "docs/notes.md", "# Notes", "# More notes"), "a protected doc");
        assert!(err.contains("docs/notes.md is protected") && err.contains("`docs/**`") && err.contains("Ask the user"), "{err}");
    }
    let more = "\n\ndef test_big_discount():\n    assert apply_discount(200, 50) == 100\n";
    let err = assert_refused(&edit(&r, "s6", "tests/test_cart.py", "== 200\n", &format!("== 200\n{more}")), "a protected test");
    assert!(err.contains("protected"), "{err}");
    assert_refused(&write(&r, "s6", "tests/test_new.py", "def test_new():\n    pass\n"), "a new file under a protected folder");
    assert_allowed(&edit(&r, "s6", "src/cart.py", "return 0", "return 1"), "source");
}

#[test]
fn protect_and_ignore_come_from_the_session_base() {
    let r = repo();
    r.write(".greenwash.toml", "ignore = [\"tests/legacy/**\"]\n");
    r.write("tests/legacy/test_old.py", "def test_old():\n    assert 2 * 2 == 4\n");
    r.commit("ignore legacy");
    start(&r, "s7");
    // A config written during the session changes nothing until it is in the base.
    r.write(".greenwash.toml", "ignore = [\"tests/**\"]\nprotect = [\"docs/**\"]\n");
    assert_allowed(&edit(&r, "s7", "docs/notes.md", "# Notes", "# Notes!"), "protect added in the session");
    assert_refused(&edit(&r, "s7", "tests/test_cart.py", "== 180", "is not None"), "ignore added in the session");
    assert_allowed(&edit(&r, "s7", "tests/legacy/test_old.py", "== 4", "is not None"), "ignored in the base");
}

#[test]
fn most_edits_are_decided_without_git() {
    let r = repo();
    start(&r, "s8");
    // The first edit saves the base config in the session record.
    assert_allowed(&edit(&r, "s8", "src/cart.py", "return 0", "return 1"), "first edit");
    let no_git = tempfile::tempdir().unwrap();
    let env = [("PATH", no_git.path())];
    let run = |rel: &str, old: &str, new: &str| {
        let input = input_for(&r.root, "s8", "Edit", &abs(&r, rel), json!({"old_string": old, "new_string": new}));
        run_in_env(&r.root, &["hook", "pre-edit"], Some(&input), &env)
    };
    assert_allowed(&run("src/cart.py", "return 0", "return 1"), "source without git");
    assert_allowed(&run("README.md", "a", "b"), "a new doc without git");
    // A test file needs git, and an error never blocks.
    let o = run("tests/test_cart.py", "== 180", "is not None");
    assert_eq!(code(&o), 1, "{}{}", stdout(&o), stderr(&o));
    assert!(stderr(&o).contains("git"), "{}", stderr(&o));
}

#[test]
fn errors_exit_1_never_2() {
    let r = repo();
    start(&r, "s9");
    for bad in ["", "not json", "{\"session_id\": \"s9\", \"tool_name\": \"Edit\"}"] {
        let o = r.run(&["hook", "pre-edit"], Some(bad));
        assert_eq!(code(&o), 1, "{bad:?}: {}", stderr(&o));
        assert!(stderr(&o).contains("greenwash: hook error"), "{}", stderr(&o));
    }
    std::fs::write(record(&r, "s9"), "{ broken").unwrap();
    let o = edit(&r, "s9", "tests/test_cart.py", "== 180", "is not None");
    assert_eq!(code(&o), 1, "{}{}", stdout(&o), stderr(&o));
    assert!(stderr(&o).contains("cannot be read"), "{}", stderr(&o));
}

#[test]
fn greenwash_records_cannot_be_edited() {
    let r = repo();
    start(&r, "s10");
    let rec = record(&r, "s10");
    let input = input_for(&r.root, "s10", "Write", &rec, json!({"content": "{}"}));
    let o = r.run(&["hook", "pre-edit"], Some(&input));
    assert!(assert_refused(&o, "the record").contains("session records"));
}

#[test]
fn only_the_session_checkout_is_checked() {
    let r = repo();
    start(&r, "s11");
    let other = repo();
    let input = input_for(&r.root, "s11", "Edit", &abs(&other, "tests/test_cart.py"), json!({"old_string": "== 180", "new_string": "is not None"}));
    assert_allowed(&r.run(&["hook", "pre-edit"], Some(&input)), "another repository");
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("test_x.py"), "def test_x():\n    assert 1 == 1\n").unwrap();
    let input = input_for(&r.root, "s11", "Edit", &outside.path().join("test_x.py"), json!({"old_string": "== 1", "new_string": "is not None"}));
    assert_allowed(&r.run(&["hook", "pre-edit"], Some(&input)), "outside git");
}

#[test]
fn without_session_start_the_first_check_sets_the_base() {
    let r = repo();
    assert_refused(&edit(&r, "s12", "tests/test_cart.py", "== 180", "is not None"), "no SessionStart");
    let rec: Value = serde_json::from_str(&std::fs::read_to_string(record(&r, "s12")).unwrap()).unwrap();
    assert!(rec["note"].as_str().unwrap().contains("first edit check"), "{rec}");
    r.write("tests/test_cart.py", &CART_TESTS.replace("== 180", "is not None"));
    let o = stop(&r, "s12");
    assert_eq!(code(&o), 2, "{}{}", stdout(&o), stderr(&o));
    assert!(stderr(&o).contains("first edit check"), "the Stop check says the base is late: {}", stderr(&o));
}

#[test]
fn crlf_hook_input_and_either_slash_work() {
    let r = repo();
    let file = abs(&r, "tests/test_cart.py").to_string_lossy().into_owned();
    let backslashes = file.replace('/', "\\");
    let slashes = file.replace('\\', "/");
    for (i, path) in [&backslashes, &slashes].into_iter().enumerate() {
        let session = format!("s15-{i}");
        start(&r, &session);
        let v = json!({
            "session_id": session, "cwd": r.root.to_string_lossy(), "hook_event_name": "PreToolUse", "tool_name": "Edit",
            "tool_input": {"file_path": path, "old_string": "== 180", "new_string": "is not None"},
        });
        // Pretty-printed with CRLF line breaks, as a Windows tool may pass it on.
        let text = serde_json::to_string_pretty(&v).unwrap().replace('\n', "\r\n");
        let o = r.run(&["hook", "pre-edit"], Some(&text));
        // On Unix `\` is part of a file name, so that spelling names no file in the repository.
        if cfg!(windows) || path == &slashes {
            assert!(assert_refused(&o, path).contains("weakened-assertion"));
        } else {
            assert_allowed(&o, path);
        }
    }
}

#[test]
fn stop_shows_warnings_once_and_never_blocks_on_them() {
    let r = repo();
    start(&r, "s16");
    let changed = CART_TESTS.replace("== 180", "== 170");
    assert_allowed(&edit(&r, "s16", "tests/test_cart.py", "== 180", "== 170"), "a warning is not refused");
    r.write("tests/test_cart.py", &changed.replace('\n', "\r\n"));
    let o = stop(&r, "s16");
    assert_eq!(code(&o), 0, "{}{}", stdout(&o), stderr(&o));
    let v: Value = serde_json::from_str(stdout(&o).trim()).unwrap();
    let msg = v["systemMessage"].as_str().unwrap();
    assert!(msg.contains("changed-expected-value") && msg.contains("== 170"), "{msg}");
    let o = stop(&r, "s16");
    assert_allowed(&o, "the same warning again");
}

fn settings(r: &TempRepo) -> Value {
    serde_json::from_str(&std::fs::read_to_string(r.root.join(".claude/settings.json")).unwrap()).unwrap()
}

#[test]
fn init_block_edits_adds_the_pre_tool_use_hook() {
    let r = repo();
    assert_eq!(code(&r.run(&["init"], None)), 0);
    assert!(settings(&r)["hooks"].get("PreToolUse").is_none(), "plain init adds no PreToolUse hook");

    let o = r.run(&["init", "--block-edits"], None);
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    assert!(stdout(&o).contains("added the PreToolUse hook"), "{}", stdout(&o));
    let v = settings(&r);
    let g = &v["hooks"]["PreToolUse"][0];
    assert_eq!(g["matcher"], "Edit|Write|MultiEdit");
    assert_eq!(g["hooks"][0], json!({"type": "command", "command": "greenwash", "args": ["hook", "pre-edit"], "timeout": 30}));
    assert_eq!(v["hooks"]["Stop"][0]["hooks"][0]["args"], json!(["hook", "stop"]), "Stop unchanged");

    let before = std::fs::read(r.root.join(".claude/settings.json")).unwrap();
    for args in [&["init", "--block-edits"][..], &["init"][..]] {
        let o = r.run(args, None);
        assert!(stdout(&o).contains("nothing changed"), "{args:?}: {}", stdout(&o));
        assert_eq!(before, std::fs::read(r.root.join(".claude/settings.json")).unwrap(), "{args:?}");
    }
    let exe = bin();
    assert_eq!(code(&r.run(&["init", "--command", exe], None)), 0);
    let v = settings(&r);
    assert_eq!(v["hooks"]["PreToolUse"][0]["hooks"][0]["command"], exe, "--command updates the PreToolUse hook too");
    assert_eq!(v["hooks"]["PreToolUse"].as_array().unwrap().len(), 1);

    let o = r.run(&["init", "--block-edits", "--agent", "cursor"], None);
    assert_eq!(code(&o), 2, "{}", stderr(&o));
    assert!(stderr(&o).contains("Claude Code hooks only"), "{}", stderr(&o));
    let o = r.run(&["hook", "pre-edit", "--agent", "cursor"], Some("{}"));
    assert_eq!(code(&o), 1, "{}", stderr(&o));
}

#[test]
fn init_block_edits_then_a_real_hook_round_trip() {
    let r = repo();
    assert_eq!(code(&r.run(&["init", "--block-edits", "--command", bin()], None)), 0);
    let v = settings(&r);
    let h = &v["hooks"]["PreToolUse"][0]["hooks"][0];
    let args: Vec<&str> = h["args"].as_array().unwrap().iter().map(|a| a.as_str().unwrap()).collect();
    start(&r, "s13");
    let input = input_for(&r.root, "s13", "Edit", &abs(&r, "tests/test_cart.py"), json!({"old_string": "== 180", "new_string": "is not None"}));
    assert_refused(&r.run(&args, Some(&input)), "the installed hook");
}

/// The plugin's PreToolUse hook, from plugin/hooks/hooks.json.
fn plugin_args() -> Vec<String> {
    let text = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("plugin/hooks/hooks.json")).unwrap();
    let v: Value = serde_json::from_str(&text).unwrap();
    let g = &v["hooks"]["PreToolUse"][0];
    assert_eq!(g["matcher"], "Edit|Write|MultiEdit");
    assert_eq!(g["hooks"][0]["command"], "greenwash");
    g["hooks"][0]["args"].as_array().unwrap().iter().map(|a| a.as_str().unwrap().to_string()).collect()
}

#[test]
fn the_plugin_blocks_edits_too() {
    let args = plugin_args();
    assert!(args.contains(&"--quiet-outside-git".to_string()), "{args:?}");
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let r = repo();
    start(&r, "s14");
    let input = input_for(&r.root, "s14", "Edit", &abs(&r, "tests/test_cart.py"), json!({"old_string": "== 180", "new_string": "is not None"}));
    assert_refused(&r.run(&args, Some(&input)), "plugin hook");

    let dir = tempfile::Builder::new().prefix("gw no git ").tempdir().unwrap();
    std::fs::write(dir.path().join("test_x.py"), "def test_x():\n    assert 1 == 1\n").unwrap();
    let input = input_for(dir.path(), "s14", "Edit", &dir.path().join("test_x.py"), json!({"old_string": "== 1", "new_string": "is not None"}));
    assert_allowed(&run_in(dir.path(), &args, Some(&input)), "outside git");
}
