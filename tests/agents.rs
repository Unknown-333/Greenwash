//! `init --agent` and `hook ... --agent` for agents other than Claude Code, with each agent's
//! documented hook input simulated on stdin, in temp repos whose paths contain spaces.

mod common;
use common::*;
use serde_json::{Value, json};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const AGENTS: [&str; 5] = ["codex", "copilot", "cursor", "devin", "gemini"];

/// Variables the agents set for hooks. The shell running the tests may have any of them, so a
/// test passes them only on purpose.
const AGENT_ENV: [&str; 4] = ["CLAUDE_PROJECT_DIR", "CURSOR_PROJECT_DIR", "DEVIN_PROJECT_DIR", "GEMINI_PROJECT_DIR"];

fn run_env(cwd: &Path, args: &[&str], stdin: &str, env: &[(&str, &Path)]) -> Output {
    let mut cmd = Command::new(bin());
    for k in AGENT_ENV {
        cmd.env_remove(k);
    }
    for (k, v) in env {
        cmd.env(k, v);
    }
    let mut child = cmd.current_dir(cwd).args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().expect("spawn greenwash");
    {
        let mut si = child.stdin.take().unwrap();
        if let Err(e) = si.write_all(stdin.as_bytes()) {
            assert_eq!(e.kind(), std::io::ErrorKind::BrokenPipe, "write stdin: {e}");
        }
    }
    child.wait_with_output().unwrap()
}

fn repo() -> TempRepo {
    let r = TempRepo::new();
    assert!(r.root.to_string_lossy().contains(' '));
    r.write("src/cart.py", CART_SRC);
    r.write("tests/test_cart.py", CART_TESTS);
    r.commit("base");
    r
}

fn without_discount_test() -> String {
    CART_TESTS.replace("def test_discount():\n    assert apply_discount(200, 10) == 180\n\n\n", "")
}

fn current_tests(r: &TempRepo) -> String {
    std::fs::read_to_string(r.root.join("tests/test_cart.py")).unwrap()
}

fn record(r: &TempRepo, name: &str) -> PathBuf {
    r.root.join(".git").join("greenwash").join("sessions").join(format!("{name}.json"))
}

/// The session-start input each agent documents.
fn start_input(agent: &str, cwd: &Path, id: &str) -> String {
    let cwd = cwd.to_string_lossy();
    match agent {
        "codex" => json!({"session_id": id, "transcript_path": null, "cwd": cwd, "hook_event_name": "SessionStart", "model": "gpt-5-codex", "permission_mode": "default", "source": "startup"}),
        "copilot" => json!({"sessionId": id, "timestamp": 1_766_000_000_000u64, "cwd": cwd, "source": "new", "initialPrompt": "fix the cart"}),
        "cursor" => json!({"conversation_id": id, "generation_id": "g1", "model": "auto", "hook_event_name": "sessionStart", "cursor_version": "1.7.2", "workspace_roots": [cwd], "user_email": null, "transcript_path": null, "session_id": id, "is_background_agent": false, "composer_mode": "agent"}),
        "devin" => json!({"hook_event_name": "SessionStart", "session_id": id, "source": "startup"}),
        "gemini" => json!({"session_id": id, "transcript_path": "/tmp/t.json", "cwd": cwd, "hook_event_name": "SessionStart", "timestamp": "2026-12-25T00:00:00Z", "source": "startup"}),
        _ => unreachable!(),
    }
    .to_string()
}

