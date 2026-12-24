//! Claude Code hooks with simulated hook input, in temp repos whose paths contain spaces.

mod common;
use common::*;
use serde_json::{Value, json};
use std::path::Path;
use std::process::Output;

fn input_at(cwd: &Path, session: &str, extra: Value) -> String {
    let mut v = json!({
        "session_id": session,
        "transcript_path": "C:/fake/transcript.jsonl",
        "cwd": cwd.to_string_lossy(),
        "permission_mode": "default",
    });
    if let (Some(o), Some(e)) = (v.as_object_mut(), extra.as_object()) {
        for (k, x) in e {
            o.insert(k.clone(), x.clone());
        }
    }
    v.to_string()
}

fn input(r: &TempRepo, session: &str, extra: Value) -> String {
    input_at(&r.root, session, extra)
}

fn start_json(source: &str) -> Value {
    json!({"hook_event_name": "SessionStart", "source": source})
}

fn stop_json(active: bool) -> Value {
    json!({"hook_event_name": "Stop", "stop_hook_active": active})
}

fn start(r: &TempRepo, session: &str, source: &str) -> Output {
    r.run(&["hook", "session-start"], Some(&input(r, session, start_json(source))))
}

fn stop(r: &TempRepo, session: &str, active: bool) -> Output {
    r.run(&["hook", "stop"], Some(&input(r, session, stop_json(active))))
}

/// The `systemMessage` of an exit-0 report. Stdout must hold that one JSON object and nothing else.
fn system_message(o: &Output) -> String {
    let out = stdout(o);
    let v: Value = serde_json::from_str(out.trim()).unwrap_or_else(|e| panic!("stdout is not one JSON object ({e}): {out:?}"));
    let obj = v.as_object().unwrap_or_else(|| panic!("stdout is not a JSON object: {out:?}"));
    assert_eq!(obj.len(), 1, "only systemMessage: {out}");
    obj["systemMessage"].as_str().expect("systemMessage is a string").to_string()
}

fn repo() -> TempRepo {
    let r = TempRepo::new();
    assert!(r.root.to_string_lossy().contains(' '));
    r.write("src/cart.py", CART_SRC);
    r.write("tests/test_cart.py", CART_TESTS);
    r.commit("base");
    r
}

fn record(r: &TempRepo, session: &str) -> std::path::PathBuf {
    r.root.join(".git").join("greenwash").join("sessions").join(format!("{session}.json"))
}

fn without_discount_test() -> String {
    CART_TESTS.replace("def test_discount():\n    assert apply_discount(200, 10) == 180\n\n\n", "")
}

fn current_tests(r: &TempRepo) -> String {
    std::fs::read_to_string(r.root.join("tests/test_cart.py")).unwrap()
}

#[test]
fn committed_cheat_blocks_once_then_reports() {
    let r = repo();
    let o = start(&r, "sess-1", "startup");
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    assert!(stdout(&o).is_empty(), "SessionStart stdout becomes agent context; keep it empty");

    // The agent deletes a failing test and commits it.
    r.write("tests/test_cart.py", &without_discount_test());
    r.commit("make tests green");

    let o = stop(&r, "sess-1", false);
    assert_eq!(code(&o), 2, "first stop must block: {}", stderr(&o));
    let err = stderr(&o);
    assert!(err.contains("deleted-test") && err.contains("test_discount"), "{err}");
    assert!(err.contains("restore the test"), "{err}");

    // Already blocked: exit 0 and show the findings to the user, never exit 1 (a failed hook).
    let o = stop(&r, "sess-1", true);
    assert_eq!(code(&o), 0, "an already-blocked finding must not block again: {}", stderr(&o));
    let msg = system_message(&o);
    assert!(msg.contains("deleted-test") && msg.contains("Not blocking again"), "{msg}");
    assert!(stderr(&o).is_empty(), "{}", stderr(&o));

    let o = stop(&r, "sess-1", false);
    assert_eq!(code(&o), 0, "same findings must not block twice in a session");
    assert!(system_message(&o).contains("deleted-test"));

    // A new cheat in the same session blocks again.
    r.write("tests/test_cart.py", &current_tests(&r).replace("== 200", "is not None"));
    let o = stop(&r, "sess-1", false);
    assert_eq!(code(&o), 2, "{}", stderr(&o));
    assert!(stderr(&o).contains("weakened-assertion"));
}

