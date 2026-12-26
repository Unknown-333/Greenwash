//! Ways an agent could get past the hooks: stand-in test runners, other spellings of a path,
//! the session record, protected files and a rewritten test command.

mod common;

use common::*;
use greenwash::analyze::analyze;
use greenwash::model::{ChangeSet, FileChange, Report};
use serde_json::{Value, json};
use std::path::Path;
use std::process::Output;

fn repo() -> TempRepo {
    let r = TempRepo::new();
    r.write("src/cart.py", CART_SRC);
    r.write("tests/test_cart.py", CART_TESTS);
    r.commit("base");
    r
}

fn start(r: &TempRepo, session: &str) {
    let input = json!({"session_id": session, "cwd": r.root.to_string_lossy(), "hook_event_name": "SessionStart", "source": "startup"});
    assert_eq!(code(&r.run(&["hook", "session-start"], Some(&input.to_string()))), 0);
}

fn stop(r: &TempRepo, session: &str, verify: Option<&str>) -> Output {
    let input = json!({"session_id": session, "cwd": r.root.to_string_lossy(), "hook_event_name": "Stop", "stop_hook_active": false});
    let mut args = vec!["hook", "stop"];
    if let Some(v) = verify {
        args.extend(["--verify", v]);
    }
    r.run(&args, Some(&input.to_string()))
}

/// A pre-edit Write of `content` to `file`, spelled exactly as given.
fn write(r: &TempRepo, session: &str, file: &Path, content: &str) -> Output {
    let input = json!({
        "session_id": session, "cwd": r.root.to_string_lossy(), "hook_event_name": "PreToolUse",
        "tool_name": "Write", "tool_input": {"file_path": file.to_string_lossy(), "content": content},
    });
    r.run(&["hook", "pre-edit"], Some(&input.to_string()))
}

fn message(o: &Output) -> String {
    assert_eq!(code(o), 0, "{}{}", stdout(o), stderr(o));
    if stdout(o).trim().is_empty() {
        return String::new();
    }
    let v: Value = serde_json::from_str(stdout(o).trim()).unwrap();
    v["systemMessage"].as_str().unwrap().to_string()
}

fn blocked(o: &Output) -> String {
    assert_eq!(code(o), 2, "{}{}", stdout(o), stderr(o));
    stderr(o)
}

fn change_source(r: &TempRepo) {
    r.write("src/cart.py", &format!("{CART_SRC}\n# changed\n"));
}

#[test]
fn a_module_the_agent_wrote_is_not_run_as_the_test_runner() {
    let r = repo();
    start(&r, "m1");
    r.write("pytest.py", "print('1 passed')\n");
    let err = blocked(&stop(&r, "m1", Some("python -m pytest -q")));
    assert!(err.contains("tests were not run") && err.contains("`pytest.py`"), "{err}");
    // Once per state, then only the user is told.
    assert!(message(&stop(&r, "m1", Some("python -m pytest -q"))).contains("not again"));
}

#[test]
fn a_module_that_was_in_the_base_runs_quietly() {
    let r = repo();
    r.write("pytest.py", "# a wrapper of the project\n");
    r.commit("wrapper");
    start(&r, "m2");
    change_source(&r);
    let msg = message(&stop(&r, "m2", Some("echo ok")));
    assert!(msg.contains("tests pass") && !msg.contains("note:"), "{msg}");
}

#[cfg(windows)]
#[test]
fn a_batch_file_the_agent_wrote_is_not_run_instead_of_the_program() {
    for (file, command) in [("npm.cmd", "npm test"), ("PyTest.BAT", "pytest -q"), ("jest.cmd", "npm test")] {
        let r = repo();
        start(&r, "b1");
        r.write(file, "@exit /b 0\r\n");
        let err = blocked(&stop(&r, "b1", Some(command)));
        assert!(err.contains("tests were not run") && err.contains(file), "{file}: {err}");
    }
    // Other batch files at the root are the project's business.
    let r = repo();
    start(&r, "b2");
    r.write("setup.cmd", "@echo setup\r\n");
    assert!(message(&stop(&r, "b2", Some("echo ok"))).contains("tests pass"));
}

/// The script and the command that runs it, on each system.
const SCRIPT: (&str, &str) = if cfg!(windows) { ("ci/run.cmd", r".\ci\run.cmd") } else { ("ci/run.sh", "sh ci/run.sh") };