/// The stop input each agent documents. `again`: this turn was already sent back by the hook.
fn stop_input(agent: &str, cwd: &Path, id: &str, again: bool) -> String {
    let cwd = cwd.to_string_lossy();
    match agent {
        "codex" => json!({"session_id": id, "transcript_path": null, "cwd": cwd, "hook_event_name": "Stop", "model": "gpt-5-codex", "permission_mode": "default", "turn_id": "t1", "stop_hook_active": again, "last_assistant_message": "All tests pass."}),
        "copilot" => json!({"sessionId": id, "timestamp": 1_766_000_000_000u64, "cwd": cwd, "transcriptPath": "/tmp/t.jsonl", "stopReason": "end_turn", "stop_hook_active": again}),
        "cursor" => json!({"conversation_id": id, "generation_id": "g2", "model": "auto", "hook_event_name": "stop", "cursor_version": "1.7.2", "workspace_roots": [cwd], "user_email": null, "transcript_path": null, "status": "completed", "loop_count": if again { 1 } else { 0 }}),
        "devin" => json!({"hook_event_name": "Stop", "session_id": id, "prompt_id": "p1", "stop_hook_active": again}),
        "gemini" => json!({"session_id": id, "transcript_path": "/tmp/t.json", "cwd": cwd, "hook_event_name": "AfterAgent", "timestamp": "2026-12-25T00:00:00Z", "prompt": "fix the cart", "prompt_response": "All tests pass.", "stop_hook_active": again}),
        _ => unreachable!(),
    }
    .to_string()
}

/// Devin documents no `cwd` in its input; it sets DEVIN_PROJECT_DIR.
fn agent_env<'a>(agent: &str, root: &'a Path) -> Vec<(&'static str, &'a Path)> {
    if agent == "devin" { vec![("DEVIN_PROJECT_DIR", root)] } else { vec![] }
}

fn start(r: &TempRepo, agent: &str, id: &str) -> Output {
    run_env(&r.root, &["hook", "session-start", "--agent", agent], &start_input(agent, &r.root, id), &agent_env(agent, &r.root))
}

fn stop(r: &TempRepo, agent: &str, id: &str, again: bool) -> Output {
    run_env(&r.root, &["hook", "stop", "--agent", agent], &stop_input(agent, &r.root, id, again), &agent_env(agent, &r.root))
}

#[derive(Debug)]
enum Reply {
    Quiet,
    /// Shown to the user (or logged), the agent stops.
    Report(String),
    /// The agent is sent back with this text.
    Block(String),
}

/// Read a hook reply and check that it has exactly the shape the agent documents.
fn reply(agent: &str, o: &Output) -> Reply {
    let (out, err) = (stdout(o), stderr(o));
    assert_eq!(code(o), 0, "{agent}: exit {} out {out:?} err {err:?}", code(o));
    let t = out.trim();
    if t.is_empty() || t == "{}" {
        let json_quiet = matches!(agent, "gemini" | "cursor");
        assert_eq!(t == "{}", json_quiet, "{agent}: quiet stdout {out:?}");
        if err.trim().is_empty() {
            return Reply::Quiet;
        }
        assert!(matches!(agent, "cursor" | "copilot" | "devin"), "{agent}: stderr {err:?}");
        return Reply::Report(err);
    }
    let v: Value = serde_json::from_str(t).unwrap_or_else(|e| panic!("{agent}: stdout is not one JSON object ({e}): {out:?}"));
    let o = v.as_object().unwrap_or_else(|| panic!("{agent}: not an object: {out}"));
    let keys: Vec<&str> = o.keys().map(String::as_str).collect();
    if keys == ["systemMessage"] {
        assert!(matches!(agent, "codex" | "gemini"), "{agent}: {out}");
        return Reply::Report(o["systemMessage"].as_str().unwrap().to_string());
    }
    assert!(err.trim().is_empty(), "{agent}: a block has nothing on stderr: {err}");
    if agent == "cursor" {
        assert_eq!(keys, ["followup_message"], "{out}");
        return Reply::Block(o["followup_message"].as_str().unwrap().to_string());
    }
    assert_eq!(keys, ["decision", "reason"], "{agent}: {out}");
    let want = if agent == "gemini" { "deny" } else { "block" };
    assert_eq!(o["decision"], want, "{agent}: {out}");
    Reply::Block(o["reason"].as_str().unwrap().to_string())
}

fn blocked(agent: &str, o: &Output) -> String {
    match reply(agent, o) {
        Reply::Block(s) => s,
        other => panic!("{agent}: expected a block, got {other:?}"),
    }
}

fn reported(agent: &str, o: &Output) -> String {
    match reply(agent, o) {
        Reply::Report(s) => s,
        other => panic!("{agent}: expected a report, got {other:?}"),
    }
}