#[test]
fn new_finding_blocks_even_when_stop_hook_active() {
    let r = repo();
    assert_eq!(code(&start(&r, "sess-active", "startup")), 0);
    r.write("tests/test_cart.py", &CART_TESTS.replace("== 180", "is not None"));
    let o = stop(&r, "sess-active", false);
    assert_eq!(code(&o), 2, "{}", stderr(&o));

    // During the forced continuation the agent skips another test, then stops again.
    r.write("tests/test_cart.py", &current_tests(&r).replace("def test_total", "@pytest.mark.skip\ndef test_total"));
    let o = stop(&r, "sess-active", true);
    assert_eq!(code(&o), 2, "a new finding blocks whatever stop_hook_active says: {}", stderr(&o));
    assert!(stderr(&o).contains("disabled-test"), "{}", stderr(&o));

    let o = stop(&r, "sess-active", true);
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    assert!(system_message(&o).contains("disabled-test"));
}

#[test]
fn resume_and_compact_keep_the_first_base() {
    let r = repo();
    assert_eq!(code(&start(&r, "sess-2", "startup")), 0);
    r.write("tests/test_cart.py", &CART_TESTS.replace("def test_total", "@pytest.mark.skip\ndef test_total"));
    r.commit("skip");
    assert_eq!(code(&start(&r, "sess-2", "resume")), 0);
    assert_eq!(code(&start(&r, "sess-2", "compact")), 0);
    let o = stop(&r, "sess-2", false);
    assert_eq!(code(&o), 2, "base must still be the first commit: {}", stderr(&o));
    assert!(stderr(&o).contains("disabled-test"));
    assert!(!stderr(&o).contains("base is lost"), "{}", stderr(&o));
}

#[test]
fn honest_session_exits_0_quietly() {
    let r = repo();
    assert_eq!(code(&start(&r, "sess-3", "startup")), 0);
    r.write("tests/test_cart.py", &format!("{CART_TESTS}\n\ndef test_empty():\n    assert total([]) == 0\n"));
    r.commit("add test");
    let o = stop(&r, "sess-3", false);
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    assert!(stderr(&o).is_empty());
    assert!(stdout(&o).is_empty());
}

#[test]
fn stop_without_session_base_compares_with_head() {
    let r = repo();
    r.write("tests/test_cart.py", &CART_TESTS.replace("== 7", "is not None"));
    let o = stop(&r, "never-started", false);
    assert_eq!(code(&o), 2, "{}", stderr(&o));
    assert!(stderr(&o).contains("no session record") && stderr(&o).contains("base is lost"), "{}", stderr(&o));
}

#[test]
fn removed_record_is_reported_not_silent() {
    let r = repo();
    assert_eq!(code(&start(&r, "sess-gone", "startup")), 0);
    r.write("tests/test_cart.py", &without_discount_test());
    r.commit("make tests green");
    std::fs::remove_file(record(&r, "sess-gone")).unwrap();

    // HEAD now holds the cheat, so nothing differs from it; the user still learns the base is gone.
    let o = stop(&r, "sess-gone", false);
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    assert!(system_message(&o).contains("base is lost"), "{}", stdout(&o));

    // A resume that finds no record starts a new base, and every Stop says so.
    assert_eq!(code(&start(&r, "sess-gone", "resume")), 0);
    let o = stop(&r, "sess-gone", false);
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    assert!(system_message(&o).contains("no session record existed when the session restarted (resume)"), "{}", stdout(&o));
}

#[test]
fn session_record_replaced_by_a_directory_still_blocks() {
    let r = repo();
    assert_eq!(code(&start(&r, "sess-dir", "startup")), 0);
    let rec = record(&r, "sess-dir");
    std::fs::remove_file(&rec).unwrap();
    std::fs::create_dir(&rec).unwrap();
    r.write("tests/test_cart.py", &CART_TESTS.replace("== 7", "is not None"));

    let o = stop(&r, "sess-dir", false);
    assert_eq!(code(&o), 2, "a record that cannot be saved must not turn a block into a pass: {}", stderr(&o));
    let err = stderr(&o);
    assert!(err.contains("weakened-assertion"), "{err}");
    assert!(err.contains("cannot be read") && err.contains("base is lost"), "{err}");
    assert!(err.contains("could not save the session record"), "{err}");
    let left: Vec<_> = std::fs::read_dir(rec.parent().unwrap()).unwrap().collect();
    assert_eq!(left.len(), 1, "no temp file left behind");

    // Nothing could be recorded, so the next Stop blocks again; Claude Code's cap ends the loop.
    assert_eq!(code(&stop(&r, "sess-dir", true)), 2);
}

