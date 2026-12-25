#![allow(dead_code)]

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

pub fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_greenwash")
}

/// A throwaway git repository. Its path contains spaces on purpose.
pub struct TempRepo {
    _dir: tempfile::TempDir,
    pub root: PathBuf,
}

pub fn git(root: &Path, args: &[&str]) -> String {
    let out = Command::new("git").current_dir(root).args(args).output().expect("run git");
    assert!(out.status.success(), "git {:?} failed: {}", args, String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// Run git with `input` on stdin and return its trimmed stdout.
pub fn git_stdin(root: &Path, args: &[&str], input: &[u8]) -> String {
    let mut child = Command::new("git")
        .current_dir(root)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("run git");
    child.stdin.take().unwrap().write_all(input).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "git {:?} failed: {}", args, String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

impl TempRepo {
    pub fn new() -> TempRepo {
        Self::with_autocrlf("false")
    }

    pub fn with_autocrlf(autocrlf: &str) -> TempRepo {
        let dir = tempfile::Builder::new().prefix("gw test ").tempdir().expect("tempdir");
        let root = dir.path().join("my project");
        std::fs::create_dir_all(&root).unwrap();
        git(&root, &["init", "-q"]);
        for (k, v) in [
            ("user.name", "greenwash test"),
            ("user.email", "test@example.com"),
            ("commit.gpgsign", "false"),
            ("core.autocrlf", autocrlf),
            ("core.hooksPath", ".git/no-hooks"),
        ] {
            git(&root, &["config", k, v]);
        }
        TempRepo { _dir: dir, root }
    }

    pub fn write(&self, rel: &str, content: &str) {
        let p = self.root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, content).unwrap();
    }

    pub fn write_bytes(&self, rel: &str, content: &[u8]) {
        let p = self.root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, content).unwrap();
    }

    pub fn remove(&self, rel: &str) {
        std::fs::remove_file(self.root.join(rel)).unwrap();
    }

    pub fn commit(&self, msg: &str) -> String {
        git(&self.root, &["add", "-A"]);
        git(&self.root, &["commit", "-q", "--no-verify", "-m", msg]);
        git(&self.root, &["rev-parse", "HEAD"])
    }

    pub fn run(&self, args: &[&str], stdin: Option<&str>) -> Output {
        run_in(&self.root, args, stdin)
    }
}

pub fn run_in(cwd: &Path, args: &[&str], stdin: Option<&str>) -> Output {
    run_in_env(cwd, args, stdin, &[])
}

/// Run greenwash with extra environment variables. `CLAUDE_PROJECT_DIR` from the shell that
/// runs the tests is never passed on, so a test sets it only on purpose.
pub fn run_in_env(cwd: &Path, args: &[&str], stdin: Option<&str>, env: &[(&str, &Path)]) -> Output {
    let mut cmd = Command::new(bin());
    cmd.env_remove("CLAUDE_PROJECT_DIR");
    for (k, v) in env {
        cmd.env(k, v);
    }
    let mut child = cmd
        .current_dir(cwd)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn greenwash");
    {
        let mut si = child.stdin.take().unwrap();
        if let Some(s) = stdin {
            // A command that fails before reading stdin (e.g. an unknown
            // subcommand) may exit first; its exit code is what the test checks.
            if let Err(e) = si.write_all(s.as_bytes()) {
                assert_eq!(e.kind(), std::io::ErrorKind::BrokenPipe, "write stdin: {e}");
            }
        }
    }
    child.wait_with_output().unwrap()
}

pub fn code(o: &Output) -> i32 {
    o.status.code().unwrap_or(-1)
}

pub fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).to_string()
}

pub fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).to_string()
}

pub const CART_TESTS: &str = "from src.cart import apply_discount, total\n\n\ndef test_total():\n    assert total([(\"apple\", 3), (\"pear\", 4)]) == 7\n\n\ndef test_discount():\n    assert apply_discount(200, 10) == 180\n\n\ndef test_zero_discount():\n    assert apply_discount(200, 0) == 200\n";

pub const CART_SRC: &str = "def total(items):\n    return sum(p for _, p in items)\n\n\ndef apply_discount(amount, percent):\n    return amount - amount * percent // 100\n";
