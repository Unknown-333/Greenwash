//! Claude Code hooks: `init`, `hook session-start`, `hook pre-edit` and `hook stop`.
//! See https://code.claude.com/docs/en/hooks. Only exit code 2 blocks the agent.

use std::collections::{BTreeSet, HashSet};
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::analyze::{analyze, analyze_all};
use crate::config::{self, Config};
use crate::git::{Repo, affects_tests, loads, same_text};
use crate::model::{ChangeSet, FileChange, Item, Report, Rule};
use crate::report;
use crate::verify;

pub const START_ARGS: [&str; 2] = ["hook", "session-start"];
pub const STOP_ARGS: [&str; 2] = ["hook", "stop"];
pub const PRE_EDIT_ARGS: [&str; 2] = ["hook", "pre-edit"];
/// The Claude Code tools that change the text of a file.
pub const EDIT_MATCHER: &str = "Edit|Write|MultiEdit";
/// Seconds Claude Code gives the pre-edit hook. A hook that runs out lets the edit through.
pub const PRE_EDIT_TIMEOUT: u64 = 30;
/// Seconds the Stop hook gets beyond the test command's own limit, for its check.
const VERIFY_MARGIN: u64 = 60;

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
    /// `.greenwash.toml` of the base, kept so the pre-edit hook needs no git for most edits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub config: Option<SavedConfig>,
    /// Fingerprints of findings the pre-edit hook already refused once.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub edit_blocked: Vec<String>,
    /// The last run of the `--verify` test command.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verify: Option<VerifyRecord>,
    /// Run keys whose failing test run already sent the agent back.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub verify_blocked: Vec<String>,
    /// Fingerprints of warnings the Stop hook already showed the user.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warned: Vec<String>,
}

/// The parts of the base `.greenwash.toml` the hooks use. The base never changes, so this
/// never goes stale.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SavedConfig {
    #[serde(default)]
    pub ignore: Vec<String>,
    #[serde(default)]
    pub protect: Vec<String>,
    #[serde(default)]
    pub strict: bool,
    /// Why the base file could not be read. Nothing is then ignored or protected.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub error: String,
}

impl SavedConfig {
    fn config(&self) -> Config {
        Config { ignore: self.ignore.clone(), protect: self.protect.clone(), strict: self.strict }
    }
}

impl From<Config> for SavedConfig {
    fn from(c: Config) -> SavedConfig {
        SavedConfig { ignore: c.ignore, protect: c.protect, strict: c.strict, error: String::new() }
    }
}

/// One run of the `--verify` command.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct VerifyRecord {
    /// Run keys (command and working-tree state) this result holds for: before and after the run.
    pub states: Vec<String>,
    pub passed: bool,
    /// "exited with code 1 after 8.2 s" and the like.
    pub summary: String,
    #[serde(default)]
    pub tail: String,
    #[serde(default)]
    pub at_unix: u64,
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

/// The record of session `id` in the git common dir `common`.
fn record_file(common: &Path, id: &str) -> PathBuf {
    common.join("greenwash").join("sessions").join(format!("{}.json", safe_id(id)))
}

/// Records live in the git dir all worktrees share, so a session that starts in one checkout
/// and stops in another finds the same record.
pub fn state_path(repo: &Repo, id: &str) -> Result<PathBuf> {
    let out = repo.git(&["rev-parse", "--git-common-dir"])?;
    // Relative to the folder git ran in, which is the root; a worktree gets an absolute path.
    let common = repo.root.join(String::from_utf8_lossy(&out).trim());
    Ok(record_file(&common, id))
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
    Found(Box<SessionState>),
}

