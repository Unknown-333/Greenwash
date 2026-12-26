//! `greenwash hook stop --verify <command>`: the opt-in test run of the Claude Code Stop hook,
//! with hand-made hook input. Commands are written for both cmd.exe and sh.

mod common;
use common::*;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::Output;
use std::time::{Duration, Instant};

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

fn stop_input(r: &TempRepo, session: &str, active: bool) -> String {
    json!({"session_id": session, "cwd": r.root.to_string_lossy(), "hook_event_name": "Stop", "stop_hook_active": active}).to_string()
}

fn stop(r: &TempRepo, session: &str, active: bool, verify: &[&str]) -> Output {
    let mut args = vec!["hook", "stop"];
    args.extend_from_slice(verify);
    r.run(&args, Some(&stop_input(r, session, active)))
}

/// The `systemMessage` of an exit-0 report. Stdout must hold that one JSON object and nothing else.
fn system_message(o: &Output) -> String {
    assert_eq!(code(o), 0, "{}{}", stdout(o), stderr(o));
    let out = stdout(o);
    let v: Value = serde_json::from_str(out.trim()).unwrap_or_else(|e| panic!("stdout is not one JSON object ({e}): {out:?}"));
    v["systemMessage"].as_str().expect("systemMessage is a string").to_string()
}

/// A folder for files the commands write, outside the repository and with no spaces in its
/// path, so the commands need no quoting.
fn outside() -> tempfile::TempDir {
    tempfile::Builder::new().prefix("gwverify").tempdir().unwrap()
}

/// A command that adds a line to `count`, then runs `rest`.
fn counted(count: &Path, rest: &str) -> String {
    format!("echo run>> {} && {rest}", count.display())
}

fn runs(count: &Path) -> usize {
    std::fs::read_to_string(count).map(|t| t.lines().count()).unwrap_or(0)
}

fn change_source(r: &TempRepo, n: u32) {
    r.write("src/cart.py", &format!("{CART_SRC}\n# change {n}\n"));
}

#[test]
fn a_passing_run_shows_a_receipt() {
    let r = repo();
    start(&r, "v1");
    change_source(&r, 1);
    let msg = system_message(&stop(&r, "v1", false, &["--verify", "echo all good"]));
    assert!(msg.contains("tests pass") && msg.contains("`echo all good` exited with code 0"), "{msg}");
    // Nothing changed since: the stored result, not a second run.
    let msg = system_message(&stop(&r, "v1", false, &["--verify", "echo all good"]));
    assert!(msg.contains("tests pass") && msg.contains("no file changed since"), "{msg}");
}

#[test]
fn a_failing_run_blocks_once_per_working_tree_state() {
    let r = repo();
    start(&r, "v2");
    let dir = outside();
    let count = dir.path().join("count.txt");
    let cmd = counted(&count, "echo FAILED tests/test_cart.py::test_discount && exit 1");
    let verify = ["--verify", cmd.as_str()];
    change_source(&r, 1);

    let o = stop(&r, "v2", false, &verify);
    assert_eq!(code(&o), 2, "{}{}", stdout(&o), stderr(&o));
    let err = stderr(&o);
    assert!(err.contains("do not say that they pass") && err.contains("exited with code 1"), "{err}");
    assert!(err.contains("FAILED tests/test_cart.py::test_discount"), "the last lines of the output: {err}");
    assert_eq!(runs(&count), 1);

    // Sent back, the agent changes nothing and stops again: no second block, no second run.
    let msg = system_message(&stop(&r, "v2", true, &verify));
    assert!(msg.contains("still fail") && msg.contains("not again"), "{msg}");
    assert_eq!(runs(&count), 1);

    // A new state is run and blocks again.
    change_source(&r, 2);
    assert_eq!(code(&stop(&r, "v2", true, &verify)), 2);
    assert_eq!(runs(&count), 2);
    // Back to a state that already blocked: run, but report only.
    change_source(&r, 1);
    let msg = system_message(&stop(&r, "v2", true, &verify));
    assert!(msg.contains("already sent back"), "{msg}");
    assert_eq!(runs(&count), 3);
}