#[test]
fn each_agent_is_sent_back_once_per_finding_then_told_the_user() {
    for agent in AGENTS {
        let r = repo();
        let id = format!("sess-{agent}");
        assert!(matches!(reply(agent, &start(&r, agent, &id)), Reply::Quiet), "{agent}");
        assert!(record(&r, &format!("{agent}-{id}")).is_file(), "{agent}: session record");

        // The agent deletes a failing test and commits it.
        r.write("tests/test_cart.py", &without_discount_test());
        r.commit("make tests green");

        let msg = blocked(agent, &stop(&r, agent, &id, false));
        assert!(msg.contains("deleted-test") && msg.contains("test_discount"), "{agent}: {msg}");
        assert!(msg.contains("restore the test"), "{agent}: {msg}");
        assert!(!msg.contains("base is lost") && !msg.contains("no session record"), "{agent}: {msg}");

        // The same finding never sends the agent back twice.
        let msg = reported(agent, &stop(&r, agent, &id, true));
        assert!(msg.contains("deleted-test") && msg.contains("Not blocking again"), "{agent}: {msg}");
        let msg = reported(agent, &stop(&r, agent, &id, false));
        assert!(msg.contains("Not blocking again"), "{agent}: {msg}");

        // A new cheat in the same session sends it back again.
        r.write("tests/test_cart.py", &current_tests(&r).replace("== 200", "is not None"));
        let msg = blocked(agent, &stop(&r, agent, &id, true));
        assert!(msg.contains("weakened-assertion"), "{agent}: {msg}");
    }
}

#[test]
fn each_agent_stops_quietly_after_an_honest_session() {
    for agent in AGENTS {
        let r = repo();
        assert!(matches!(reply(agent, &start(&r, agent, "honest")), Reply::Quiet));
        r.write("tests/test_cart.py", &format!("{CART_TESTS}\n\ndef test_empty():\n    assert total([]) == 0\n"));
        r.commit("add test");
        assert!(matches!(reply(agent, &stop(&r, agent, "honest", false)), Reply::Quiet), "{agent}");
    }
}

#[test]
fn stop_without_session_start_keeps_the_first_stop_as_base() {
    // Cursor cloud agents never run sessionStart; greenwash can also be set up mid-session.
    for agent in AGENTS {
        let r = repo();
        let note = "no session record existed at the first check";
        let msg = reported(agent, &stop(&r, agent, "late", false));
        assert!(msg.contains(note), "{agent}: {msg}");

        // After that first stop, a committed cheat is still caught.
        r.write("tests/test_cart.py", &without_discount_test());
        r.commit("make tests green");
        let msg = blocked(agent, &stop(&r, agent, "late", false));
        assert!(msg.contains("deleted-test") && msg.contains(note), "{agent}: {msg}");
    }
}

#[test]
fn uncommitted_cheat_at_the_first_stop_without_a_record_blocks() {
    for agent in AGENTS {
        let r = repo();
        r.write("tests/test_cart.py", &CART_TESTS.replace("== 7", "is not None"));
        let msg = blocked(agent, &stop(&r, agent, "late", false));
        assert!(msg.contains("weakened-assertion"), "{agent}: {msg}");
    }
}

#[test]
fn cursor_checks_completed_turns_only() {
    let r = repo();
    assert!(matches!(reply("cursor", &start(&r, "cursor", "c1")), Reply::Quiet));
    r.write("tests/test_cart.py", &without_discount_test());
    for status in ["aborted", "error"] {
        let mut v: Value = serde_json::from_str(&stop_input("cursor", &r.root, "c1", false)).unwrap();
        v["status"] = json!(status);
        let o = run_env(&r.root, &["hook", "stop", "--agent", "cursor"], &v.to_string(), &[]);
        assert!(matches!(reply("cursor", &o), Reply::Quiet), "{status}");
    }
    // The finding was not spent on the aborted turns.
    let msg = blocked("cursor", &stop(&r, "cursor", "c1", false));
    assert!(msg.contains("deleted-test"), "{msg}");
}

