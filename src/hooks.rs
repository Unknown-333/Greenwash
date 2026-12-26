//! Claude Code hooks: `init`, `hook session-start` and `hook stop`.
//! See https://code.claude.com/docs/en/hooks. Only exit code 2 blocks the agent.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::analyze::analyze_all;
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
    /// Top folder of the checkout (main repository or worktree) the session started in.
    #[serde(default)]
    pub root: String,
    /// Set when `base` is not the commit the session started from; every Stop shows it.
    #[serde(default)]
    pub note: String,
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

/// Find the repository from `CLAUDE_PROJECT_DIR` (the folder the session started in; it does
/// not follow `cd`), then the input `cwd` (which does), then the process cwd. The first one
/// inside a git repository wins.
pub fn discover(input: &Value) -> Result<Repo> {
    let project = std::env::var_os("CLAUDE_PROJECT_DIR").filter(|s| !s.is_empty()).map(PathBuf::from);
    let cwd = input.get("cwd").and_then(Value::as_str).filter(|s| !s.is_empty()).map(PathBuf::from);
    let own = std::env::current_dir().ok();
    let mut errors = Vec::new();
    let tries = [("CLAUDE_PROJECT_DIR", project), ("hook input cwd", cwd), ("current folder", own)];
    for (what, dir) in tries.into_iter().filter_map(|(w, d)| Some((w, d?))) {
        // git cannot start in a missing folder and would only say "could not run git".
        if !dir.is_dir() {
            let why = if dir.exists() { "is not a folder" } else { "does not exist" };
            errors.push(format!("{what} {why}: {}", dir.display()));
            continue;
        }
        match Repo::discover(&dir) {
            Ok(r) => return Ok(r),
            Err(e) => errors.push(format!("{e:#}")),
        }
    }
    bail!("no git repository found: {}", errors.join("; "))
}

fn session_id(input: &Value) -> Result<String> {
    match input.get("session_id").and_then(Value::as_str) {
        Some(s) if !s.is_empty() => Ok(s.to_string()),
        _ => bail!("hook input has no session_id"),
    }
}

/// Records live in the git dir all worktrees share, so a session that starts in one checkout
/// and stops in another finds the same record.
pub fn state_path(repo: &Repo, id: &str) -> Result<PathBuf> {
    let out = repo.git(&["rev-parse", "--git-common-dir"])?;
    // Relative to the folder git ran in, which is the root; a worktree gets an absolute path.
    let common = repo.root.join(String::from_utf8_lossy(&out).trim());
    Ok(common.join("greenwash").join("sessions").join(format!("{}.json", safe_id(id))))
}

pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).with_context(|| format!("cannot create {}", shown(dir)))?;
    }
    let tmp = path.with_extension(format!("tmp{}", std::process::id()));
    std::fs::write(&tmp, bytes).with_context(|| format!("cannot write {}", shown(&tmp)))?;
    if let Err(e) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e).with_context(|| format!("cannot replace {}", shown(path)));
    }
    Ok(())
}

enum Record {
    Missing,
    Unreadable(String),
    Found(SessionState),
}

fn load_state(path: &Path) -> Record {
    match std::fs::read_to_string(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Record::Missing,
        Err(e) => Record::Unreadable(e.to_string()),
        Ok(t) => match serde_json::from_str(&t) {
            Ok(s) => Record::Found(s),
            Err(e) => Record::Unreadable(e.to_string()),
        },
    }
}

fn save_state(path: &Path, st: &SessionState) -> Result<()> {
    write_atomic(path, (serde_json::to_string_pretty(st)? + "\n").as_bytes())
}

pub(crate) fn now_unix() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Record the commit and checkout the session starts from. An existing record is never
/// replaced, so a resumed or compacted session keeps its first base.
pub fn session_start(input: &Value) -> Result<()> {
    let id = session_id(input)?;
    let repo = discover(input)?;
    let path = state_path(&repo, &id)?;
    match load_state(&path) {
        Record::Found(_) => return Ok(()),
        // Leave a damaged record alone: Stop reports the lost base instead of this hook
        // starting a new one without a word.
        Record::Unreadable(_) => return Ok(()),
        Record::Missing => {}
    }
    let source = input.get("source").and_then(Value::as_str).unwrap_or("").to_string();
    // Resume and compaction keep the session id, so a missing record means the first base is
    // gone (or greenwash was installed mid-session). Say so on every Stop.
    let note = if source == "resume" || source == "compact" {
        format!("no session record existed when the session restarted ({source}), so the base is the commit at that time and earlier changes are not checked")
    } else {
        String::new()
    };
    let st = SessionState {
        base: repo.resolve("HEAD")?,
        session_id: id,
        source,
        created_unix: now_unix(),
        root: repo.root.to_string_lossy().into_owned(),
        note,
        blocked: Vec::new(),
    };
    save_state(&path, &st)
}