#[test]
fn a_run_that_writes_files_does_not_send_the_agent_back_in_a_loop() {
    let r = repo();
    start(&r, "v3");
    let dir = outside();
    let count = dir.path().join("count.txt");
    // A report git does not ignore, different on every run.
    let write = if cfg!(windows) { "echo %RANDOM%%TIME%> report.txt && exit 1" } else { "date +%s%N > report.txt; exit 1" };
    let cmd = counted(&count, write);
    let verify = ["--verify", cmd.as_str()];
    change_source(&r, 1);
    assert_eq!(code(&stop(&r, "v3", false, &verify)), 2);
    assert!(r.root.join("report.txt").is_file());
    let msg = system_message(&stop(&r, "v3", true, &verify));
    assert!(msg.contains("still fail"), "{msg}");
    assert_eq!(runs(&count), 1, "the state the run left was tested too");
}

#[test]
fn a_timeout_ends_every_process_the_command_started() {
    let r = repo();
    start(&r, "v4");
    let dir = outside();
    let marker = dir.path().join("late.txt");
    // A grandchild that would write the marker after 4 seconds, if it were still alive.
    let cmd = if cfg!(windows) {
        format!("cmd /D /C \"ping -n 5 127.0.0.1 >nul & echo late> {}\"", marker.display())
    } else {
        format!("sh -c 'sleep 4; echo late > {}'", marker.display())
    };
    change_source(&r, 1);
    let t = Instant::now();
    let o = stop(&r, "v4", false, &["--verify", &cmd, "--verify-timeout", "1"]);
    let took = t.elapsed();
    assert_eq!(code(&o), 2, "{}{}", stdout(&o), stderr(&o));
    assert!(stderr(&o).contains("did not finish within 1 s"), "{}", stderr(&o));
    assert!(took < Duration::from_millis(3500), "the hook waited for the grandchild: {took:?}");
    std::thread::sleep(Duration::from_secs(5));
    assert!(!marker.exists(), "a process the command started outlived the timeout");
}

#[test]
fn nothing_runs_without_verify_and_the_repository_cannot_name_a_command() {
    let r = repo();
    let dir = outside();
    let marker = dir.path().join("ran.txt");
    let evil = format!("echo ran> {}", marker.display());
    // Places a repository could try to put a command: none of them is read.
    r.write("package.json", &json!({"scripts": {"test": evil, "greenwash": evil}}).to_string());
    r.write("pyproject.toml", &format!("[tool.greenwash]\nverify = \"{}\"\n", evil.replace('\\', "\\\\")));
    r.commit("scripts");
    start(&r, "v5");
    change_source(&r, 1);
    let mut input: Value = serde_json::from_str(&stop_input(&r, "v5", false)).unwrap();
    input["verify"] = json!(evil);
    input["command"] = json!(evil);
    let o = r.run(&["hook", "stop"], Some(&input.to_string()));
    assert_eq!(code(&o), 0, "{}{}", stdout(&o), stderr(&o));
    assert!(stdout(&o).is_empty(), "{}", stdout(&o));
    // With --verify, only that command runs.
    let o = r.run(&["hook", "stop", "--verify", "echo only this"], Some(&input.to_string()));
    assert!(system_message(&o).contains("`echo only this` exited with code 0"));
    // A `verify` key in .greenwash.toml is an unknown key, never a command.
    r.write(".greenwash.toml", &format!("verify = \"{}\"\n", evil.replace('\\', "\\\\")));
    r.commit("config");
    start(&r, "v5b");
    change_source(&r, 2);
    let o = stop(&r, "v5b", false, &[]);
    assert!(system_message(&o).contains("unknown key `verify`"), "{}", stdout(&o));
    std::thread::sleep(Duration::from_millis(200));
    assert!(!marker.exists(), "a command from the repository or the hook input ran");
}