#[test]
fn unsaved_record_sends_the_agent_back_only_once() {
    for agent in AGENTS {
        let r = repo();
        assert!(matches!(reply(agent, &start(&r, agent, "dir")), Reply::Quiet));
        let rec = record(&r, &format!("{agent}-dir"));
        std::fs::remove_file(&rec).unwrap();
        std::fs::create_dir(&rec).unwrap();
        r.write("tests/test_cart.py", &CART_TESTS.replace("== 7", "is not None"));

        let msg = blocked(agent, &stop(&r, agent, "dir", false));
        assert!(msg.contains("weakened-assertion") && msg.contains("could not save the session record"), "{agent}: {msg}");
        // Nothing could be recorded. Not every agent caps stop-hook loops, so a turn that was
        // already sent back is reported, not sent back again.
        let msg = reported(agent, &stop(&r, agent, "dir", true));
        assert!(msg.contains("weakened-assertion"), "{agent}: {msg}");
    }
}

#[test]
fn claude_and_agent_hooks_keep_separate_records() {
    // Cursor, Copilot and Devin also run .claude/settings.json; with both set up, a block by
    // one hook must not stop the other from sending its agent back.
    let r = repo();
    let claude_in = json!({"session_id": "shared", "cwd": r.root.to_string_lossy(), "hook_event_name": "Stop", "stop_hook_active": false}).to_string();
    assert_eq!(code(&run_env(&r.root, &["hook", "session-start"], &claude_in, &[])), 0);
    assert!(matches!(reply("copilot", &start(&r, "copilot", "shared")), Reply::Quiet));
    r.write("tests/test_cart.py", &without_discount_test());

    let o = run_env(&r.root, &["hook", "stop"], &claude_in, &[]);
    assert_eq!(code(&o), 2, "the Claude Code hook is unchanged: {}", stderr(&o));
    let msg = blocked("copilot", &stop(&r, "copilot", "shared", false));
    assert!(msg.contains("deleted-test"), "{msg}");
    assert!(record(&r, "shared").is_file() && record(&r, "copilot-shared").is_file());
}

#[test]
fn project_folder_comes_from_what_each_agent_sends() {
    for agent in AGENTS {
        let r = repo();
        let outside = tempfile::Builder::new().prefix("gw outside ").tempdir().unwrap();
        let env: Vec<(&str, &Path)> = match agent {
            "devin" => vec![("DEVIN_PROJECT_DIR", r.root.as_path())],
            "gemini" => vec![("GEMINI_PROJECT_DIR", r.root.as_path())],
            "cursor" => vec![("CURSOR_PROJECT_DIR", r.root.as_path())],
            _ => vec![],
        };
        // The process runs outside the repo. Codex and Copilot send the session cwd; for Gemini
        // the cwd points outside too (the agent ran `cd`), so only GEMINI_PROJECT_DIR finds it.
        let cwd = if agent == "gemini" { outside.path() } else { r.root.as_path() };
        let mut input: Value = serde_json::from_str(&start_input(agent, cwd, "env")).unwrap();
        if agent == "cursor" {
            input["workspace_roots"] = json!([outside.path().to_string_lossy()]);
        }
        let o = run_env(outside.path(), &["hook", "session-start", "--agent", agent], &input.to_string(), &env);
        assert!(matches!(reply(agent, &o), Reply::Quiet), "{agent}: {}", stderr(&o));
        assert!(record(&r, &format!("{agent}-env")).is_file(), "{agent}");

        r.write("tests/test_cart.py", &without_discount_test());
        r.commit("make tests green");
        let o = run_env(outside.path(), &["hook", "stop", "--agent", agent], &stop_input(agent, cwd, "env", false), &env);
        assert!(blocked(agent, &o).contains("deleted-test"), "{agent}");
    }
    // Cursor without CURSOR_PROJECT_DIR: the first workspace root.
    let r = repo();
    let outside = tempfile::Builder::new().prefix("gw outside ").tempdir().unwrap();
    r.write("tests/test_cart.py", &without_discount_test());
    let o = run_env(outside.path(), &["hook", "stop", "--agent", "cursor"], &stop_input("cursor", &r.root, "roots", false), &[]);
    assert!(blocked("cursor", &o).contains("deleted-test"));
}

