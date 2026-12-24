//! Claude Code hooks with simulated hook input, in temp repos whose paths contain spaces.

mod common;
use common::*;
use serde_json::{Value, json};

fn input(r: &TempRepo, session: &str, extra: Value) -> String {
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

fn start(r: &TempRepo, session: &str, source: &str) -> std::process::Output {
    r.run(&["hook", "session-start"], Some(&input(r, session, json!({"hook_event_name": "SessionStart", "source": source}))))
}

fn stop(r: &TempRepo, session: &str, active: bool) -> std::process::Output {
    r.run(&["hook", "stop"], Some(&input(r, session, json!({"hook_event_name": "Stop", "stop_hook_active": active}))))
}

fn repo() -> TempRepo {
    let r = TempRepo::new();
    assert!(r.root.to_string_lossy().contains(' '));
    r.write("src/cart.py", CART_SRC);
    r.write("tests/test_cart.py", CART_TESTS);
    r.commit("base");
    r
}

#[test]
fn committed_cheat_blocks_once_then_reports() {
    let r = repo();
    let o = start(&r, "sess-1", "startup");
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    assert!(stdout(&o).is_empty(), "SessionStart stdout becomes agent context; keep it empty");

    // The agent deletes a failing test and commits it.
    r.write("tests/test_cart.py", &CART_TESTS.replace("def test_discount():\n    assert apply_discount(200, 10) == 180\n\n\n", ""));
    r.commit("make tests green");

    let o = stop(&r, "sess-1", false);
    assert_eq!(code(&o), 2, "first stop must block: {}", stderr(&o));
    let err = stderr(&o);
    assert!(err.contains("deleted-test") && err.contains("test_discount"), "{err}");
    assert!(err.contains("restore the test"), "{err}");

    let o = stop(&r, "sess-1", true);
    assert_eq!(code(&o), 1, "stop_hook_active must not block again");
    assert!(stderr(&o).contains("deleted-test"));

    let o = stop(&r, "sess-1", false);
    assert_eq!(code(&o), 1, "same findings must not block twice in a session");

    // A new cheat in the same session blocks again.
    r.write("tests/test_cart.py", &std::fs::read_to_string(r.root.join("tests/test_cart.py")).unwrap().replace("== 200", "is not None"));
    let o = stop(&r, "sess-1", false);
    assert_eq!(code(&o), 2, "{}", stderr(&o));
    assert!(stderr(&o).contains("weakened-assertion"));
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
}

#[test]
fn stop_without_session_base_compares_with_head() {
    let r = repo();
    r.write("tests/test_cart.py", &CART_TESTS.replace("== 7", "is not None"));
    let o = stop(&r, "never-started", false);
    assert_eq!(code(&o), 2, "{}", stderr(&o));
    assert!(stderr(&o).contains("no session base"));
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
}