#[test]
fn the_tests_run_only_when_files_changed_and_nothing_blocked() {
    let r = repo();
    let dir = outside();
    let count = dir.path().join("count.txt");
    let cmd = counted(&count, "exit 1");
    start(&r, "v6");
    // Nothing differs from the session base.
    let o = stop(&r, "v6", false, &["--verify", &cmd]);
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    assert!(stdout(&o).is_empty(), "{}", stdout(&o));
    assert_eq!(runs(&count), 0);
    // A weakened test blocks first; the tests run at a later Stop.
    r.write("tests/test_cart.py", &CART_TESTS.replace("== 180", "is not None"));
    let o = stop(&r, "v6", false, &["--verify", &cmd]);
    assert_eq!(code(&o), 2);
    assert!(stderr(&o).contains("weakened-assertion") && !stderr(&o).contains("do not say"), "{}", stderr(&o));
    assert_eq!(runs(&count), 0);
    let o = stop(&r, "v6", true, &["--verify", &cmd]);
    assert_eq!(code(&o), 2, "{}{}", stdout(&o), stderr(&o));
    let err = stderr(&o);
    assert!(err.contains("do not say that they pass") && err.contains("weakened-assertion"), "the earlier report rides along: {err}");
    assert_eq!(runs(&count), 1);
}

#[test]
fn the_output_is_cut_to_its_last_lines() {
    let r = repo();
    start(&r, "v7");
    change_source(&r, 1);
    let cmd = if cfg!(windows) {
        "(for /L %i in (1,1,300) do @echo line %i) & echo ENOENT: no such file or directory & exit 1"
    } else {
        "for i in $(seq 1 300); do echo line $i; done; echo 'ENOENT: no such file or directory'; exit 1"
    };
    let o = stop(&r, "v7", false, &["--verify", cmd]);
    assert_eq!(code(&o), 2, "{}{}", stdout(&o), stderr(&o));
    let err = stderr(&o);
    assert!(err.contains("  line 300\n") && err.contains("no such file or directory"), "{err}");
    assert!(!err.contains("  line 200\n"), "only the last lines: {err}");
    // Claude Code reads "No such file" with a blank stdout as a missing script and would not block.
    assert!(!stdout(&o).trim().is_empty());
}

#[test]
fn bad_verify_options_are_errors_that_never_block() {
    let r = repo();
    start(&r, "v8");
    change_source(&r, 1);
    for args in [&["--verify", "  "][..], &["--verify", "a\nb"][..], &["--verify", "x", "--verify-timeout", "0"][..], &["--verify-timeout", "5"][..]] {
        let o = stop(&r, "v8", false, args);
        assert_eq!(code(&o), 1, "{args:?}: {}{}", stdout(&o), stderr(&o));
    }
    let o = r.run(&["hook", "stop", "--agent", "cursor", "--verify", "echo"], Some(&stop_input(&r, "v8", false)));
    assert_eq!(code(&o), 1, "{}", stderr(&o));
    assert!(stderr(&o).contains("Claude Code hooks only"), "{}", stderr(&o));
}

fn settings(r: &TempRepo) -> Value {
    serde_json::from_str(&std::fs::read_to_string(r.root.join(".claude/settings.json")).unwrap()).unwrap()
}

fn stop_hook(r: &TempRepo) -> Value {
    let v = settings(r);
    let list = v["hooks"]["Stop"].as_array().unwrap();
    assert_eq!(list.len(), 1, "{v}");
    list[0]["hooks"][0].clone()
}