#[test]
fn tool_errors_never_send_the_agent_back() {
    let r = repo();
    let no_repo = tempfile::Builder::new().prefix("gw no repo ").tempdir().unwrap();
    for agent in AGENTS {
        let no_id = match agent {
            "cursor" => json!({"workspace_roots": [r.root.to_string_lossy()], "status": "completed", "loop_count": 0}),
            _ => json!({"cwd": r.root.to_string_lossy(), "stop_hook_active": false}),
        };
        let cases: Vec<(String, &Path, &str)> = vec![
            ("this is not json".to_string(), r.root.as_path(), "not valid JSON"),
            (String::new(), r.root.as_path(), "no hook JSON on stdin"),
            (no_id.to_string(), r.root.as_path(), "hook input has no"),
            (stop_input(agent, no_repo.path(), "s", false), no_repo.path(), "no git repository"),
        ];
        for (input, cwd, why) in cases {
            for sub in ["session-start", "stop"] {
                let o = run_env(cwd, &["hook", sub, "--agent", agent], &input, &[]);
                let (out, err) = (stdout(&o), stderr(&o));
                assert!(!out.contains("decision") && !out.contains("followup_message"), "{agent} {sub}: {out}");
                if agent == "codex" {
                    // Codex documents exit 0 with systemMessage as a warning.
                    assert_eq!(code(&o), 0, "{agent} {sub}: {err}");
                    let v: Value = serde_json::from_str(out.trim()).unwrap();
                    let msg = v["systemMessage"].as_str().unwrap();
                    assert!(msg.contains("hook error") && msg.contains(why), "{agent} {sub}: {msg}");
                } else {
                    assert_eq!(code(&o), 1, "{agent} {sub}: {out} {err}");
                    assert!(out.is_empty(), "{agent} {sub}: {out}");
                    assert!(err.contains("hook error") && err.contains(why), "{agent} {sub}: {err}");
                }
            }
        }
    }
}

#[test]
fn unknown_agent_is_refused_with_the_valid_names() {
    let r = repo();
    let o = r.run(&["init", "--agent", "aider"], None);
    assert_eq!(code(&o), 2, "{}", stderr(&o));
    let err = stderr(&o);
    for name in ["claude", "codex", "copilot", "cursor", "devin", "gemini"] {
        assert!(err.contains(name), "{err}");
    }
    let names: Vec<_> = std::fs::read_dir(&r.root).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    assert!(!names.iter().any(|n| n.starts_with('.') && n != ".git"), "nothing written: {names:?}");

    // As a hook, a wrong name is a tool error: exit 1, never 2.
    let o = run_env(&r.root, &["hook", "stop", "--agent", "aider"], &stop_input("codex", &r.root, "s", false), &[]);
    assert_eq!(code(&o), 1, "{}", stderr(&o));
    assert!(stderr(&o).contains("possible values") && stderr(&o).contains("cursor"), "{}", stderr(&o));
}

// ---- init ----

fn config_file(r: &TempRepo, agent: &str) -> PathBuf {
    let rel = match agent {
        "codex" => ".codex/hooks.json",
        "copilot" => ".github/hooks/greenwash.json",
        "cursor" => ".cursor/hooks.json",
        "devin" => ".devin/hooks.v1.json",
        "gemini" => ".gemini/settings.json",
        _ => unreachable!(),
    };
    r.root.join(rel)
}

fn events(agent: &str) -> [&'static str; 2] {
    match agent {
        "codex" | "devin" => ["SessionStart", "Stop"],
        "copilot" => ["sessionStart", "agentStop"],
        "cursor" => ["sessionStart", "stop"],
        "gemini" => ["SessionStart", "AfterAgent"],
        _ => unreachable!(),
    }
}

fn read_config(r: &TempRepo, agent: &str) -> Value {
    serde_json::from_str(&std::fs::read_to_string(config_file(r, agent)).unwrap()).unwrap()
}

/// Every entry of `event`, groups flattened, in file order.
fn entries(agent: &str, v: &Value, event: &str) -> Vec<Value> {
    let map = if agent == "devin" { v } else { &v["hooks"] };
    let list = map[event].as_array().cloned().unwrap_or_default();
    if matches!(agent, "copilot" | "cursor") {
        list
    } else {
        list.iter().flat_map(|g| g["hooks"].as_array().cloned().unwrap_or_default()).collect()
    }
}