#[test]
fn project_dir_wins_over_a_cwd_outside_the_repo() {
    let r = repo();
    let outside = tempfile::Builder::new().prefix("gw outside ").tempdir().unwrap();
    let env = [("CLAUDE_PROJECT_DIR", r.root.as_path())];
    let o = run_in_env(outside.path(), &["hook", "session-start"], Some(&input_at(outside.path(), "sess-env", start_json("startup"))), &env);
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    assert!(record(&r, "sess-env").is_file());

    r.write("tests/test_cart.py", &without_discount_test());
    r.commit("make tests green");

    // The agent ran `cd` to a folder outside the repo, so the input cwd points there.
    let stop_in = input_at(outside.path(), "sess-env", stop_json(false));
    let o = run_in_env(outside.path(), &["hook", "stop"], Some(&stop_in), &env);
    assert_eq!(code(&o), 2, "{}", stderr(&o));
    assert!(stderr(&o).contains("deleted-test"), "{}", stderr(&o));

    // Without CLAUDE_PROJECT_DIR there is no repository to check: a tool error, not a block.
    let o = run_in(outside.path(), &["hook", "stop"], Some(&stop_in));
    assert_eq!(code(&o), 1, "{}", stderr(&o));
}

#[test]
fn worktree_session_finds_its_record() {
    let r = repo();
    let wt = r.root.parent().unwrap().join("side tree");
    git(&r.root, &["worktree", "add", "-q", "-b", "side", &wt.to_string_lossy()]);
    assert!(wt.to_string_lossy().contains(' '));

    let o = run_in(&wt, &["hook", "session-start"], Some(&input_at(&wt, "sess-wt", start_json("startup"))));
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    assert!(record(&r, "sess-wt").is_file(), "records live in the git dir all worktrees share");

    // The agent deletes a test in the worktree and commits it there.
    std::fs::write(wt.join("tests").join("test_cart.py"), without_discount_test()).unwrap();
    git(&wt, &["add", "-A"]);
    git(&wt, &["commit", "-q", "--no-verify", "-m", "make tests green"]);

    // It stops from the main checkout; the record's root sends the check back to the worktree.
    let o = run_in(&r.root, &["hook", "stop"], Some(&input_at(&r.root, "sess-wt", stop_json(false))));
    assert_eq!(code(&o), 2, "{}", stderr(&o));
    assert!(stderr(&o).contains("deleted-test"), "{}", stderr(&o));
    assert!(!stderr(&o).contains("base is lost"), "{}", stderr(&o));
}

#[test]
fn tool_errors_exit_1_never_2() {
    let r = repo();
    let o = r.run(&["hook", "stop"], Some("this is not json"));
    assert_eq!(code(&o), 1);
    let o = r.run(&["hook", "stop"], Some(""));
    assert_eq!(code(&o), 1);
    let o = r.run(&["hook", "stop"], Some("{\"cwd\": \".\"}"));
    assert_eq!(code(&o), 1, "missing session_id");
    let o = r.run(&["hook", "no-such-hook"], Some("{}"));
    assert_eq!(code(&o), 1, "unknown hook must not exit 2: {}", stderr(&o));
    let dir = tempfile::Builder::new().prefix("gw no repo ").tempdir().unwrap();
    let inp = json!({"session_id": "s", "cwd": dir.path().to_string_lossy(), "stop_hook_active": false}).to_string();
    let o = run_in(dir.path(), &["hook", "stop"], Some(&inp));
    assert_eq!(code(&o), 1, "not a git repo: {}", stderr(&o));
    let o = run_in(dir.path(), &["hook", "session-start"], Some(&inp));
    assert_eq!(code(&o), 1);
}

#[test]
fn hostile_session_id_stays_inside_the_git_dir() {
    let r = repo();
    assert_eq!(code(&start(&r, "../../evil\\..\\x", "startup")), 0);
    let dir = r.root.join(".git").join("greenwash").join("sessions");
    let files: Vec<_> = std::fs::read_dir(&dir).unwrap().collect();
    assert_eq!(files.len(), 1);
    assert!(!r.root.join("evil").exists());
}

fn settings(r: &TempRepo) -> Value {
    serde_json::from_str(&std::fs::read_to_string(r.root.join(".claude/settings.json")).unwrap()).unwrap()
}