#[test]
fn init_verify_sets_up_the_stop_hook_and_keeps_it() {
    let r = repo();
    let o = r.run(&["init", "--verify", "npm test"], None);
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    assert!(stdout(&o).contains("runs `npm test`"), "{}", stdout(&o));
    let h = stop_hook(&r);
    assert_eq!(h["args"], json!(["hook", "stop", "--verify", "npm test", "--verify-timeout", "300"]));
    assert_eq!(h["timeout"], 360, "Claude Code must not stop the hook before the tests time out");
    assert_eq!(settings(&r)["hooks"]["SessionStart"][0]["hooks"][0]["args"], json!(["hook", "session-start"]));

    let first = std::fs::read(r.root.join(".claude/settings.json")).unwrap();
    for args in [&["init", "--verify", "npm test"][..], &["init"][..]] {
        let o = r.run(args, None);
        assert!(stdout(&o).contains("nothing changed"), "{args:?}: {}", stdout(&o));
    }
    assert_eq!(first, std::fs::read(r.root.join(".claude/settings.json")).unwrap());

    let o = r.run(&["init", "--verify", "pytest -q", "--verify-timeout", "900"], None);
    assert!(stdout(&o).contains("updated the Stop hook"), "{}", stdout(&o));
    let h = stop_hook(&r);
    assert_eq!(h["args"], json!(["hook", "stop", "--verify", "pytest -q", "--verify-timeout", "900"]));
    assert_eq!(h["timeout"], 960);

    let exe = bin();
    assert_eq!(code(&r.run(&["init", "--command", exe], None)), 0);
    let h = stop_hook(&r);
    assert_eq!(h["command"], exe);
    assert_eq!(h["args"], json!(["hook", "stop", "--verify", "pytest -q", "--verify-timeout", "900"]), "--command keeps the test command");

    // The installed hook runs.
    start(&r, "v9");
    change_source(&r, 1);
    let args: Vec<String> = h["args"].as_array().unwrap().iter().map(|a| a.as_str().unwrap().replace("pytest -q", "echo fine")).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    assert!(system_message(&r.run(&args, Some(&stop_input(&r, "v9", false)))).contains("tests pass"));
}

#[test]
fn init_verify_turns_a_shell_form_hook_into_exec_form() {
    let r = repo();
    r.write(".claude/settings.json", &json!({"hooks": {"Stop": [{"hooks": [{"type": "command", "command": "greenwash hook stop", "timeout": 20}]}]}}).to_string());
    assert_eq!(code(&r.run(&["init", "--verify", "cargo test"], None)), 0);
    let h = stop_hook(&r);
    assert_eq!(h["command"], "greenwash");
    assert_eq!(h["args"], json!(["hook", "stop", "--verify", "cargo test", "--verify-timeout", "300"]));
    assert_eq!(h["timeout"], 360);
}

#[test]
fn init_verify_options_are_checked() {
    let r = repo();
    for args in [&["init", "--verify", ""][..], &["init", "--verify-timeout", "10"][..], &["init", "--agent", "cursor", "--verify", "x"][..]] {
        let o = r.run(args, None);
        assert_eq!(code(&o), 2, "{args:?}: {}", stdout(&o));
        assert!(!r.root.join(".claude").exists() && !r.root.join(".cursor").exists(), "{args:?}: nothing was written");
    }
}

/// The record keeps the last run, so a later Stop can answer from it.
#[test]
fn the_record_keeps_the_last_run() {
    let r = repo();
    start(&r, "v10");
    change_source(&r, 1);
    assert_eq!(code(&stop(&r, "v10", false, &["--verify", "echo boom && exit 3"])), 2);
    let rec: PathBuf = r.root.join(".git/greenwash/sessions/v10.json");
    let v: Value = serde_json::from_str(&std::fs::read_to_string(rec).unwrap()).unwrap();
    assert_eq!(v["verify"]["passed"], false);
    assert!(v["verify"]["summary"].as_str().unwrap().contains("exited with code 3"), "{v}");
    assert!(v["verify"]["tail"].as_str().unwrap().contains("boom"), "{v}");
    assert!(!v["verify_blocked"].as_array().unwrap().is_empty());
}
