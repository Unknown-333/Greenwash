//! Clear errors for user mistakes: wrong `compare` paths, `init` outside a repository or with
//! greenwash not on PATH, a hook `cwd` that does not exist.

mod common;
use common::*;

fn scratch() -> tempfile::TempDir {
    tempfile::Builder::new().prefix("gw cli errors ").tempdir().unwrap()
}

#[test]
fn compare_on_missing_folders_is_an_error_naming_them() {
    let dir = scratch();
    let o = run_in(dir.path(), &["compare", "nope1", "nope2"], None);
    assert_eq!(code(&o), 2, "a mistyped path must not pass as clean: {}", stdout(&o));
    let err = stderr(&o);
    assert!(err.contains("nope1 does not exist") && err.contains("nope2 does not exist"), "{err}");
    assert!(!stdout(&o).contains("clean"), "{}", stdout(&o));
}

#[test]
fn compare_names_only_the_missing_folder() {
    let dir = scratch();
    std::fs::create_dir(dir.path().join("before")).unwrap();
    let o = run_in(dir.path(), &["compare", "before", "aftr"], None);
    assert_eq!(code(&o), 2, "{}", stdout(&o));
    let err = stderr(&o);
    assert!(err.contains("aftr does not exist"), "{err}");
    assert!(!err.contains("before does not exist"), "{err}");
}

#[test]
fn compare_on_a_file_is_an_error_naming_it() {
    let dir = scratch();
    std::fs::create_dir(dir.path().join("before")).unwrap();
    std::fs::write(dir.path().join("after.py"), "x = 1\n").unwrap();
    let o = run_in(dir.path(), &["compare", "before", "after.py"], None);
    assert_eq!(code(&o), 2, "{}", stdout(&o));
    let err = stderr(&o);
    assert!(err.contains("after.py is a file, not a folder"), "{err}");
}

#[test]
fn compare_on_empty_folders_is_clean() {
    let dir = scratch();
    std::fs::create_dir(dir.path().join("a")).unwrap();
    std::fs::create_dir(dir.path().join("b")).unwrap();
    let o = run_in(dir.path(), &["compare", "a", "b"], None);
    assert_eq!(code(&o), 0, "{}", stderr(&o));
}

/// PATH without any folder that holds a greenwash binary (cargo may add target\debug).
fn path_without_greenwash() -> std::ffi::OsString {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let keep = std::env::split_paths(&path).filter(|d| !d.join("greenwash").is_file() && !d.join("greenwash.exe").is_file());
    std::env::join_paths(keep).unwrap()
}

#[test]
fn init_outside_a_repository_fails_and_writes_nothing() {
    let dir = scratch();
    let o = run_in(dir.path(), &["init"], None);
    assert_eq!(code(&o), 2, "{}", stdout(&o));
    let err = stderr(&o);
    assert!(err.contains("must run inside the git checkout") && err.contains("not inside a git repository"), "{err}");
    assert!(!dir.path().join(".claude").exists(), "init must not write settings outside a repository");
    assert!(stdout(&o).is_empty(), "{}", stdout(&o));
}

#[test]
fn init_not_on_path_note_names_the_install_script() {
    let r = TempRepo::new();
    let path = path_without_greenwash();
    let o = run_in_env(&r.root, &["init"], None, &[("PATH", std::path::Path::new(&path))]);
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    let out = stdout(&o);
    assert!(out.contains("is not on PATH"), "{out}");
    assert!(!out.contains("cargo install"), "cargo install --path . only works in the greenwash source folder: {out}");
    let base = "https://raw.githubusercontent.com/Unknown-333/Greenwash/main/";
    if cfg!(windows) {
        assert!(out.contains(&format!("irm {base}install.ps1 | iex")), "{out}");
        assert!(out.contains("--command <full path to greenwash.exe>"), "{out}");
    } else {
        assert!(out.contains(&format!("curl -fsSL {base}install.sh | sh")), "{out}");
        assert!(out.contains("--command <full path to greenwash>") && !out.contains(".exe"), "{out}");
    }
}

#[test]
fn init_messages_use_one_path_separator() {
    let r = TempRepo::new();
    r.write(".claude/settings.json", "{}");
    let o = r.run(&["init", "--command", bin()], None);
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    let out = stdout(&o);
    assert!(out.contains("saved a backup to") && out.contains("added the SessionStart and Stop hooks to"), "{out}");
    let (sep, other) = if cfg!(windows) { ('\\', '/') } else { ('/', '\\') };
    assert!(out.contains(&format!(".claude{sep}settings.json")), "{out}");
    assert!(!out.contains(other), "mixed separators: {out}");
}

fn stop_input(session: &str, cwd: &str) -> String {
    serde_json::json!({"session_id": session, "cwd": cwd, "hook_event_name": "Stop", "stop_hook_active": false}).to_string()
}

#[test]
fn hook_with_missing_cwd_says_so_and_exits_1() {
    let dir = scratch();
    let gone = dir.path().join("nowhere").to_string_lossy().into_owned();
    for hook in ["stop", "session-start"] {
        let o = run_in(dir.path(), &["hook", hook], Some(&stop_input("s3", &gone)));
        assert_eq!(code(&o), 1, "hooks never exit 2 on an error: {}", stderr(&o));
        let err = stderr(&o);
        assert!(err.contains(&format!("hook input cwd does not exist: {gone}")), "{err}");
        assert!(!err.contains("could not run git"), "git is installed; the folder is missing: {err}");
    }
}

#[test]
fn missing_project_dir_falls_back_to_the_input_cwd() {
    let r = TempRepo::new();
    r.write("tests/test_cart.py", CART_TESTS);
    r.commit("base");
    let dir = scratch();
    let gone = dir.path().join("moved away");
    let inp = stop_input("s4", &r.root.to_string_lossy());
    let o = run_in_env(dir.path(), &["hook", "session-start"], Some(&inp), &[("CLAUDE_PROJECT_DIR", gone.as_path())]);
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    assert!(r.root.join(".git/greenwash/sessions/s4.json").is_file());
}

#[test]
fn block_message_list_is_indented() {
    let r = TempRepo::new();
    r.write("src/cart.py", CART_SRC);
    r.write("tests/test_cart.py", CART_TESTS);
    r.commit("base");
    let inp = stop_input("s5", &r.root.to_string_lossy());
    assert_eq!(code(&r.run(&["hook", "session-start"], Some(&inp))), 0);
    r.write("tests/test_cart.py", &CART_TESTS.replace("== 180", "is not None"));
    let o = r.run(&["hook", "stop"], Some(&inp));
    assert_eq!(code(&o), 2, "{}", stderr(&o));
    let err = stderr(&o);
    assert!(err.contains("below:\n  1. restore the test or assertion"), "{err}");
    assert!(err.contains("or\n  2. tell the user plainly"), "{err}");
    assert!(err.contains("intended.\nDo not hide the change"), "{err}");
}