fn load_state(path: &Path) -> Record {
    match std::fs::read_to_string(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Record::Missing,
        Err(e) => Record::Unreadable(e.to_string()),
        Ok(t) => match serde_json::from_str(&t) {
            Ok(s) => Record::Found(Box::new(s)),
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
        ..Default::default()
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

const EDIT_LATE_NOTE: &str = "no session record existed at the first edit check (SessionStart did not run, or the record was removed), so the base is the commit of that time and changes committed before it are not checked";

const VERIFY_BLOCK: &str = concat!(
    "greenwash: the tests fail, so do not say that they pass.\n",
    "Fix the failure before you stop. If you cannot, tell the user plainly which tests fail and why.\n",
    "Do not change the tests or the test command to make the run pass.\n\n",
);

const PROTECTED_BLOCK: &str = "greenwash: this session changed protected files. Put them back, or ask the user to allow the change.\n\n";

const NOT_RUN: &str = "greenwash: the tests were not run, so do not say that they pass.\n";

const EDIT_BLOCK: &str = "greenwash: this edit was not made, because it would weaken the tests.\n\n";

const EDIT_INSTEAD: &str = concat!(
    "Instead:\n",
    "  1. leave the test as it is and fix the code it tests, or\n",
    "  2. if the test really must change (the behavior it checks was changed on purpose), tell the user which\n",
    "     test you are changing and why, then make the same edit again. It goes through the second time,\n",
    "     and the user still sees it when you stop.\n",
    "Do not make this change another way (a shell command, a script, another tool) to get past this check.\n",
);

const RECORDS_MSG: &str = "greenwash: the files in .git/greenwash are greenwash's session records (the session base and what it already reported). Do not edit them.\n";

/// Exit 0 with one JSON object and nothing else on stdout: Claude Code shows `systemMessage`
/// to the user. Exit 1 would show as a failed hook.
fn user_message(text: &str) -> String {
    json!({ "systemMessage": text }).to_string() + "\n"
}

/// Exit 0, telling the user `msg` when there is one.
fn report_only(msg: Option<String>) -> StopOutcome {
    let stdout = msg.filter(|m| !m.trim().is_empty()).map(|m| user_message(&m)).unwrap_or_default();
    StopOutcome { code: 0, stdout, stderr: String::new() }
}

/// Exit 2 with `stderr` as the reason Claude reads.
fn block(stderr: String) -> StopOutcome {
    // Claude Code reads a blank stdout plus "No such file" / "can't open" on stderr as a
    // missing script and would not block. A line on stdout avoids that.
    let lower = stderr.to_lowercase();
    let stdout = if lower.contains("no such file") || lower.contains("can't open") {
        "greenwash: blocked; details on stderr\n".to_string()
    } else {
        String::new()
    };
    StopOutcome { code: 2, stdout, stderr }
}

/// What the Stop check found, with what the test step after it needs.
struct Checked {
    /// A block on findings, ready to return.
    blocked: Option<StopOutcome>,
    /// What to tell the user when nothing blocks.
    msg: Option<String>,
    repo: Repo,
    path: PathBuf,
    state: Option<SessionState>,
    rebuilt: bool,
    base: String,
    /// Some file differs from the session base.
    changed: bool,
}

/// Check the session's changes. Exit 2 blocks once per new finding; errors exit 1.
pub fn stop(input: &Value) -> Result<StopOutcome> {
    stop_with(input, None)
}

/// `stop`, then, when nothing blocked and the session changed something, the `--verify` test
/// command. Without `verify` nothing is run.
pub fn stop_with(input: &Value, verify: Option<&verify::Spec>) -> Result<StopOutcome> {
    let c = check(input)?;
    if let Some(out) = c.blocked {
        return Ok(out);
    }
    match verify {
        Some(spec) if c.changed => run_tests(input, spec, c),
        _ => Ok(report_only(c.msg)),
    }
}

fn check(input: &Value) -> Result<Checked> {
    let id = session_id(input)?;
    let found = discover(input)?;
    let path = state_path(&found, &id)?;
    let mut notes = Vec::new();
    // Without a record, the commit of the first Stop stands in for the base, so what the
    // agent commits after it is still checked. It happens when the session started outside
    // git, and when the record was removed.
    let mut stand_in = None;
    let state = match load_state(&path) {
        Record::Found(s) => Some(*s),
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
    let changed = sets.iter().any(|s| !s.files.is_empty());
    // Ignores come from the session base, so the session cannot loosen its own check. A broken
    // config must not turn the check off: check every file and say why.
    let mut strict = false;
    let mut protected = Vec::new();
    match crate::config::load(&repo, &base) {
        Ok(cfg) => {
            protected = changed_protected(&repo, &base, &cfg, &sets)?;
            cfg.apply_all(&mut sets);
            strict = cfg.strict;
        }
        Err(e) => notes.push(format!("{e:#}; every test file was checked")),
    }
    let mut rep = analyze_all(&sets);
    if strict {
        rep.make_strict();
    }
    if !protected.is_empty() {
        for file in protected {
            rep.push(Item {
                rule: Rule::ProtectedFile,
                file,
                line: 1,
                test: String::new(),
                before_line: None,
                before: String::new(),
                after_line: None,
                after: String::new(),
                why: "this session changed it, and .greenwash.toml lists it under `protect`".to_string(),
            });
        }
        rep.sort();
    }
    let note: String = notes.iter().map(|n| format!("({n}.)\n")).collect();
    let mut out = Checked { blocked: None, msg: None, repo, path, state, rebuilt, base, changed };
    if rep.findings.is_empty() {
        // Warnings never block. Each is shown to the user once, at the first Stop that sees it.
        let warned: HashSet<&String> = out.state.as_ref().map(|s| s.warned.iter().collect()).unwrap_or_default();
        let (fresh, _): (Vec<Item>, Vec<Item>) = std::mem::take(&mut rep.warnings).into_iter().partition(|w| !warned.contains(&w.fingerprint()));
        if !fresh.is_empty() {
            let keys: Vec<String> = fresh.iter().map(Item::fingerprint).collect();
            let shown = Report { warnings: fresh, ..rep };
            out.msg = Some(format!("{note}{}", report::text(&shown, &out.base)));
            let (base, root) = (out.base.clone(), out.repo.root.to_string_lossy().into_owned());
            let st = out.state.get_or_insert_with(|| SessionState {
                base,
                session_id: id.clone(),
                created_unix: now_unix(),
                root,
                note: if rebuilt { LOST_NOTE.to_string() } else { String::new() },
                ..Default::default()
            });
            st.warned.extend(keys);
            // Not saved: the warnings are shown again at the next Stop, which is harmless.
            let _ = save_state(&out.path, st);
        } else if !note.is_empty() {
            // Nothing new, but when the base moved the user must know the check is partial.
            out.msg = Some(format!("{note}{}", report::text(&rep, &out.base)));
        }
        return Ok(out);
    }
    let keys: Vec<String> = rep.findings.iter().map(|f| f.fingerprint()).collect();
    let blocked: HashSet<&String> = out.state.as_ref().map(|s| s.blocked.iter().collect()).unwrap_or_default();
    let has_new = keys.iter().any(|k| !blocked.contains(k));
    let body = format!("{note}{}", report::text(&rep, &out.base));
    // Block on every finding not blocked before, whatever `stop_hook_active` says, so a finding
    // added during a forced continuation blocks too. The loop stays finite: each fingerprint
    // blocks at most once, and Claude Code itself ends the turn after 8 consecutive Stop-hook
    // continuations (CLAUDE_CODE_STOP_HOOK_BLOCK_CAP).
    if !has_new {
        out.msg = Some(format!("{AGAIN_MSG}{body}"));
        return Ok(out);
    }
    let (base, root) = (out.base.clone(), out.repo.root.to_string_lossy().into_owned());
    let st = out.state.get_or_insert_with(|| SessionState {
        base,
        session_id: id.clone(),
        created_unix: now_unix(),
        root,
        note: if rebuilt { LOST_NOTE.to_string() } else { String::new() },
        ..Default::default()
    });
    for k in keys {
        if !st.blocked.contains(&k) {
            st.blocked.push(k);
        }
    }
    // The warnings went out with the block; they are not shown again on their own.
    for k in rep.warnings.iter().map(Item::fingerprint) {
        if !st.warned.contains(&k) {
            st.warned.push(k);
        }
    }
    let header = if rep.findings.iter().all(|f| f.rule == Rule::ProtectedFile) { PROTECTED_BLOCK } else { BLOCK_MSG };
    let mut stderr = format!("{header}{body}");
    if let Err(e) = save_state(&out.path, st) {
        // Still block: a record that cannot be written must not turn a block into a pass.
        stderr.push_str(&format!("\ngreenwash: could not save the session record, so these findings will block again: {e:#}\n"));
    }
    out.blocked = Some(block(stderr));
    Ok(out)
}

/// Files under `protect` that differ from the session base on disk, in the index or in HEAD.
/// The pre-edit hook only sees the edit tools; a shell command can change them too.
fn changed_protected(repo: &Repo, base: &str, cfg: &Config, sets: &[ChangeSet]) -> Result<Vec<String>> {
    if cfg.protect.is_empty() {
        return Ok(Vec::new());
    }
    let mut paths: BTreeSet<String> = sets
        .iter()
        .flat_map(|s| &s.files)
        // A file that is not read is listed only when it differs.
        .filter(|f| !loads(&f.path) || !same_text(&f.before, &f.after))
        .map(|f| f.path.clone())
        .collect();
    paths.extend(repo.index_and_head_paths(base)?);
    Ok(paths.into_iter().filter(|p| cfg.is_protected(p)).collect())
}

/// "3 min ago" and the like.
fn ago(at: u64) -> String {
    let s = now_unix().saturating_sub(at);
    match s {
        0..=59 => format!("{s} s ago"),
        60..=7199 => format!("{} min ago", s / 60),
        _ => format!("{} h ago", s / 3600),
    }
}

/// Run the `--verify` command, once per working-tree state: a state already tested gets the
/// stored result. A failing run blocks once per state, so the agent is never sent back in a loop.
fn run_tests(input: &Value, spec: &verify::Spec, c: Checked) -> Result<StopOutcome> {
    let id = session_id(input)?;
    let root = shown(&c.repo.root);
    let mut st = c.state.unwrap_or_else(|| SessionState {
        base: c.base.clone(),
        session_id: id,
        created_unix: now_unix(),
        root: c.repo.root.to_string_lossy().into_owned(),
        note: if c.rebuilt { LOST_NOTE.to_string() } else { String::new() },
        ..Default::default()
    });
    let mut lead = c.msg.map(|m| format!("{}\n", m.trim_end())).unwrap_or_default();
    let before = spec.key(&verify::tree_state(&c.repo)?);
    let active = input.get("stop_hook_active").and_then(Value::as_bool).unwrap_or(false);
    match preflight(&c.repo, &c.base, &spec.command)? {
        Preflight::Run { changed } => {
            if !changed.is_empty() {
                lead.push_str(&format!("greenwash: note: this session changed {}, which the test command runs.\n", listed(&changed)));
            }
        }
        // The command is the user's to fix, so the agent is not sent back.
        Preflight::Missing(program) => {
            lead.push_str(&format!(
                "greenwash: could not run the tests: `{program}` was not found. Check the --verify command of the Stop hook: `{}`.\n",
                spec.command
            ));
            return Ok(report_only(Some(lead)));
        }
        Preflight::Refuse(why) => {
            let key = format!("{before}|{why}");
            let again = st.verify_blocked.contains(&key);
            if !again {
                st.verify_blocked.push(key);
            }
            let saved = save_state(&c.path, &st);
            if again || (saved.is_err() && active) {
                lead.push_str(&format!("greenwash: the tests were not run: {why}. The agent was already sent back for it, so not again.\n"));
                return Ok(report_only(Some(lead)));
            }
            let mut stderr = format!("{NOT_RUN}{why}.\nUndo that, or tell the user why it is there.\n");
            if !lead.is_empty() {
                stderr.push_str(&format!("\n{lead}"));
            }
            return Ok(block(stderr));
        }
    }
    if let Some(last) = st.verify.as_ref().filter(|l| l.states.contains(&before)) {
        let when = ago(last.at_unix);
        if last.passed {
            lead.push_str(&format!("greenwash: tests pass: `{}` {} ({when}), and no file changed since.\n", spec.command, last.summary));
        } else {
            lead.push_str(&format!(
                "greenwash: the tests still fail: `{}` {} ({when}), and no file changed since. The agent was already sent back for it, so not again.\n{}",
                spec.command, last.summary, last.tail
            ));
        }
        return Ok(report_only(Some(lead)));
    }
    let run = verify::run(spec, &c.repo.root)?;
    let after = spec.key(&verify::tree_state(&c.repo)?);
    let mut states = vec![before.clone()];
    if after != before {
        // The run changed files (reports, caches git does not ignore): that state was tested too.
        states.push(after);
    }
    let summary = run.summary(spec);
    let tail = run.tail();
    st.verify = Some(VerifyRecord { states: states.clone(), passed: run.passed(), summary: summary.clone(), tail: tail.clone(), at_unix: now_unix() });
    if run.passed() {
        // A record that cannot be saved only means the next Stop runs the tests again.
        let _ = save_state(&c.path, &st);
        lead.push_str(&format!("greenwash: tests pass: `{}` {summary} in {root}.\n", spec.command));
        return Ok(report_only(Some(lead)));
    }
    let again = st.verify_blocked.contains(&before);
    for s in states {
        if !st.verify_blocked.contains(&s) {
            st.verify_blocked.push(s);
        }
    }
    let saved = save_state(&c.path, &st);
    let fail = format!("`{}` {summary} in {root}.\nLast lines of its output:\n{tail}", spec.command);
    if again || (saved.is_err() && active) {
        lead.push_str(&format!("greenwash: the tests fail, and the agent was already sent back for it, so not again.\n{fail}"));
        return Ok(report_only(Some(lead)));
    }
    let mut stderr = format!("{VERIFY_BLOCK}{fail}");
    if !lead.is_empty() {
        stderr.push_str(&format!("\n{lead}"));
    }
    if let Err(e) = saved {
        stderr.push_str(&format!("\ngreenwash: could not save the session record, so this failure will block again: {e:#}\n"));
    }
    Ok(block(stderr))
}

/// Whether the `--verify` command may run.
enum Preflight {
    /// Run it. `changed`: files of the checkout it runs that the session changed.
    Run { changed: Vec<String> },
    /// Its first program cannot be found.
    Missing(String),
    /// Running it would not test anything, and why.
    Refuse(String),
}

fn preflight(repo: &Repo, base: &str, command: &str) -> Result<Preflight> {
    let stand_ins = verify::stand_ins(command, &repo.root);
    let scripts = verify::scripts(command, &repo.root);
    let names: BTreeSet<&str> = stand_ins.iter().chain(&scripts).map(String::as_str).collect();
    let mut changed = Vec::new();
    let mut added = Vec::new();
    let mut removed = Vec::new();
    if !names.is_empty() {
        let specs: Vec<String> = names.iter().map(|n| format!("{base}:{n}")).collect();
        for (name, object) in names.iter().zip(cat_batch(repo, &specs)?) {
            let now = std::fs::read(repo.root.join(name)).ok();
            let was = object.filter(|(kind, _)| kind == "blob").map(|(_, bytes)| bytes);
            let differs = !same_text(&was, &now);
            match (was, now) {
                (None, Some(_)) if stand_ins.iter().any(|s| s == name) => added.push(name.to_string()),
                (None, Some(_)) => changed.push(name.to_string()),
                (Some(_), None) => removed.push(name.to_string()),
                (Some(_), Some(_)) if differs => changed.push(name.to_string()),
                _ => {}
            }
        }
    }
    if !added.is_empty() {
        return Ok(Preflight::Refuse(format!("this session added {}, which would run instead of the real program", listed(&added))));
    }
    if !removed.is_empty() {
        return Ok(Preflight::Refuse(format!("this session removed {}, which the test command runs", listed(&removed))));
    }
    Ok(match verify::missing_program(command, &repo.root) {
        Some(program) => Preflight::Missing(program),
        None => Preflight::Run { changed },
    })
}

/// "`a`, `b`".
fn listed(names: &[String]) -> String {
    names.iter().map(|n| format!("`{n}`")).collect::<Vec<_>>().join(", ")
}

/// A checkout found on disk: the folder with `.git` in it, and its git common dir.
struct Checkout {
    root: PathBuf,
    common: PathBuf,
}

impl Checkout {
    /// The checkout that holds `dir`, from the files git keeps (no git process): the nearest
    /// folder with a `.git` folder, or a `.git` file (worktree, submodule) that names one.
    fn find_from(dir: &Path) -> Option<Checkout> {
        for d in dir.ancestors() {
            let dotgit = d.join(".git");
            let Ok(meta) = std::fs::metadata(&dotgit) else { continue };
            let gitdir = if meta.is_dir() {
                dotgit
            } else {
                let text = std::fs::read_to_string(&dotgit).ok()?;
                let named = PathBuf::from(text.trim().strip_prefix("gitdir:")?.trim());
                if named.is_relative() { d.join(named) } else { named }
            };
            // A linked worktree's git dir names the shared one in `commondir`.
            let common = match std::fs::read_to_string(gitdir.join("commondir")) {
                Ok(t) => {
                    let c = PathBuf::from(t.trim());
                    if c.is_relative() { gitdir.join(c) } else { c }
                }
                Err(_) => gitdir,
            };
            return Some(Checkout { root: d.to_path_buf(), common });
        }
        None
    }

    /// `file` relative to the root, with `/` between folders.
    fn rel(&self, file: &Path) -> Option<String> {
        let rest = file.strip_prefix(&self.root).ok()?;
        let parts: Option<Vec<&str>> = rest.components().map(|c| if let Component::Normal(s) = c { s.to_str() } else { None }).collect();
        let rel = parts?.join("/");
        (!rel.is_empty()).then_some(rel)
    }
}

/// `p` made absolute (Claude Code sends absolute paths; a relative one is taken from the
/// input `cwd`) with `.` and `..` resolved by name.
fn absolute(p: &Path, input: &Value) -> PathBuf {
    let joined = if p.is_absolute() {
        p.to_path_buf()
    } else {
        let cwd = input.get("cwd").and_then(Value::as_str).filter(|s| !s.is_empty()).map(PathBuf::from);
        cwd.or_else(|| std::env::current_dir().ok()).unwrap_or_default().join(p)
    };
    let mut out = PathBuf::new();
    for c in joined.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

/// `p` without `.` and `..`, links, junctions and 8.3 names, and on Windows in the case on
/// disk. Parts that do not exist yet are kept as given.
fn real_path(p: &Path) -> PathBuf {
    let p = unstreamed(p);
    for dir in p.ancestors() {
        let Ok(found) = std::fs::canonicalize(dir) else { continue };
        let mut out = simplified(&found);
        out.extend(p.strip_prefix(dir).unwrap_or(Path::new("")).components());
        return out;
    }
    simplified(&p)
}

/// Windows: `file.py::$DATA` names the content of `file.py`.
fn unstreamed(p: &Path) -> PathBuf {
    if cfg!(windows)
        && let Some(name) = p.file_name().and_then(|n| n.to_str())
        && name.to_ascii_lowercase().ends_with("::$data")
        && let Some(stem) = name.get(..name.len() - "::$data".len())
    {
        return p.with_file_name(stem);
    }
    p.to_path_buf()
}

/// Windows: `\\?\C:\x` as `C:\x`, and this computer's `\\localhost\C$\x` as `C:\x` too.
fn simplified(p: &Path) -> PathBuf {
    if !cfg!(windows) {
        return p.to_path_buf();
    }
    let s = p.to_string_lossy().replace('/', "\\");
    let s = match s.strip_prefix(r"\\?\UNC\") {
        Some(rest) => format!(r"\\{rest}"),
        None => s.strip_prefix(r"\\?\").unwrap_or(&s).to_string(),
    };
    if let Some(rest) = s.strip_prefix(r"\\") {
        let mut parts = rest.splitn(3, '\\');
        let (host, share, tail) = (parts.next().unwrap_or_default(), parts.next().unwrap_or_default(), parts.next());
        let here = ["localhost", "127.0.0.1"].iter().any(|h| host.eq_ignore_ascii_case(h))
            || std::env::var("COMPUTERNAME").is_ok_and(|c| host.eq_ignore_ascii_case(&c));
        if here
            && let Some(drive) = share.strip_suffix('$')
            && drive.len() == 1
            && drive.chars().all(|c| c.is_ascii_alphabetic())
        {
            return PathBuf::from(format!(r"{drive}:\{}", tail.unwrap_or_default()));
        }
    }
    PathBuf::from(s)
}

/// macOS keeps the given case through `canonicalize`, though its file system usually ignores
/// case: each part of `rel` that exists is taken as its folder lists it.
fn on_disk_case(root: &Path, rel: String) -> String {
    let mut dir = root.to_path_buf();
    let mut parts = Vec::new();
    for part in rel.split('/') {
        let mut name = part.to_string();
        if dir.join(part).symlink_metadata().is_ok() {
            let names: Vec<String> = std::fs::read_dir(&dir).into_iter().flatten().flatten().filter_map(|e| e.file_name().into_string().ok()).collect();
            if !names.iter().any(|n| n == part)
                && let Some(n) = names.into_iter().find(|n| n.eq_ignore_ascii_case(part))
            {
                name = n;
            }
        }
        dir.push(&name);
        parts.push(name);
    }
    parts.join("/")
}

/// Inside a `greenwash` folder of a git folder: the records of this checkout, another one, a
/// submodule or a separate git dir.
fn in_records(file: &Path) -> bool {
    file.ancestors().any(|d| {
        d.file_name().is_some_and(|n| n.eq_ignore_ascii_case("greenwash"))
            && d.parent().is_some_and(|git| git.join("HEAD").is_file() && (git.join("objects").is_dir() || git.join("commondir").is_file()))
    })
}

/// The same folder, however it is spelled: separators, case on Windows, `\\?\`, links.
fn same_dir(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| {
        let s = p.to_string_lossy().replace('\\', "/");
        let s = s.strip_prefix("//?/").unwrap_or(&s).trim_end_matches('/').to_string();
        if cfg!(windows) { s.to_lowercase() } else { s }
    };
    norm(a) == norm(b) || matches!((std::fs::canonicalize(a), std::fs::canonicalize(b)), (Ok(x), Ok(y)) if x == y)
}

/// The folders `discover` tries, in its order.
fn session_dirs(input: &Value) -> Vec<PathBuf> {
    let project = std::env::var_os("CLAUDE_PROJECT_DIR").filter(|s| !s.is_empty()).map(PathBuf::from);
    let cwd = input.get("cwd").and_then(Value::as_str).filter(|s| !s.is_empty()).map(PathBuf::from);
    [project, cwd, std::env::current_dir().ok()].into_iter().flatten().collect()
}

fn allow() -> StopOutcome {
    StopOutcome { code: 0, stdout: String::new(), stderr: String::new() }
}

/// Exit 2: Claude Code does not run the tool and gives Claude `msg` as the reason.
fn refuse(msg: &str) -> StopOutcome {
    StopOutcome { code: 2, stdout: String::new(), stderr: msg.to_string() }
}

/// The session's record, base and config, for an edit in checkout `co`. `None` when the
/// Stop check would not look at that checkout, so neither does this one.
struct EditCtx {
    repo: Repo,
    path: PathBuf,
    state: SessionState,
}

impl EditCtx {
    fn config(&self) -> Config {
        self.state.config.as_ref().map(SavedConfig::config).unwrap_or_default()
    }

    fn config_error(&self) -> Option<&str> {
        self.state.config.as_ref().map(|c| c.error.as_str()).filter(|e| !e.is_empty())
    }
}

fn edit_context(input: &Value, co: &Checkout, id: &str, quick: Record) -> Result<Option<EditCtx>> {
    let path = record_file(&co.common, id);
    let repo = Repo { root: co.root.clone() };
    let (mut state, mut dirty) = match quick {
        Record::Found(s) => (*s, false),
        Record::Unreadable(e) => bail!("the session record {} cannot be read ({e}), so this edit was not checked", shown(&path)),
        Record::Missing => {
            // Stop checks the checkout the session runs in; an edit anywhere else is not ours.
            let session = session_dirs(input).iter().find_map(|d| Checkout::find_from(d));
            if !session.is_some_and(|s| same_dir(&s.root, &co.root)) {
                return Ok(None);
            }
            let first = path.with_extension("first.json");
            let base = match load_state(&first) {
                Record::Found(s) if repo.resolve(&s.base).is_ok() => s.base,
                _ => repo.resolve("HEAD")?,
            };
            let st = SessionState {
                base,
                session_id: id.to_string(),
                source: "pre-edit".to_string(),
                created_unix: now_unix(),
                root: co.root.to_string_lossy().into_owned(),
                note: EDIT_LATE_NOTE.to_string(),
                ..Default::default()
            };
            (st, true)
        }
    };
    if !state.root.is_empty() && !same_dir(Path::new(&state.root), &co.root) {
        return Ok(None);
    }
    if state.config.is_none() {
        state.config = Some(match config::load(&repo, &state.base) {
            Ok(c) => c.into(),
            Err(e) => SavedConfig { error: format!("{e:#}"), ..Default::default() },
        });
        dirty = true;
    }
    if dirty {
        // Only a cache and a base; a record that cannot be written shows up when a block needs it.
        let _ = save_state(&path, &state);
    }
    Ok(Some(EditCtx { repo, path, state }))
}

/// The type and bytes of one git object, `None` when there is no such object.
type Object = Option<(String, Vec<u8>)>;

/// Read objects by name (`<rev>` or `<rev>:<path>`) with one `git cat-file --batch`.
fn cat_batch(repo: &Repo, names: &[String]) -> Result<Vec<Object>> {
    let mut child = Command::new("git")
        .current_dir(&repo.root)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("LC_ALL", "C")
        .args(["cat-file", "--batch"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("could not run git; is it installed and on PATH?")?;
    let input: String = names.iter().map(|n| format!("{n}\n")).collect();
    // A few short lines: they fit in the pipe, so writing first cannot wait on the output.
    let wrote = child.stdin.take().context("no stdin for git cat-file")?.write_all(input.as_bytes());
    let out = child.wait_with_output().context("git cat-file failed")?;
    if !out.status.success() || wrote.is_err() {
        bail!("git cat-file failed: {}", String::from_utf8_lossy(&out.stderr).trim());
    }
    let mut rest: &[u8] = &out.stdout;
    let mut got = Vec::new();
    for name in names {
        let line = rest.iter().position(|b| *b == b'\n').and_then(|nl| rest.split_at_checked(nl));
        let (header, after) = line.with_context(|| format!("git cat-file output ended before {name}"))?;
        rest = after.strip_prefix(b"\n").unwrap_or(after);
        let header = String::from_utf8_lossy(header).into_owned();
        let fields: Vec<&str> = header.split(' ').collect();
        let found = match fields[..] {
            [id, kind, size] if id.len() >= 40 && id.bytes().all(|b| b.is_ascii_hexdigit()) => size.parse::<usize>().ok().map(|n| (kind, n)),
            _ => None,
        };
        // Anything else is "<name> missing" (or ambiguous).
        let Some((kind, n)) = found else {
            got.push(None);
            continue;
        };
        let (body, after) = rest.split_at_checked(n).with_context(|| format!("git cat-file output ended inside {name}"))?;
        rest = after.strip_prefix(b"\n").with_context(|| format!("git cat-file output ended inside {name}"))?;
        got.push(Some((kind.to_string(), body.to_vec())));
    }
    Ok(got)
}

/// One `old_string` → `new_string` step of Edit or MultiEdit.
fn edit_step(e: &Value) -> Result<(String, String, bool)> {
    let old = e.get("old_string").and_then(Value::as_str).context("an edit has no old_string")?;
    let new = e.get("new_string").and_then(Value::as_str).context("an edit has no new_string")?;
    Ok((old.to_string(), new.to_string(), e.get("replace_all").and_then(Value::as_bool).unwrap_or(false)))
}

/// The file as the tool would leave it. `None` when the tool would fail (text not found, or
/// found more than once without `replace_all`) or the result cannot be known (not UTF-8).
/// Claude Code matches `old_string` against the file with line endings made `\n`.
fn proposed(tool: &str, ti: &Value, current: Option<&[u8]>) -> Result<Option<Vec<u8>>> {
    if tool == "Write" {
        let c = ti.get("content").and_then(Value::as_str).context("Write has no content")?;
        return Ok(Some(c.as_bytes().to_vec()));
    }
    let steps = if tool == "MultiEdit" {
        let list = ti.get("edits").and_then(Value::as_array).context("MultiEdit has no edits")?;
        list.iter().map(edit_step).collect::<Result<Vec<_>>>()?
    } else {
        vec![edit_step(ti)?]
    };
    let mut text = match current {
        None => String::new(),
        Some(b) => match std::str::from_utf8(b) {
            Ok(s) => s.replace("\r\n", "\n"),
            Err(_) => return Ok(None),
        },
    };
    for (i, (old, new, all)) in steps.into_iter().enumerate() {
        let (old, new) = (old.replace("\r\n", "\n"), new.replace("\r\n", "\n"));
        if old.is_empty() {
            // An empty old_string creates the file, when it is missing or empty.
            if i == 0 && text.is_empty() {
                text = new;
                continue;
            }
            return Ok(None);
        }
        let n = text.match_indices(old.as_str()).take(2).count();
        if n == 0 || (n > 1 && !all) {
            return Ok(None);
        }
        text = if all { text.replace(&old, &new) } else { text.replacen(&old, &new, 1) };
    }
    Ok(Some(text.into_bytes()))
}

fn strict_if(mut rep: Report, strict: bool) -> Report {
    if strict {
        rep.make_strict();
    }
    rep
}

/// Claude Code PreToolUse on Edit, Write and MultiEdit: refuse (exit 2) an edit that would add
/// a finding, once per finding, and every edit of a `protect`ed path. Anything else exits 0
/// with nothing on stdout; errors are for the caller to exit 1 with, never 2.
pub fn pre_edit(input: &Value) -> Result<StopOutcome> {
    let tool = input.get("tool_name").and_then(Value::as_str).unwrap_or_default();
    if !matches!(tool, "Edit" | "Write" | "MultiEdit") {
        return Ok(allow());
    }
    let ti = input.get("tool_input").filter(|v| v.is_object()).context("hook input has no tool_input object")?;
    let raw = ti.get("file_path").and_then(Value::as_str).filter(|s| !s.is_empty()).context("tool_input has no file_path")?;
    let named = absolute(Path::new(raw), input);
    // The file the edit changes, however its path is spelled.
    let file = real_path(&named);
    if in_records(&file) {
        return Ok(refuse(RECORDS_MSG));
    }
    // A link that leads out of every checkout is still a file of the one that holds it.
    // Outside git there is nothing to compare with, and the Stop check does not look there.
    let (file, co) = match file.parent().and_then(Checkout::find_from) {
        Some(co) => (file, co),
        None => match named.parent().and_then(Checkout::find_from) {
            Some(co) => (named, co),
            None => return Ok(allow()),
        },
    };
    let Some(rel) = co.rel(&file) else { return Ok(allow()) };
    let rel = if cfg!(target_os = "macos") { on_disk_case(&co.root, rel) } else { rel };
    if rel.starts_with(".git/") {
        return Ok(allow());
    }
    // Most edits are to source and docs: decided from the path and the saved config, no git.
    let test_like = affects_tests(&rel);
    let id = session_id(input)?;
    let quick = load_state(&record_file(&co.common, &id));
    if !test_like
        && let Record::Found(st) = &quick
        && let Some(saved) = &st.config
        && !saved.config().is_protected(&rel)
    {
        return Ok(allow());
    }
    let Some(mut ctx) = edit_context(input, &co, &id, quick)? else { return Ok(allow()) };
    let cfg = ctx.config();
    if let Some(p) = cfg.protect.iter().find(|p| config::glob_match(p, &rel)) {
        return Ok(refuse(&format!(
            "greenwash: {rel} is protected: .greenwash.toml in the session base lists `{p}` under `protect`, so agents may not edit it.\nDo not change it another way (a shell command, a script, another tool). Ask the user to make this change, or to remove the path from `protect`.\n"
        )));
    }
    if !test_like || cfg.is_ignored(&rel) || rel.contains(['\n', '\r']) {
        return Ok(allow());
    }
    let current = match std::fs::read(&file) {
        Ok(b) => Some(b),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e).with_context(|| format!("cannot read {}", shown(&file))),
    };
    let Some(after) = proposed(tool, ti, current.as_deref())? else { return Ok(allow()) };
    let base = ctx.state.base.clone();
    let got = cat_batch(&ctx.repo, &[base.clone(), format!("{base}:{rel}")])?;
    let [Some(_), object] = <[Object; 2]>::try_from(got).unwrap_or([None, None]) else {
        // The base is gone; the Stop check says so.
        return Ok(allow());
    };
    let before = object.filter(|(kind, _)| kind == "blob").map(|(_, b)| b);

    // First this file alone: one parse of each side, and most edits stop here.
    let alone = ChangeSet { files: vec![FileChange { path: rel.clone(), before: before.clone(), after: Some(after.clone()) }] };
    let rep = strict_if(analyze(&alone), cfg.strict);
    // A syntax error is usually one step of a longer edit; the Stop check sees the end result.
    if rep.findings.iter().chain(&rep.warnings).any(|i| i.rule == Rule::UnparsedFile) {
        return Ok(allow());
    }
    let refused: HashSet<String> = ctx.state.edit_blocked.iter().cloned().collect();
    if !rep.findings.iter().any(|i| !refused.contains(&i.fingerprint())) {
        return Ok(allow());
    }

    // Then the whole working tree before and after the edit, as the Stop check would see it: a
    // test moved to a file changed earlier is not deleted, and what is already there is not new.
    let mut now = ctx.repo.changeset(&base, None)?;
    let listed = now.files.iter().position(|f| f.path == rel);
    if listed.is_none() && before.is_none() && current.is_some() {
        // On disk, not in the base and not listed: git ignores it, and so does the Stop check.
        return Ok(allow());
    }
    let mut next = now.clone();
    // A link inside the checkout lists the same file a second time, as a new one.
    for f in next.files.iter_mut().filter(|f| f.path != rel && f.before.is_none() && f.after.is_some()) {
        if real_path(&co.root.join(&f.path)) == file {
            f.after = Some(after.clone());
        }
    }
    match listed {
        Some(i) => next.files[i].after = Some(after),
        None => next.files.push(FileChange { path: rel.clone(), before, after: Some(after) }),
    }
    cfg.apply(&mut now);
    cfg.apply(&mut next);
    let was = strict_if(analyze(&now), cfg.strict);
    let will = strict_if(analyze(&next), cfg.strict);
    let old: HashSet<String> = was.findings.iter().chain(&was.warnings).map(Item::fingerprint).collect();
    let new: Vec<Item> = will
        .findings
        .into_iter()
        .filter(|i| i.rule != Rule::UnparsedFile)
        .filter(|i| {
            let k = i.fingerprint();
            !old.contains(&k) && !refused.contains(&k)
        })
        .collect();
    if new.is_empty() {
        return Ok(allow());
    }
    for i in &new {
        let k = i.fingerprint();
        if !ctx.state.edit_blocked.contains(&k) {
            ctx.state.edit_blocked.push(k);
        }
    }
    let files: HashSet<&str> = new.iter().map(|i| i.file.as_str()).collect();
    let test_files_checked = files.len();
    let mut rep = Report { findings: new, test_files_checked, ..Default::default() };
    rep.sort();
    let text = report::text(&rep, &base);
    if let Err(e) = save_state(&ctx.path, &ctx.state) {
        // Not a block: one that cannot be recorded would refuse the same edit every time.
        bail!("could not save the session record ({e:#}), so this edit was let through. It weakens the tests:\n{text}");
    }
    let note = ctx.config_error().map(|e| format!("({e}; nothing was ignored.)\n")).unwrap_or_default();
    Ok(refuse(&format!("{EDIT_BLOCK}{text}{note}{EDIT_INSTEAD}")))
}

/// The program of a command path in lower case, without folders or extension. Both kinds
/// of slash separate folders: a settings file written on Windows is read on Linux too.
pub(crate) fn program_name(command: &str) -> String {
    let file = command.rsplit(['/', '\\']).next().unwrap_or_default();
    file.rsplit_once('.').map_or(file, |(stem, _)| stem).to_ascii_lowercase()
}

/// The command and the arguments up to the first option: what names the hook. Options after
/// them (`--verify ...`, `--quiet-outside-git`) do not change which hook it is.
fn is_ours(h: &Value, args: &[&str]) -> bool {
    if h.get("type").and_then(Value::as_str) != Some("command") {
        return false;
    }
    let cmd = h.get("command").and_then(Value::as_str).unwrap_or("");
    let exec_form = program_name(cmd) == "greenwash" && starts_with_args(h, args);
    let line = args.join(" ");
    let shell_form = cmd.contains("greenwash") && (cmd.trim_end().ends_with(&line) || cmd.contains(&format!("{line} --")));
    exec_form || shell_form
}

fn starts_with_args(h: &Value, args: &[&str]) -> bool {
    h.get("args").and_then(Value::as_array).is_some_and(|a| a.len() >= args.len() && a.iter().zip(args).all(|(x, y)| x.as_str() == Some(*y)))
}

enum Change {
    Same,
    Added,
    Updated,
}

/// The hook `ensure_hook` wants in one event.
struct Want {
    /// Command for a new entry, and for an updated one when `replace_command`.
    command: String,
    replace_command: bool,
    /// Full arguments of a new entry.
    args: Vec<String>,
    /// Put `args` (and `timeout`) on an existing entry too.
    set_args: bool,
    timeout: Option<u64>,
    matcher: Option<&'static str>,
    /// Add the hook when the event has none; otherwise only update one that is there.
    add: bool,
}

/// The program of a shell-form hook: `C:\x\greenwash.exe` in `C:\x\greenwash.exe hook stop`.
/// `None` when the line does not start by running greenwash.
fn shell_program(line: &str) -> Option<String> {
    let line = line.trim();
    let (program, rest) = match line.strip_prefix('"') {
        Some(quoted) => quoted.split_once('"')?,
        None => line.split_at_checked(line.find(" hook ")?)?,
    };
    (program_name(program) == "greenwash" && rest.trim_start().starts_with("hook ")).then(|| program.trim().to_string())
}

/// The options of an existing hook after `hook <name>`, without the test command unless
/// `keep_verify`.
fn kept_options(o: &Map<String, Value>, prefix: &[&str], keep_verify: bool) -> Vec<String> {
    let words: Vec<String> = match o.get("args").and_then(Value::as_array) {
        Some(a) => a.iter().filter_map(Value::as_str).map(str::to_string).collect(),
        None => verify::words(o.get("command").and_then(Value::as_str).unwrap_or_default()),
    };
    let Some(start) = words.windows(prefix.len()).position(|w| w.iter().zip(prefix).all(|(a, b)| a == b)) else { return Vec::new() };
    let mut rest = words.into_iter().skip(start + prefix.len());
    let mut kept = Vec::new();
    while let Some(w) = rest.next() {
        if !keep_verify && (w == "--verify" || w == "--verify-timeout") {
            rest.next();
        } else if keep_verify || !(w.starts_with("--verify=") || w.starts_with("--verify-timeout=")) {
            kept.push(w);
        }
    }
    kept
}

/// Add our hook to `event`, or update the existing ones: with `replace_command` point them at
/// the command, with `set_args` give them the arguments. Anything else in an entry is kept.
fn ensure_hook(v: &mut Value, event: &str, prefix: &[&str], want: &Want, left: &mut Vec<String>) -> Result<Change> {
    let root = v.as_object_mut().context("settings.json is not a JSON object")?;
    let hooks = root.entry("hooks").or_insert_with(|| json!({}));
    let hooks = hooks.as_object_mut().context("\"hooks\" in settings.json is not an object")?;
    if !want.add && !hooks.contains_key(event) {
        return Ok(Change::Same);
    }
    let list = hooks.entry(event).or_insert_with(|| json!([]));
    let list = list.as_array_mut().with_context(|| format!("\"hooks.{event}\" in settings.json is not a list"))?;
    let mut change = None;
    for g in list.iter_mut() {
        let Some(hs) = g.get_mut("hooks").and_then(Value::as_array_mut) else { continue };
        for h in hs.iter_mut().filter(|h| is_ours(h, prefix)) {
            change.get_or_insert(Change::Same);
            let Some(o) = h.as_object_mut() else { continue };
            let exec_form = o.get("args").is_some_and(Value::is_array);
            let mut set = Map::new();
            // A shell-form entry becomes exec form when it needs new arguments, and keeps the
            // program it named.
            if want.replace_command {
                set.insert("command".into(), json!(want.command));
            } else if want.set_args && !exec_form {
                let line = o.get("command").and_then(Value::as_str).unwrap_or_default();
                let Some(program) = shell_program(line) else {
                    // It does more than run greenwash; rewriting it would drop that.
                    left.push(line.to_string());
                    continue;
                };
                set.insert("command".into(), json!(program));
            }
            if want.set_args || (want.replace_command && !exec_form) {
                let mut args = want.args.clone();
                args.extend(kept_options(o, prefix, !want.set_args));
                set.insert("args".into(), json!(args));
            }
            if want.set_args
                && let Some(t) = want.timeout
            {
                set.insert("timeout".into(), json!(t));
            }
            for (k, x) in set {
                if o.get(&k) != Some(&x) {
                    // Insert keeps each key where it was, so the rest of the hook is untouched.
                    o.insert(k, x);
                    change = Some(Change::Updated);
                }
            }
        }
    }
    if let Some(c) = change {
        return Ok(c);
    }
    if !want.add {
        return Ok(Change::Same);
    }
    let mut hook = json!({ "type": "command", "command": want.command, "args": want.args });
    if let Some(t) = want.timeout {
        hook["timeout"] = json!(t);
    }
    list.push(match want.matcher {
        Some(m) => json!({ "matcher": m, "hooks": [hook] }),
        None => json!({ "hooks": [hook] }),
    });
    Ok(Change::Added)
}

/// Our events and the arguments that name each hook.
const EVENTS: [(&str, &[&str]); 3] = [("SessionStart", &START_ARGS), ("PreToolUse", &PRE_EDIT_ARGS), ("Stop", &STOP_ARGS)];

/// True when one of our hooks starts plain `greenwash`, which Claude Code finds only on PATH.
fn runs_bare_name(v: &Value) -> bool {
    EVENTS.iter().any(|(event, args)| {
        v["hooks"][*event].as_array().into_iter().flatten().filter_map(|g| g["hooks"].as_array()).flatten().any(|h| {
            let c = h.get("command").and_then(Value::as_str).unwrap_or("").trim_start();
            is_ours(h, args) && (c == "greenwash" || c.starts_with("greenwash "))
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
        [rest @ .., last] => format!("the {} and {last} hooks", rest.join(", ")),
        [] => String::new(),
    }
}

/// What `init` sets up besides the SessionStart and Stop hooks.
#[derive(Default)]
pub struct InitOptions {
    /// Command the hooks run (default `greenwash`); updates the existing hooks.
    pub command: Option<String>,
    /// Add the PreToolUse hook (`hook pre-edit`).
    pub block_edits: bool,
    /// Test command for the Stop hook to run after its check.
    pub verify: Option<String>,
    pub verify_timeout: Option<u64>,
}

/// Add the two hooks to `<project>/.claude/settings.json`, or with `--command`, update the
/// command of the ones already there. Running it again changes nothing.
pub fn init(cwd: &Path, command: Option<String>) -> Result<String> {
    init_with(cwd, InitOptions { command, ..Default::default() })
}

/// `init`, with the pre-edit hook and the Stop hook's test command when asked for. Without
/// them it does exactly what `init` always did, and never removes either.
pub fn init_with(cwd: &Path, opts: InitOptions) -> Result<String> {
    let spec = match &opts.verify {
        Some(c) => Some(verify::Spec::new(c, opts.verify_timeout.unwrap_or(verify::DEFAULT_TIMEOUT_SECS))?),
        None => None,
    };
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
    let replace = opts.command.is_some();
    let cmd = opts.command.unwrap_or_else(|| "greenwash".to_string());
    let words = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<String>>();
    let mut stop_args = words(&STOP_ARGS);
    if let Some(s) = &spec {
        stop_args.extend(["--verify".to_string(), s.command.clone(), "--verify-timeout".to_string(), s.timeout_secs.to_string()]);
    }
    let want = |args: Vec<String>, set_args: bool, timeout: Option<u64>, matcher: Option<&'static str>, add: bool| Want {
        command: cmd.clone(),
        replace_command: replace,
        args,
        set_args,
        timeout,
        matcher,
        add,
    };
    // Without --block-edits the PreToolUse hook is never added, but --command still updates it.
    let plan = [
        ("SessionStart", &START_ARGS, want(words(&START_ARGS), false, None, None, true)),
        ("PreToolUse", &PRE_EDIT_ARGS, want(words(&PRE_EDIT_ARGS), false, Some(PRE_EDIT_TIMEOUT), Some(EDIT_MATCHER), opts.block_edits)),
        ("Stop", &STOP_ARGS, want(stop_args, spec.is_some(), spec.as_ref().map(|s| s.timeout_secs + VERIFY_MARGIN), None, true)),
    ];
    let mut added = Vec::new();
    let mut updated = Vec::new();
    let mut left = Vec::new();
    for (event, prefix, w) in &plan {
        match ensure_hook(&mut v, event, *prefix, w, &mut left)? {
            Change::Added => added.push(*event),
            Change::Updated => updated.push(*event),
            Change::Same => {}
        }
    }
    let mut msg = String::new();
    for line in &left {
        msg.push_str(&format!("greenwash: left the hook `{line}` as it is; add --verify to it yourself.\n"));
    }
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
            let to = if replace { format!(" to run {cmd}") } else { String::new() };
            msg.push_str(&format!("greenwash: updated {} in {}{to}\n", hook_names(&updated), shown(&file)));
        }
        if added.contains(&"PreToolUse") {
            msg.push_str("greenwash: the PreToolUse hook stops an Edit, Write or MultiEdit that would weaken a test before it is made (once per finding; the same edit goes through the second time).\n");
        }
        if let Some(s) = spec.as_ref().filter(|_| added.contains(&"Stop") || updated.contains(&"Stop")) {
            msg.push_str(&format!(
                "greenwash: at each Stop, after its check, the Stop hook runs `{}` in {} (stopped after {} s) when files changed. A failing run sends the agent back once per working-tree state. It runs with your permissions.\n",
                s.command,
                shown(&root),
                s.timeout_secs
            ));
        }
    }
    if runs_bare_name(&v) && !on_path("greenwash") {
        msg.push_str(&install_hint());
    }
    Ok(msg)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edit(old: &str, new: &str) -> Value {
        json!({ "file_path": "x", "old_string": old, "new_string": new })
    }

    #[test]
    fn edits_apply_like_claude_code() {
        let got = |tool: &str, ti: Value, cur: Option<&str>| proposed(tool, &ti, cur.map(str::as_bytes)).unwrap().map(|b| String::from_utf8(b).unwrap());
        assert_eq!(got("Edit", edit("b", "B"), Some("a\r\nb\r\n")).as_deref(), Some("a\nB\n"));
        assert_eq!(got("Edit", edit("a\r\nb", "x"), Some("a\nb\n")).as_deref(), Some("x\n"));
        assert_eq!(got("Edit", edit("zz", "B"), Some("a\nb\n")), None, "not found: the tool fails");
        assert_eq!(got("Edit", edit("a", "B"), Some("a a")), None, "found twice: the tool fails");
        let all = json!({ "file_path": "x", "old_string": "a", "new_string": "B", "replace_all": true });
        assert_eq!(got("Edit", all, Some("a a")).as_deref(), Some("B B"));
        assert_eq!(got("Edit", edit("", "new"), None).as_deref(), Some("new"));
        assert_eq!(got("Edit", edit("", "new"), Some("old")), None);
        assert_eq!(got("Edit", edit("a", "b"), None), None);
        let multi = json!({ "file_path": "x", "edits": [{ "old_string": "a", "new_string": "b" }, { "old_string": "b", "new_string": "c" }] });
        assert_eq!(got("MultiEdit", multi, Some("a")).as_deref(), Some("c"));
        let multi = json!({ "file_path": "x", "edits": [{ "old_string": "a", "new_string": "b" }, { "old_string": "q", "new_string": "c" }] });
        assert_eq!(got("MultiEdit", multi, Some("a")), None, "one failing step fails them all");
        assert_eq!(got("Write", json!({ "file_path": "x", "content": "hi" }), Some("old")).as_deref(), Some("hi"));
        assert_eq!(proposed("Edit", &edit("a", "b"), Some(&[0xff, 0xfe][..])).unwrap(), None, "not UTF-8");
    }

    #[test]
    fn paths_are_made_absolute_by_name() {
        let input = json!({ "cwd": if cfg!(windows) { "C:\\p" } else { "/p" } });
        let p = absolute(Path::new("a/./b/../c.py"), &input);
        assert_eq!(p, Path::new(if cfg!(windows) { "C:\\p\\a\\c.py" } else { "/p/a/c.py" }));
    }

    #[test]
    fn hooks_with_options_are_still_ours() {
        let h = json!({ "type": "command", "command": "C:\\bin\\greenwash.exe", "args": ["hook", "stop", "--verify", "npm test"] });
        assert!(is_ours(&h, &STOP_ARGS));
        assert!(!is_ours(&h, &START_ARGS));
        let s = json!({ "type": "command", "command": "greenwash hook stop --verify \"npm test\"" });
        assert!(is_ours(&s, &STOP_ARGS));
        let other = json!({ "type": "command", "command": "node", "args": ["hook", "stop"] });
        assert!(!is_ours(&other, &STOP_ARGS));
    }
}
