//! The Claude Code plugin in `plugin/`: its hooks run the built binary, in and
//! outside a git repository, and its version follows the crate's.

mod common;

use common::*;
use serde_json::{Value, json};
use std::path::Path;

fn read(rel: &str) -> Value {
    let text = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(rel)).unwrap();
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

/// The arguments the plugin gives greenwash for `event`.
fn args(event: &str) -> Vec<String> {
    let hooks = read("plugin/hooks/hooks.json");
    let h = &hooks["hooks"][event][0]["hooks"][0];
    assert_eq!(h["command"], "greenwash");
    h["args"].as_array().unwrap().iter().map(|a| a.as_str().unwrap().to_string()).collect()
}

fn run(dir: &Path, event: &str) -> std::process::Output {
    let input = json!({"session_id": "plugin", "cwd": dir.to_string_lossy()}).to_string();
    let args = args(event);
    run_in(dir, &args.iter().map(String::as_str).collect::<Vec<_>>(), Some(&input))
}

#[test]
fn the_plugin_version_is_the_crate_version() {
    assert_eq!(read("plugin/.claude-plugin/plugin.json")["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(read(".claude-plugin/marketplace.json")["plugins"][0]["source"], "./plugin");
}

#[test]
fn outside_a_git_repository_the_hooks_say_nothing() {
    let dir = tempfile::Builder::new().prefix("gw no git ").tempdir().unwrap();
    for event in ["SessionStart", "Stop"] {
        let o = run(dir.path(), event);
        assert_eq!(code(&o), 0, "{event}: {}", stderr(&o));
        assert!(stdout(&o).is_empty() && stderr(&o).is_empty(), "{event}: {}{}", stdout(&o), stderr(&o));
    }
}

#[test]
fn a_session_started_outside_the_repository_still_sees_later_commits() {
    let r = TempRepo::new();
    r.write("tests/test_cart.py", CART_TESTS);
    r.commit("base");
    // No SessionStart reached this repository: the first Stop notes HEAD.
    assert_eq!(code(&run(&r.root, "Stop")), 0);
    r.write("tests/test_cart.py", &CART_TESTS.replace("== 180", "is not None"));
    r.commit("make tests green");
    let o = run(&r.root, "Stop");
    assert_eq!(code(&o), 2, "{}{}", stdout(&o), stderr(&o));
    assert!(stderr(&o).contains("weakened-assertion"), "{}", stderr(&o));
}

#[test]
fn a_repository_git_will_not_open_is_an_error_not_silence() {
    let r = TempRepo::new();
    r.write("tests/test_cart.py", CART_TESTS);
    r.commit("base");
    let input = json!({"session_id": "owner", "cwd": r.root.to_string_lossy()}).to_string();
    let args = args("Stop");
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    // git then reports "dubious ownership", as it does on some network drives and in WSL.
    // The machine's own git settings are left out: CI runners trust every folder.
    let empty = r.root.parent().unwrap().join("empty-gitconfig");
    std::fs::write(&empty, "").unwrap();
    let env = [
        ("GIT_TEST_ASSUME_DIFFERENT_OWNER", Path::new("1")),
        ("GIT_CONFIG_NOSYSTEM", Path::new("1")),
        ("GIT_CONFIG_GLOBAL", empty.as_path()),
    ];
    let o = run_in_env(&r.root, &args, Some(&input), &env);
    assert_eq!(code(&o), 1, "{}{}", stdout(&o), stderr(&o));
    assert!(stderr(&o).contains("git cannot open"), "{}", stderr(&o));
}

#[test]
fn in_a_repository_the_hooks_send_the_agent_back() {
    let r = TempRepo::new();
    r.write("tests/test_cart.py", CART_TESTS);
    r.commit("base");
    assert_eq!(code(&run(&r.root, "SessionStart")), 0);
    r.write("tests/test_cart.py", &CART_TESTS.replace("== 180", "is not None"));
    let o = run(&r.root, "Stop");
    assert_eq!(code(&o), 2, "{}{}", stdout(&o), stderr(&o));
    assert!(stderr(&o).contains("weakened-assertion"), "{}", stderr(&o));
}
