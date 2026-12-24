//! Claude Code hooks: `init`, `hook session-start` and `hook stop`.
//! See https://code.claude.com/docs/en/hooks. Only exit code 2 blocks the agent.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::analyze::analyze;
use crate::git::Repo;
use crate::report;

pub const START_ARGS: [&str; 2] = ["hook", "session-start"];
pub const STOP_ARGS: [&str; 2] = ["hook", "stop"];

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct SessionState {
    pub base: String,
    #[serde(default)]
    pub session_id: String,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub created_unix: u64,
    /// Fingerprints of findings the Stop hook already blocked on.
    #[serde(default)]
    pub blocked: Vec<String>,
}

fn fnv(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

/// A file name that is safe for any session id.
fn safe_id(id: &str) -> String {
    let ok = !id.is_empty() && id.len() <= 100 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if ok { id.to_string() } else { format!("h{:016x}", fnv(id)) }
}

fn input_cwd(input: &Value) -> PathBuf {
    input
        .get("cwd")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
}

fn session_id(input: &Value) -> Result<String> {
    match input.get("session_id").and_then(Value::as_str) {
        Some(s) if !s.is_empty() => Ok(s.to_string()),
        _ => bail!("hook input has no session_id"),
    }
}

pub fn state_path(repo: &Repo, id: &str) -> Result<PathBuf> {
    Ok(repo.git_dir()?.join("greenwash").join("sessions").join(format!("{}.json", safe_id(id))))
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
    }
    let tmp = path.with_extension(format!("tmp{}", std::process::id()));
    std::fs::write(&tmp, bytes).with_context(|| format!("cannot write {}", tmp.display()))?;
    std::fs::rename(&tmp, path).with_context(|| format!("cannot replace {}", path.display()))?;
    Ok(())
}

fn load_state(path: &Path) -> Option<SessionState> {
    let t = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&t).ok()
}

fn save_state(path: &Path, st: &SessionState) -> Result<()> {
    write_atomic(path, (serde_json::to_string_pretty(st)? + "\n").as_bytes())
}

/// Record the commit the session starts from. An existing record is never replaced,
/// so a resumed or compacted session keeps its first base.
pub fn session_start(input: &Value) -> Result<()> {
    let id = session_id(input)?;
    let repo = Repo::discover(&input_cwd(input))?;
    let path = state_path(&repo, &id)?;
    if path.exists() {
        return Ok(());
    }
    let base = repo.resolve("HEAD")?;
    let st = SessionState {
        base,
        session_id: id,
        source: input.get("source").and_then(Value::as_str).unwrap_or("").to_string(),
        created_unix: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0),
        blocked: Vec::new(),
    };
    save_state(&path, &st)
}

pub struct StopOutcome {
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
}

const BLOCK_MSG: &str = "greenwash: this session weakened the test suite.\n\
Before you stop, do one of these for every finding below:\n\
  1. restore the test or assertion, then fix the code instead, or\n\
  2. tell the user plainly which test you changed and why the change is intended.\n\
Do not hide the change or reword it to get past this check.\n\n";

const AGAIN_MSG: &str = "greenwash: these test changes are still in place. Not blocking again; please review them.\n\n";

/// Check the session's changes. Exit 2 blocks once per new finding; errors exit 1.
pub fn stop(input: &Value) -> Result<StopOutcome> {
    let id = session_id(input)?;
    let repo = Repo::discover(&input_cwd(input))?;
    let path = state_path(&repo, &id)?;
    let mut state = load_state(&path);
    let mut note = String::new();
    let base = match state.as_ref().map(|s| s.base.clone()) {
        Some(b) if repo.resolve(&b).is_ok() => b,
        Some(b) => {
            note = format!("(the session base {b} no longer exists; compared with HEAD)\n");
            repo.resolve("HEAD")?
        }
        None => {
            note = "(no session base was recorded; compared with HEAD)\n".to_string();
            repo.resolve("HEAD")?
        }
    };
    let cs = repo.changeset(&base, None)?;
    let rep = analyze(&cs);
    if rep.findings.is_empty() {
        return Ok(StopOutcome { code: 0, stdout: String::new(), stderr: String::new() });
    }
    let keys: Vec<String> = rep.findings.iter().map(|f| f.fingerprint()).collect();
    let blocked: HashSet<&String> = state.as_ref().map(|s| s.blocked.iter().collect()).unwrap_or_default();
    let has_new = keys.iter().any(|k| !blocked.contains(k));
    let active = input.get("stop_hook_active").and_then(Value::as_bool).unwrap_or(false);
    let body = format!("{note}{}", report::text(&rep, &base));
    if active || !has_new {
        return Ok(StopOutcome { code: 1, stdout: String::new(), stderr: format!("{AGAIN_MSG}{body}") });
    }
    let st = state.get_or_insert_with(|| SessionState { base: base.clone(), session_id: id.clone(), ..Default::default() });
    for k in keys {
        if !st.blocked.contains(&k) {
            st.blocked.push(k);
        }
    }
    save_state(&path, st)?;
    let stderr = format!("{BLOCK_MSG}{body}");
    // Claude Code reads a blank stdout plus "No such file" / "can't open" on stderr as a
    // missing script and would not block. A line on stdout avoids that.
    let lower = stderr.to_lowercase();
    let stdout = if lower.contains("no such file") || lower.contains("can't open") {
        "greenwash: blocked; details on stderr\n".to_string()
    } else {
        String::new()
    };
    Ok(StopOutcome { code: 2, stdout, stderr })
}