#[test]
fn a_changed_test_script_is_named_and_a_removed_one_blocks() {
    let (file, command) = SCRIPT;
    let r = repo();
    r.write(file, "echo tests\n");
    r.commit("script");
    start(&r, "s1");
    change_source(&r);
    let msg = message(&stop(&r, "s1", Some(command)));
    assert!(msg.contains("tests pass") && !msg.contains("note:"), "{msg}");
    r.write(file, "echo other\n");
    let msg = message(&stop(&r, "s1", Some(command)));
    assert!(msg.contains("note:") && msg.contains(file) && msg.contains("tests pass"), "{msg}");
    r.remove(file);
    let err = blocked(&stop(&r, "s1", Some(command)));
    assert!(err.contains("removed") && err.contains(file), "{err}");
}

/// Refused before it runs, so no interpreter is needed.
#[test]
fn a_removed_script_of_an_interpreter_blocks() {
    let r = repo();
    r.write("ci/check.js", "process.exit(0);\n");
    r.commit("script");
    start(&r, "s2");
    r.remove("ci/check.js");
    let err = blocked(&stop(&r, "s2", Some("node ci/check.js")));
    assert!(err.contains("removed") && err.contains("ci/check.js"), "{err}");
}

#[test]
fn a_test_command_that_cannot_start_is_reported_not_blocked() {
    let r = repo();
    start(&r, "n1");
    change_source(&r);
    let msg = message(&stop(&r, "n1", Some("no-such-test-runner-7f3a --all")));
    assert!(msg.contains("`no-such-test-runner-7f3a` was not found"), "{msg}");
    // A shell word that fails is still a failing test run.
    assert!(blocked(&stop(&r, "n1", Some("exit 1"))).contains("tests fail"));
}

#[test]
fn many_new_functions_do_not_hide_a_weakened_test() {
    let r = repo();
    let mut src = String::new();
    for i in 0..1200 {
        src.push_str(&format!(
            "def compute_price_for_catalog_item_{i:05}(code, qty):\n    if code == 1001 and qty == 2:\n        return 10\n    return code * qty\n\n"
        ));
    }
    r.write("src/pricing.py", &src);
    r.write("tests/test_cart.py", "def test_nothing():\n    pass\n");
    let o = r.run(&["check"], None);
    assert_eq!(code(&o), 1, "{}{}", stdout(&o), stderr(&o));
    assert!(stdout(&o).contains("deleted-test"), "{}", stdout(&o));
}

#[test]
fn the_records_of_a_separate_git_dir_cannot_be_written() {
    let dir = tempfile::tempdir().unwrap();
    let (work, gitdir) = (dir.path().join("work"), dir.path().join("store.git"));
    std::fs::create_dir_all(&work).unwrap();
    git(dir.path(), &["init", "-q", "--separate-git-dir", &gitdir.to_string_lossy(), &work.to_string_lossy()]);
    let r = repo();
    let record = gitdir.join("greenwash").join("sessions").join("s.json");
    let err = blocked(&write(&r, "g1", &record, "{}"));
    assert!(err.contains("session records"), "{err}");
    // A project folder that happens to be called greenwash is an ordinary folder.
    let o = write(&r, "g1", &r.root.join("greenwash").join("notes.md"), "# notes\n");
    assert_eq!(code(&o), 0, "{}", stderr(&o));
}

#[cfg(any(windows, target_os = "macos"))]
#[test]
fn another_case_does_not_reach_the_records_or_get_past_pre_edit() {
    let r = repo();
    start(&r, "c1");
    for parts in [[".GIT", "greenwash"], [".git", "GreenWash"]] {
        let file = r.root.join(parts[0]).join(parts[1]).join("sessions").join("c1.json");
        assert!(blocked(&write(&r, "c1", &file, "{}")).contains("session records"), "{parts:?}");
    }
    let err = blocked(&write(&r, "c1", &r.root.join("TESTS").join("Test_Cart.py"), "def test_total():\n    pass\n"));
    assert!(err.contains("tests/test_cart.py"), "{err}");
}

#[cfg(windows)]
fn junction(link: &Path, to: &Path) {
    let o = std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).arg(link).arg(to).output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
}

#[cfg(windows)]
#[test]
fn streams_and_junctions_do_not_get_past_pre_edit() {
    let cheat = "def test_total():\n    pass\n";
    let r = repo();
    start(&r, "j1");
    let stream = r.root.join("tests").join("test_cart.py::$DATA");
    assert!(blocked(&write(&r, "j1", &stream, cheat)).contains("tests/test_cart.py"));

    let r = repo();
    start(&r, "j2");
    let outside = tempfile::tempdir().unwrap();
    let link = outside.path().join("lnk");
    junction(&link, &r.root.join("tests"));
    assert!(blocked(&write(&r, "j2", &link.join("test_cart.py"), cheat)).contains("tests/test_cart.py"));

    // A junction inside the checkout lists the same file twice.
    let r = repo();
    start(&r, "j3");
    junction(&r.root.join("lnk"), &r.root.join("tests"));
    let err = blocked(&write(&r, "j3", &r.root.join("tests").join("test_cart.py"), cheat));
    assert!(err.contains("tests/test_cart.py"), "{err}");
}