pub struct StopOutcome {
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
}

// One literal per line: a `\n\` continuation would strip the list's indent.
const BLOCK_MSG: &str = concat!(
    "greenwash: this session weakened the test suite.\n",
    "Before you stop, do one of these for every finding below:\n",
    "  1. restore the test or assertion, then fix the code instead, or\n",
    "  2. tell the user plainly which test you changed and why the change is intended.\n",
    "Do not hide the change or reword it to get past this check.\n\n",
);

const AGAIN_MSG: &str = "greenwash: the agent was already stopped once for each of these test changes, and they are still in place. Not blocking again; please review them.\n\n";

const LOST_NOTE: &str = "the session record was missing or unreadable at an earlier Stop, so the base is the commit of that time and earlier changes are not checked";

/// Exit 0 with one JSON object and nothing else on stdout: Claude Code shows `systemMessage`
/// to the user. Exit 1 would show as a failed hook.
fn user_message(text: &str) -> String {
    json!({ "systemMessage": text }).to_string() + "\n"
}

/// Check the session's changes. Exit 2 blocks once per new finding; errors exit 1.
pub fn stop(input: &Value) -> Result<StopOutcome> {
    let id = session_id(input)?;
    let found = discover(input)?;
    let path = state_path(&found, &id)?;
    let mut notes = Vec::new();
    // Without a record, the commit of the first Stop stands in for the base, so what the
    // agent commits after it is still checked. It happens when the session started outside
    // git, and when the record was removed.
    let mut stand_in = None;
    let mut state = match load_state(&path) {
        Record::Found(s) => Some(s),
        Record::Missing => {
            let first = path.with_extension("first.json");
            if let Record::Found(s) = load_state(&first) {
                stand_in = Some(s.base);
            } else {
                let seen = SessionState { base: found.resolve("HEAD")?, session_id: id.clone(), created_unix: now_unix(), ..Default::default() };
                // Not saved: the next Stop says the base is lost again, which is true.
                let _ = save_state(&first, &seen);
                notes.push(format!(
                    "no session record at {}: SessionStart did not run for this session, or the record was removed. The session base is lost; compared with HEAD",
                    shown(&path)
                ));
            }
            None
        }
        Record::Unreadable(e) => {
            notes.push(format!("the session record {} cannot be read ({e}). The session base is lost; compared with HEAD", shown(&path)));
            None
        }
    };
    let rebuilt = state.is_none();
    if let Some(s) = state.as_ref().filter(|s| !s.note.is_empty()) {
        notes.push(s.note.clone());
    }
    // Prefer the checkout the session started in: `cwd` follows Claude into other folders.
    let repo = match state.as_ref().map(|s| s.root.clone()).filter(|r| !r.is_empty()) {
        Some(root) => match Repo::discover(Path::new(&root)) {
            Ok(r) => r,
            Err(_) => {
                notes.push(format!("the session's checkout {root} is gone; checked {} instead", found.root.display()));
                found
            }
        },
        None => found,
    };
    let base = match state.as_ref().map(|s| s.base.clone()) {
        Some(b) if repo.resolve(&b).is_ok() => b,
        Some(b) => {
            notes.push(format!("the session base {b} no longer exists; compared with HEAD"));
            repo.resolve("HEAD")?
        }
        None => match stand_in.filter(|b| repo.resolve(b).is_ok()) {
            Some(b) => b,
            None => repo.resolve("HEAD")?,
        },
    };
    // Working tree, index and HEAD: a cheat that is committed or staged and then
    // undone only on disk is still what CI runs.
    let mut sets = repo.changesets(&base, None)?;
    // Ignores come from the session base, so the session cannot loosen its own check. A broken
    // config must not turn the check off: check every file and say why.
    let mut strict = false;
    match crate::config::load(&repo, &base) {
        Ok(cfg) => {
            cfg.apply_all(&mut sets);
            strict = cfg.strict;
        }
        Err(e) => notes.push(format!("{e:#}; every test file was checked")),
    }
    let mut rep = analyze_all(&sets);
    if strict {
        rep.make_strict();
    }
    let note: String = notes.iter().map(|n| format!("({n}.)\n")).collect();
    if rep.findings.is_empty() {
        if note.is_empty() {
            return Ok(StopOutcome { code: 0, stdout: String::new(), stderr: String::new() });
        }
        // Nothing to block on, but the base moved, so the user must know the check is partial.
        let msg = format!("{note}{}", report::text(&rep, &base));
        return Ok(StopOutcome { code: 0, stdout: user_message(&msg), stderr: String::new() });
    }
    let keys: Vec<String> = rep.findings.iter().map(|f| f.fingerprint()).collect();
    let blocked: HashSet<&String> = state.as_ref().map(|s| s.blocked.iter().collect()).unwrap_or_default();
    let has_new = keys.iter().any(|k| !blocked.contains(k));
    let body = format!("{note}{}", report::text(&rep, &base));
    // Block on every finding not blocked before, whatever `stop_hook_active` says, so a finding
    // added during a forced continuation blocks too. The loop stays finite: each fingerprint
    // blocks at most once, and Claude Code itself ends the turn after 8 consecutive Stop-hook
    // continuations (CLAUDE_CODE_STOP_HOOK_BLOCK_CAP).
    if !has_new {
        return Ok(StopOutcome { code: 0, stdout: user_message(&format!("{AGAIN_MSG}{body}")), stderr: String::new() });
    }
    let st = state.get_or_insert_with(|| SessionState {
        base: base.clone(),
        session_id: id.clone(),
        created_unix: now_unix(),
        root: repo.root.to_string_lossy().into_owned(),
        note: if rebuilt { LOST_NOTE.to_string() } else { String::new() },
        ..Default::default()
    });
    for k in keys {
        if !st.blocked.contains(&k) {
            st.blocked.push(k);
        }
    }
    let mut stderr = format!("{BLOCK_MSG}{body}");
    if let Err(e) = save_state(&path, st) {
        // Still block: a record that cannot be written must not turn a block into a pass.
        stderr.push_str(&format!("\ngreenwash: could not save the session record, so these findings will block again: {e:#}\n"));
    }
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
    let exec_form = stem == "greenwash" && has_args(h, args);
    let shell_form = cmd.contains("greenwash") && cmd.trim_end().ends_with(&args.join(" "));
    exec_form || shell_form
}