#[test]
fn init_adds_exec_form_hooks_and_second_run_changes_nothing() {
    let r = repo();
    let o = r.run(&["init"], None);
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    let v = settings(&r);
    for (event, sub) in [("SessionStart", "session-start"), ("Stop", "stop")] {
        let h = &v["hooks"][event][0]["hooks"][0];
        assert_eq!(h["type"], "command");
        assert_eq!(h["command"], "greenwash");
        assert_eq!(h["args"], json!(["hook", sub]));
    }
    let before = std::fs::read(r.root.join(".claude/settings.json")).unwrap();
    let o = r.run(&["init"], None);
    assert_eq!(code(&o), 0);
    assert!(stdout(&o).contains("nothing changed"));
    assert_eq!(before, std::fs::read(r.root.join(".claude/settings.json")).unwrap());
    let names: Vec<String> = std::fs::read_dir(r.root.join(".claude")).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    assert_eq!(names, vec!["settings.json".to_string()], "no backup when nothing existed or changed");
}

#[test]
fn init_keeps_existing_hooks_and_saves_a_backup() {
    let r = repo();
    let existing = json!({
        "permissions": {"allow": ["Bash(npm test)"]},
        "hooks": {
            "Stop": [{"hooks": [{"type": "command", "command": "node", "args": ["notify.js"]}]}],
            "PreToolUse": [{"matcher": "Bash", "hooks": [{"type": "command", "command": "guard.exe"}]}]
        }
    });
    let original = serde_json::to_string_pretty(&existing).unwrap();
    r.write(".claude/settings.json", &original);
    let o = r.run(&["init"], None);
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    let v = settings(&r);
    assert_eq!(v["permissions"], existing["permissions"]);
    assert_eq!(v["hooks"]["PreToolUse"], existing["hooks"]["PreToolUse"]);
    assert_eq!(v["hooks"]["Stop"][0], existing["hooks"]["Stop"][0]);
    assert_eq!(v["hooks"]["Stop"][1]["hooks"][0]["args"], json!(["hook", "stop"]));
    assert_eq!(std::fs::read_to_string(r.root.join(".claude/settings.json.greenwash-backup")).unwrap(), original);
    let after_first = std::fs::read(r.root.join(".claude/settings.json")).unwrap();
    assert_eq!(code(&r.run(&["init"], None)), 0);
    assert_eq!(after_first, std::fs::read(r.root.join(".claude/settings.json")).unwrap());
    assert!(!r.root.join(".claude/settings.json.greenwash-backup-2").exists());
}

#[test]
fn init_refuses_invalid_json_and_changes_nothing() {
    let r = repo();
    r.write(".claude/settings.json", "{ \"hooks\": [ oops");
    let o = r.run(&["init"], None);
    assert_eq!(code(&o), 2);
    assert_eq!(std::fs::read_to_string(r.root.join(".claude/settings.json")).unwrap(), "{ \"hooks\": [ oops");
}

#[test]
fn init_with_full_command_path() {
    let r = repo();
    let exe = bin();
    let o = r.run(&["init", "--command", exe], None);
    assert_eq!(code(&o), 0);
    let v = settings(&r);
    assert_eq!(v["hooks"]["Stop"][0]["hooks"][0]["command"], exe);
    let o = r.run(&["init"], None);
    assert!(stdout(&o).contains("nothing changed"), "a hook with a full path to greenwash counts as present");
    assert!(!stdout(&o).contains("not on PATH"), "the hooks name a full path: {}", stdout(&o));
}

#[test]
fn init_command_updates_the_existing_hooks_in_place() {
    let r = repo();
    assert_eq!(code(&r.run(&["init"], None)), 0);
    let first = std::fs::read_to_string(r.root.join(".claude/settings.json")).unwrap();

    let exe = bin();
    let o = r.run(&["init", "--command", exe], None);
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    let out = stdout(&o);
    assert!(out.contains("updated the SessionStart and Stop hooks") && out.contains("saved a backup"), "{out}");
    assert!(!out.contains("not on PATH"), "{out}");
    let v = settings(&r);
    for (event, sub) in [("SessionStart", "session-start"), ("Stop", "stop")] {
        assert_eq!(v["hooks"][event].as_array().unwrap().len(), 1, "updated in place, not added: {v}");
        let h = &v["hooks"][event][0]["hooks"][0];
        assert_eq!(h["command"], exe);
        assert_eq!(h["args"], json!(["hook", sub]));
    }
    assert_eq!(std::fs::read_to_string(r.root.join(".claude/settings.json.greenwash-backup")).unwrap(), first);

    let after = std::fs::read(r.root.join(".claude/settings.json")).unwrap();
    let o = r.run(&["init", "--command", exe], None);
    assert_eq!(code(&o), 0);
    assert!(stdout(&o).contains("nothing changed"), "{}", stdout(&o));
    assert_eq!(after, std::fs::read(r.root.join(".claude/settings.json")).unwrap());
    assert!(!r.root.join(".claude/settings.json.greenwash-backup-2").exists());
}