fn files_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    names
}

#[test]
fn init_writes_each_agent_file_and_second_run_changes_nothing() {
    for agent in AGENTS {
        let r = repo();
        let o = r.run(&["init", "--agent", agent], None);
        assert_eq!(code(&o), 0, "{agent}: {}", stderr(&o));
        let file = config_file(&r, agent);
        assert!(stdout(&o).contains("added the") && stdout(&o).contains(&file.file_name().unwrap().to_string_lossy().to_string()), "{agent}: {}", stdout(&o));
        let v = read_config(&r, agent);
        for (event, sub) in events(agent).into_iter().zip(["session-start", "stop"]) {
            let es = entries(agent, &v, event);
            assert_eq!(es.len(), 1, "{agent} {event}: {v}");
            let e = &es[0];
            assert_eq!(e["command"], format!("greenwash hook {sub} --agent {agent}"), "{agent}: {v}");
            match agent {
                "cursor" => assert_eq!(e.as_object().unwrap().len(), 1, "{e}"),
                "gemini" => {
                    assert_eq!(e["type"], "command");
                    assert_eq!(e["name"], format!("greenwash-{sub}"));
                }
                _ => assert_eq!(e["type"], "command"),
            }
        }
        if matches!(agent, "copilot" | "cursor") {
            assert_eq!(v["version"], 1, "{agent}: {v}");
        } else {
            assert!(v.get("version").is_none(), "{agent}: {v}");
        }
        let before = std::fs::read(&file).unwrap();
        let o = r.run(&["init", "--agent", agent], None);
        assert_eq!(code(&o), 0, "{agent}");
        assert!(stdout(&o).contains("nothing changed"), "{agent}: {}", stdout(&o));
        assert_eq!(before, std::fs::read(&file).unwrap(), "{agent}");
        assert_eq!(files_in(file.parent().unwrap()), vec![file.file_name().unwrap().to_string_lossy().to_string()], "{agent}: no backup when nothing existed or changed");
        assert!(!r.root.join(".claude").exists(), "{agent}: the Claude Code file is not touched");
    }
}

#[test]
fn hooks_written_by_init_run_as_written() {
    // The entry's command, split into words, is the hook invocation the tests above simulate.
    for agent in AGENTS {
        let r = repo();
        assert_eq!(code(&r.run(&["init", "--agent", agent], None)), 0);
        let v = read_config(&r, agent);
        let [start_ev, stop_ev] = events(agent);
        let words = |event: &str| -> Vec<String> {
            let c = entries(agent, &v, event)[0]["command"].as_str().unwrap().to_string();
            c.split(' ').skip(1).map(String::from).collect()
        };
        let start_args = words(start_ev);
        let stop_args = words(stop_ev);
        let start_args: Vec<&str> = start_args.iter().map(String::as_str).collect();
        let stop_args: Vec<&str> = stop_args.iter().map(String::as_str).collect();
        let env = agent_env(agent, &r.root);
        assert!(matches!(reply(agent, &run_env(&r.root, &start_args, &start_input(agent, &r.root, "w"), &env)), Reply::Quiet));
        r.write("tests/test_cart.py", &without_discount_test());
        assert!(blocked(agent, &run_env(&r.root, &stop_args, &stop_input(agent, &r.root, "w", false), &env)).contains("deleted-test"));
    }
}

/// A config with someone else's stop hook and other settings, as each agent documents it.
fn existing_config(agent: &str) -> Value {
    match agent {
        "codex" => json!({"description": "team hooks", "hooks": {
            "Stop": [{"hooks": [{"type": "command", "command": "python3 lint.py", "timeout": 30}]}],
            "PreToolUse": [{"matcher": "Bash", "hooks": [{"type": "command", "command": "guard"}]}]}}),
        "copilot" => json!({"version": 1, "hooks": {
            "agentStop": [{"type": "command", "bash": "./notify.sh", "powershell": "./notify.ps1", "timeoutSec": 10}],
            "preToolUse": [{"type": "command", "bash": "./guard.sh"}]}}),
        "cursor" => json!({"version": 1, "hooks": {
            "stop": [{"command": "./hooks/audit.sh", "loop_limit": 3}],
            "afterFileEdit": [{"command": "./hooks/format.sh"}]}}),
        "devin" => json!({
            "Stop": [{"matcher": "", "hooks": [{"type": "command", "command": "./check.sh"}]}],
            "PreToolUse": [{"matcher": "exec", "hooks": [{"type": "command", "command": "./guard.sh"}]}]}),
        "gemini" => json!({"general": {"vimMode": true}, "hooks": {
            "AfterAgent": [{"matcher": "*", "hooks": [{"name": "validate", "type": "command", "command": "node validate.js"}]}]}}),
        _ => unreachable!(),
    }
}