fn has_args(h: &Value, args: &[&str]) -> bool {
    h.get("args").and_then(Value::as_array).is_some_and(|a| a.len() == args.len() && a.iter().zip(args).all(|(x, y)| x.as_str() == Some(*y)))
}

enum Change {
    Same,
    Added,
    Updated,
}

/// Add our hook to `event`, or, with `replace`, point every existing one at `cmd`.
fn ensure_hook(v: &mut Value, event: &str, cmd: &str, args: &[&str], replace: bool) -> Result<Change> {
    let root = v.as_object_mut().context("settings.json is not a JSON object")?;
    let hooks = root.entry("hooks").or_insert_with(|| json!({}));
    let hooks = hooks.as_object_mut().context("\"hooks\" in settings.json is not an object")?;
    let list = hooks.entry(event).or_insert_with(|| json!([]));
    let list = list.as_array_mut().with_context(|| format!("\"hooks.{event}\" in settings.json is not a list"))?;
    let mut change = None;
    for g in list.iter_mut() {
        let Some(hs) = g.get_mut("hooks").and_then(Value::as_array_mut) else { continue };
        for h in hs.iter_mut().filter(|h| is_ours(h, args)) {
            change.get_or_insert(Change::Same);
            let same = h.get("command").and_then(Value::as_str) == Some(cmd) && has_args(h, args);
            if replace
                && !same
                && let Some(o) = h.as_object_mut()
            {
                // Insert keeps each key where it was, so the rest of the hook is untouched.
                o.insert("command".into(), json!(cmd));
                o.insert("args".into(), json!(args));
                change = Some(Change::Updated);
            }
        }
    }
    if let Some(c) = change {
        return Ok(c);
    }
    list.push(json!({ "hooks": [ { "type": "command", "command": cmd, "args": args } ] }));
    Ok(Change::Added)
}