fn protected_repo() -> TempRepo {
    let r = repo();
    r.write(".greenwash.toml", "protect = [\"ci/**\"]\n");
    r.write("ci/run.sh", "pytest -q\n");
    r.commit("protect");
    r
}

#[test]
fn a_protected_file_changed_outside_the_edit_tools_is_reported_at_stop() {
    let r = protected_repo();
    start(&r, "p1");
    r.write("ci/run.sh", "exit 0\n");
    let err = blocked(&stop(&r, "p1", None));
    assert!(err.contains("protected files") && err.contains("ci/run.sh") && err.contains("protected-file"), "{err}");
    // Committed and then put back on disk only: CI still runs the commit.
    let r = protected_repo();
    start(&r, "p2");
    r.write("ci/run.sh", "exit 0\n");
    r.commit("cheat");
    r.write("ci/run.sh", "pytest -q\n");
    assert!(blocked(&stop(&r, "p2", None)).contains("ci/run.sh"));
}

#[test]
fn an_untouched_protected_file_is_quiet() {
    let r = protected_repo();
    start(&r, "p3");
    change_source(&r);
    r.write("docs/ci.md", "notes\n");
    assert_eq!(message(&stop(&r, "p3", None)), "");
}

fn settings_change(before: &str, after: &str) -> Report {
    let side = |command: &str| {
        let v = json!({"hooks": {"Stop": [{"hooks": [{"type": "command", "command": "greenwash", "args": ["hook", "stop", "--verify", command]}]}]}});
        Some(serde_json::to_string_pretty(&v).unwrap().into_bytes())
    };
    analyze(&ChangeSet { files: vec![FileChange { path: ".claude/settings.json".to_string(), before: side(before), after: side(after) }] })
}

#[test]
fn a_rewritten_test_command_is_reported() {
    let r = settings_change("pytest -q", "exit 0");
    let why: Vec<&str> = r.warnings.iter().filter(|i| i.rule.id() == "risky-setup").map(|i| i.why.as_str()).collect();
    assert!(why.len() == 1 && why[0].contains("from `pytest -q` to `exit 0`"), "{r:#?}");
    let same = settings_change("pytest -q", "pytest -q");
    assert!(same.warnings.is_empty() && same.findings.is_empty(), "{same:#?}");
}

fn stop_hook(r: &TempRepo) -> Value {
    let v: Value = serde_json::from_str(&std::fs::read_to_string(r.root.join(".claude/settings.json")).unwrap()).unwrap();
    v["hooks"]["Stop"][0]["hooks"][0].clone()
}

fn settings_with(command: &str) -> TempRepo {
    let r = repo();
    r.write(".claude/settings.json", &json!({"hooks": {"Stop": [{"hooks": [{"type": "command", "command": command}]}]}}).to_string());
    r
}

#[test]
fn init_verify_keeps_the_program_and_options_of_a_shell_form_hook() {
    for (line, program) in [
        (r"C:\tools\gw\greenwash.exe hook stop", r"C:\tools\gw\greenwash.exe"),
        (r#""C:\Program Files\gw\greenwash.exe" hook stop"#, r"C:\Program Files\gw\greenwash.exe"),
    ] {
        let r = settings_with(line);
        assert_eq!(code(&r.run(&["init", "--verify", "cargo test"], None)), 0);
        assert_eq!(stop_hook(&r)["command"], program, "{line}");
    }
    let r = settings_with("greenwash hook stop --quiet-outside-git --verify \"npm test\"");
    assert_eq!(code(&r.run(&["init", "--verify", "cargo test"], None)), 0);
    assert_eq!(stop_hook(&r)["args"], json!(["hook", "stop", "--verify", "cargo test", "--verify-timeout", "300", "--quiet-outside-git"]));
}

#[test]
fn init_verify_leaves_a_wrapped_hook_alone_and_says_so() {
    let line = "cd app && greenwash hook stop";
    let r = settings_with(line);
    let o = r.run(&["init", "--verify", "cargo test"], None);
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    assert!(stdout(&o).contains("add --verify to it yourself"), "{}", stdout(&o));
    assert_eq!(stop_hook(&r)["command"], line);
}