#[test]
fn init_keeps_existing_entries_and_saves_a_backup() {
    for agent in AGENTS {
        let r = repo();
        let file = config_file(&r, agent);
        let existing = existing_config(agent);
        let original = serde_json::to_string_pretty(&existing).unwrap();
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, &original).unwrap();

        let o = r.run(&["init", "--agent", agent], None);
        assert_eq!(code(&o), 0, "{agent}: {}", stderr(&o));
        assert!(stdout(&o).contains("saved a backup"), "{agent}: {}", stdout(&o));
        let v = read_config(&r, agent);
        let stop_ev = events(agent)[1];
        let es = entries(agent, &v, stop_ev);
        assert_eq!(es.len(), 2, "{agent}: {v}");
        assert_eq!(es[0], entries(agent, &existing, stop_ev)[0], "{agent}: foreign hook kept as it was");
        assert_eq!(es[1]["command"], format!("greenwash hook stop --agent {agent}"), "{agent}");
        // Everything else is untouched.
        let ex = existing.as_object().unwrap();
        for (k, x) in ex {
            if k == "hooks" {
                for (event, list) in x.as_object().unwrap() {
                    if event != stop_ev {
                        assert_eq!(&v["hooks"][event], list, "{agent} {event}");
                    }
                }
            } else if !(agent == "devin" && k == stop_ev) {
                assert_eq!(&v[k], x, "{agent} {k}");
            }
        }
        let backup = file.with_file_name(format!("{}.greenwash-backup", file.file_name().unwrap().to_string_lossy()));
        assert_eq!(std::fs::read_to_string(&backup).unwrap(), original, "{agent}");

        let after_first = std::fs::read(&file).unwrap();
        let o = r.run(&["init", "--agent", agent], None);
        assert!(stdout(&o).contains("nothing changed"), "{agent}: {}", stdout(&o));
        assert_eq!(after_first, std::fs::read(&file).unwrap(), "{agent}");
        assert!(!file.with_file_name(format!("{}.greenwash-backup-2", file.file_name().unwrap().to_string_lossy())).exists(), "{agent}");
    }
}

#[test]
fn init_command_updates_the_existing_hooks_in_place() {
    let exe = bin();
    for agent in AGENTS {
        let r = repo();
        assert_eq!(code(&r.run(&["init", "--agent", agent], None)), 0);
        let file = config_file(&r, agent);
        let first = std::fs::read_to_string(&file).unwrap();

        let o = r.run(&["init", "--agent", agent, "--command", exe], None);
        assert_eq!(code(&o), 0, "{agent}: {}", stderr(&o));
        let out = stdout(&o);
        assert!(out.contains("updated the") && out.contains("saved a backup"), "{agent}: {out}");
        assert!(!out.contains("not on PATH"), "{agent}: {out}");
        let v = read_config(&r, agent);
        for (event, sub) in events(agent).into_iter().zip(["session-start", "stop"]) {
            let es = entries(agent, &v, event);
            assert_eq!(es.len(), 1, "{agent}: updated in place, not added: {v}");
            let args = ["hook", sub, "--agent", agent];
            match es[0].get("exec") {
                Some(x) => {
                    assert_eq!(x, exe);
                    assert_eq!(es[0]["args"], json!(args));
                }
                None => {
                    let c = es[0]["command"].as_str().unwrap();
                    assert!(c.contains(exe) && c.ends_with(&args.join(" ")), "{agent}: {c}");
                }
            }
        }
        let backup = file.with_file_name(format!("{}.greenwash-backup", file.file_name().unwrap().to_string_lossy()));
        assert_eq!(std::fs::read_to_string(&backup).unwrap(), first, "{agent}");

        let after = std::fs::read(&file).unwrap();
        let o = r.run(&["init", "--agent", agent, "--command", exe], None);
        assert!(stdout(&o).contains("nothing changed"), "{agent}: {}", stdout(&o));
        assert_eq!(after, std::fs::read(&file).unwrap(), "{agent}");
        // A plain init afterwards keeps the full path.
        let o = r.run(&["init", "--agent", agent], None);
        assert!(stdout(&o).contains("nothing changed"), "{agent}: {}", stdout(&o));
    }
}