/// True when one of our hooks starts plain `greenwash`, which Claude Code finds only on PATH.
fn runs_bare_name(v: &Value) -> bool {
    [("SessionStart", &START_ARGS), ("Stop", &STOP_ARGS)].iter().any(|(event, args)| {
        v["hooks"][*event].as_array().into_iter().flatten().filter_map(|g| g["hooks"].as_array()).flatten().any(|h| {
            let c = h.get("command").and_then(Value::as_str).unwrap_or("").trim_start();
            is_ours(h, *args) && (c == "greenwash" || c.starts_with("greenwash "))
        })
    })
}

pub(crate) fn on_path(name: &str) -> bool {
    let Some(path) = std::env::var_os("PATH") else { return false };
    std::env::split_paths(&path).any(|d| {
        d.join(name).is_file() || d.join(format!("{name}.exe")).is_file()
    })
}

/// A path for messages. git gives the root with `/` on Windows and `join` adds `\`, so show
/// one kind of separator.
pub(crate) fn shown(p: &Path) -> String {
    let s = p.display().to_string();
    if cfg!(windows) { s.replace('/', "\\") } else { s }
}

/// What to do when the hooks run plain `greenwash` and it is not on PATH.
fn install_hint() -> String {
    let (install, exe) = if cfg!(windows) {
        ("irm https://raw.githubusercontent.com/Unknown-333/Greenwash/main/install.ps1 | iex", "greenwash.exe")
    } else {
        ("curl -fsSL https://raw.githubusercontent.com/Unknown-333/Greenwash/main/install.sh | sh", "greenwash")
    };
    format!(
        "greenwash: note: `greenwash` is not on PATH, so Claude Code cannot start it yet.\n  Install it with `{install}`\n  or run init again with --command <full path to {exe}>.\n"
    )
}

fn hook_names(events: &[&str]) -> String {
    match events {
        [one] => format!("the {one} hook"),
        _ => format!("the {} hooks", events.join(" and ")),
    }
}

/// Add the two hooks to `<project>/.claude/settings.json`, or with `--command`, update the
/// command of the ones already there. Running it again changes nothing.
pub fn init(cwd: &Path, command: Option<String>) -> Result<String> {
    // The hooks read git history, so outside a repository they could only fail later.
    let root = Repo::discover(cwd)
        .context("init must run inside the git checkout of your project (the hooks need git); nothing was written")?
        .root;
    let file = root.join(".claude").join("settings.json");
    let original = if file.exists() { Some(std::fs::read(&file).with_context(|| format!("cannot read {}", shown(&file)))?) } else { None };
    let mut v: Value = match &original {
        Some(bytes) => {
            let t = String::from_utf8_lossy(bytes);
            let t = t.trim_start_matches('\u{feff}');
            if t.trim().is_empty() {
                json!({})
            } else {
                serde_json::from_str(t).with_context(|| format!("{} is not valid JSON; nothing was changed", shown(&file)))?
            }
        }
        None => json!({}),
    };
    let replace = command.is_some();
    let cmd = command.unwrap_or_else(|| "greenwash".to_string());
    let mut added = Vec::new();
    let mut updated = Vec::new();
    for (event, args) in [("SessionStart", &START_ARGS), ("Stop", &STOP_ARGS)] {
        match ensure_hook(&mut v, event, &cmd, args, replace)? {
            Change::Added => added.push(event),
            Change::Updated => updated.push(event),
            Change::Same => {}
        }
    }
    let mut msg = String::new();
    if added.is_empty() && updated.is_empty() {
        msg.push_str(&format!("greenwash: hooks already in {}; nothing changed.\n", shown(&file)));
    } else {
        if let Some(bytes) = &original {
            let mut backup = file.with_file_name("settings.json.greenwash-backup");
            let mut n = 2;
            while backup.exists() {
                backup = file.with_file_name(format!("settings.json.greenwash-backup-{n}"));
                n += 1;
            }
            std::fs::write(&backup, bytes).with_context(|| format!("cannot write backup {}", shown(&backup)))?;
            msg.push_str(&format!("greenwash: saved a backup to {}\n", shown(&backup)));
        }
        write_atomic(&file, (serde_json::to_string_pretty(&v)? + "\n").as_bytes())?;
        if !added.is_empty() {
            msg.push_str(&format!("greenwash: added {} to {}\n", hook_names(&added), shown(&file)));
        }
        if !updated.is_empty() {
            msg.push_str(&format!("greenwash: updated {} in {} to run {cmd}\n", hook_names(&updated), shown(&file)));
        }
    }
    if runs_bare_name(&v) && !on_path("greenwash") {
        msg.push_str(&install_hint());
    }
    Ok(msg)
}