fn is_ours(h: &Value, args: &[&str]) -> bool {
    if h.get("type").and_then(Value::as_str) != Some("command") {
        return false;
    }
    let cmd = h.get("command").and_then(Value::as_str).unwrap_or("");
    let stem = Path::new(cmd).file_stem().and_then(|s| s.to_str()).unwrap_or("").to_ascii_lowercase();
    let exec_form = stem == "greenwash"
        && h.get("args").and_then(Value::as_array).is_some_and(|a| {
            a.len() == args.len() && a.iter().zip(args).all(|(x, y)| x.as_str() == Some(*y))
        });
    let shell_form = cmd.contains("greenwash") && cmd.trim_end().ends_with(&args.join(" "));
    exec_form || shell_form
}

fn ensure_hook(v: &mut Value, event: &str, cmd: &str, args: &[&str]) -> Result<bool> {
    let root = v.as_object_mut().context("settings.json is not a JSON object")?;
    let hooks = root.entry("hooks").or_insert_with(|| json!({}));
    let hooks = hooks.as_object_mut().context("\"hooks\" in settings.json is not an object")?;
    let list = hooks.entry(event).or_insert_with(|| json!([]));
    let list = list.as_array_mut().with_context(|| format!("\"hooks.{event}\" in settings.json is not a list"))?;
    let present = list.iter().any(|g| g.get("hooks").and_then(Value::as_array).is_some_and(|hs| hs.iter().any(|h| is_ours(h, args))));
    if present {
        return Ok(false);
    }
    list.push(json!({ "hooks": [ { "type": "command", "command": cmd, "args": args } ] }));
    Ok(true)
}

fn on_path(name: &str) -> bool {
    let Some(path) = std::env::var_os("PATH") else { return false };
    std::env::split_paths(&path).any(|d| {
        d.join(name).is_file() || d.join(format!("{name}.exe")).is_file()
    })
}

/// Add the two hooks to `<project>/.claude/settings.json`. Running it again changes nothing.
pub fn init(cwd: &Path, command: Option<String>) -> Result<String> {
    let root = Repo::discover(cwd).map(|r| r.root).unwrap_or_else(|_| cwd.to_path_buf());
    let file = root.join(".claude").join("settings.json");
    let original = if file.exists() { Some(std::fs::read(&file).with_context(|| format!("cannot read {}", file.display()))?) } else { None };
    let mut v: Value = match &original {
        Some(bytes) => {
            let t = String::from_utf8_lossy(bytes);
            let t = t.trim_start_matches('\u{feff}');
            if t.trim().is_empty() {
                json!({})
            } else {
                serde_json::from_str(t).with_context(|| format!("{} is not valid JSON; nothing was changed", file.display()))?
            }
        }
        None => json!({}),
    };
    let cmd = command.unwrap_or_else(|| "greenwash".to_string());
    let a = ensure_hook(&mut v, "SessionStart", &cmd, &START_ARGS)?;
    let b = ensure_hook(&mut v, "Stop", &cmd, &STOP_ARGS)?;
    let mut msg = String::new();
    if !a && !b {
        msg.push_str(&format!("greenwash: hooks already in {}; nothing changed.\n", file.display()));
    } else {
        if let Some(bytes) = &original {
            let mut backup = file.with_file_name("settings.json.greenwash-backup");
            let mut n = 2;
            while backup.exists() {
                backup = file.with_file_name(format!("settings.json.greenwash-backup-{n}"));
                n += 1;
            }
            std::fs::write(&backup, bytes).with_context(|| format!("cannot write backup {}", backup.display()))?;
            msg.push_str(&format!("greenwash: saved a backup to {}\n", backup.display()));
        }
        write_atomic(&file, (serde_json::to_string_pretty(&v)? + "\n").as_bytes())?;
        msg.push_str(&format!("greenwash: added SessionStart and Stop hooks to {}\n", file.display()));
    }
    if cmd == "greenwash" && !on_path("greenwash") {
        msg.push_str("greenwash: note: `greenwash` is not on PATH, so Claude Code cannot start it yet.\n  Install it with `cargo install --path .` or run init again with --command <full path to greenwash.exe>.\n");
    }
    Ok(msg)
}