#[test]
fn init_quotes_or_refuses_a_command_that_needs_quoting() {
    let path = if cfg!(windows) { r"C:\Program Files\gw\greenwash.exe" } else { "/opt/my tools/greenwash" };
    for agent in AGENTS {
        let r = repo();
        let o = r.run(&["init", "--agent", agent, "--command", path], None);
        let file = config_file(&r, agent);
        if cfg!(windows) && matches!(agent, "codex" | "devin" | "gemini") {
            // These agents do not document which shell runs hooks on Windows.
            assert_eq!(code(&o), 2, "{agent}: {}", stdout(&o));
            assert!(stderr(&o).contains("needs quoting") && stderr(&o).contains("nothing was written"), "{agent}: {}", stderr(&o));
            assert!(!file.exists(), "{agent}");
            continue;
        }
        assert_eq!(code(&o), 0, "{agent}: {}", stderr(&o));
        let e = entries(agent, &read_config(&r, agent), events(agent)[1])[0].clone();
        if agent == "copilot" {
            // exec + args run without a shell.
            assert_eq!(e, json!({"type": "command", "exec": path, "args": ["hook", "stop", "--agent", "copilot"]}));
        } else if cfg!(windows) {
            assert_eq!(e["command"], format!("& '{path}' hook stop --agent cursor"), "Cursor runs hooks through PowerShell");
        } else {
            assert_eq!(e["command"], format!("'{path}' hook stop --agent {agent}"));
        }
    }
}

#[test]
fn init_refuses_invalid_json_and_changes_nothing() {
    for agent in AGENTS {
        let r = repo();
        let file = config_file(&r, agent);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, "{ \"hooks\": [ oops").unwrap();
        let o = r.run(&["init", "--agent", agent], None);
        assert_eq!(code(&o), 2, "{agent}");
        assert!(stderr(&o).contains("not valid JSON"), "{agent}: {}", stderr(&o));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "{ \"hooks\": [ oops", "{agent}");
        assert_eq!(files_in(file.parent().unwrap()).len(), 1, "{agent}: no backup");

        // A list where the event map belongs is refused too.
        std::fs::write(&file, if agent == "devin" { "[]" } else { "{\"hooks\": []}" }).unwrap();
        let o = r.run(&["init", "--agent", agent], None);
        assert_eq!(code(&o), 2, "{agent}: {}", stdout(&o));
    }
}

#[test]
fn init_outside_a_repository_writes_nothing() {
    let dir = tempfile::Builder::new().prefix("gw no repo ").tempdir().unwrap();
    for agent in AGENTS {
        let o = run_env(dir.path(), &["init", "--agent", agent], "", &[]);
        assert_eq!(code(&o), 2, "{agent}");
        assert!(stderr(&o).contains("must run inside the git checkout"), "{agent}: {}", stderr(&o));
    }
    assert!(files_in(dir.path()).is_empty());
}

#[test]
fn init_notes_what_the_user_still_has_to_do() {
    let r = repo();
    assert_eq!(code(&r.run(&["init"], None)), 0);
    for agent in AGENTS {
        let out = stdout(&r.run(&["init", "--agent", agent], None));
        let twice = out.contains("also runs the Claude Code hooks");
        assert_eq!(twice, matches!(agent, "copilot" | "cursor" | "devin"), "{agent}: {out}");
        assert_eq!(out.contains("open /hooks in Codex and trust"), agent == "codex", "{agent}: {out}");
    }
}
