//! Hooks for coding agents other than Claude Code: `init --agent <name>` and
//! `hook session-start|stop --agent <name>`.
//!
//! Each agent documents a session-start event and a stop event whose command can send the agent
//! back with a message. The agent's hook input is turned into the input the Claude Code hooks in
//! [`crate::hooks`] read, so session records, the base, and the once-per-finding rule are the same
//! code; the answer is then written in that agent's own output contract. Records live beside the
//! Claude ones under the id `<agent>-<session id>`, so two agents (or one agent that also runs
//! `.claude/settings.json`) never use up each other's blocks.

use std::path::Path;

use anyhow::{Context, Result, bail};
use serde_json::{Map, Value, json};

use crate::git::Repo;
use crate::hooks::{self, SessionState};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Agent {
    Codex,
    Copilot,
    Cursor,
    Devin,
    Gemini,
}

/// Where an agent keeps its project hooks and how an entry is laid out.
struct Spec {
    /// Config file, relative to the git root.
    file: &'static [&'static str],
    /// Key that holds the event map; `None` when the whole file is the event map.
    root: Option<&'static str>,
    /// The file needs `"version": 1` at the top.
    version: bool,
    /// Events hold groups (`[{ "hooks": [entry] }]`, the Claude layout) instead of entries.
    grouped: bool,
    start: &'static str,
    stop: &'static str,
    /// Environment variable with the project folder, when the agent documents one.
    project_env: Option<&'static str>,
    /// The agent also runs the Claude Code hooks in `.claude/settings.json`.
    reads_claude: bool,
}

/// Keys of an entry that say what it runs. Updating an entry replaces these and keeps the rest.
const COMMAND_KEYS: [&str; 5] = ["command", "bash", "powershell", "exec", "args"];

/// The line `hooks::stop` adds when it blocks without being able to record the block.
const SAVE_FAILED: &str = "could not save the session record";

const LATE_NOTE: &str = "no session record existed at the first check of this session (its session-start hook did not run, or the record was removed), so the base is the commit of that time and changes committed before it are not checked";

impl Agent {
    pub fn name(self) -> &'static str {
        match self {
            Agent::Codex => "codex",
            Agent::Copilot => "copilot",
            Agent::Cursor => "cursor",
            Agent::Devin => "devin",
            Agent::Gemini => "gemini",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Agent::Codex => "Codex",
            Agent::Copilot => "GitHub Copilot",
            Agent::Cursor => "Cursor",
            Agent::Devin => "Devin",
            Agent::Gemini => "Gemini CLI",
        }
    }

    /// Docs: Codex https://developers.openai.com/codex/hooks, Copilot
    /// https://docs.github.com/en/copilot/reference/hooks-configuration, Cursor
    /// https://cursor.com/docs/agent/hooks, Devin https://docs.devin.ai/cli/extensibility/hooks/overview,
    /// Gemini CLI https://geminicli.com/docs/hooks/reference/.
    fn spec(self) -> Spec {
        match self {
            Agent::Codex => Spec {
                file: &[".codex", "hooks.json"],
                root: Some("hooks"),
                version: false,
                grouped: true,
                start: "SessionStart",
                stop: "Stop",
                project_env: None,
                reads_claude: false,
            },
            Agent::Copilot => Spec {
                file: &[".github", "hooks", "greenwash.json"],
                root: Some("hooks"),
                version: true,
                grouped: false,
                start: "sessionStart",
                stop: "agentStop",
                project_env: None,
                reads_claude: true,
            },
            Agent::Cursor => Spec {
                file: &[".cursor", "hooks.json"],
                root: Some("hooks"),
                version: true,
                grouped: false,
                start: "sessionStart",
                stop: "stop",
                project_env: Some("CURSOR_PROJECT_DIR"),
                reads_claude: true,
            },
            Agent::Devin => Spec {
                file: &[".devin", "hooks.v1.json"],
                root: None,
                version: false,
                grouped: true,
                start: "SessionStart",
                stop: "Stop",
                project_env: Some("DEVIN_PROJECT_DIR"),
                reads_claude: true,
            },
            Agent::Gemini => Spec {
                file: &[".gemini", "settings.json"],
                root: Some("hooks"),
                version: false,
                grouped: true,
                start: "SessionStart",
                stop: "AfterAgent",
                project_env: Some("GEMINI_PROJECT_DIR"),
                reads_claude: false,
            },
        }
    }

    /// Input fields that hold the session id, in order of preference.
    fn id_keys(self) -> &'static [&'static str] {
        match self {
            // `conversation_id` is on every event; `sessionStart` also sends it as `session_id`.
            Agent::Cursor => &["conversation_id", "session_id"],
            // The camelCase events (`sessionStart`, `agentStop`) send camelCase fields.
            Agent::Copilot => &["sessionId", "session_id"],
            _ => &["session_id"],
        }
    }

    /// Nothing to say: the agent stops normally.
    fn quiet(self) -> Reply {
        match self {
            // Both parse stdout as JSON on exit 0.
            Agent::Gemini | Agent::Cursor => Reply::new(0, "{}\n", ""),
            Agent::Codex | Agent::Copilot | Agent::Devin => Reply::new(0, "", ""),
        }
    }

    /// Tell the user without sending the agent back.
    fn report(self, msg: &str) -> Reply {
        match self {
            Agent::Codex | Agent::Gemini => Reply::new(0, &json_line(json!({ "systemMessage": msg })), ""),
            // No documented field shows a stop hook's text to the user; stderr goes to the hook log.
            Agent::Cursor => Reply::new(0, "{}\n", &with_newline(msg)),
            Agent::Copilot | Agent::Devin => Reply::new(0, "", &with_newline(msg)),
        }
    }

    /// Send the agent back with `msg` as its next instruction.
    fn block(self, msg: &str) -> Reply {
        let msg = msg.trim_end();
        let v = match self {
            Agent::Cursor => json!({ "followup_message": msg }),
            Agent::Gemini => json!({ "decision": "deny", "reason": msg }),
            Agent::Codex | Agent::Copilot | Agent::Devin => json!({ "decision": "block", "reason": msg }),
        };
        Reply::new(0, &json_line(v), "")
    }

    /// A tool error, in the form each agent documents as "go on, show a warning". Never a block.
    pub fn error(self, e: &anyhow::Error) -> Reply {
        let msg = format!("greenwash: hook error: {e:#}");
        match self {
            // Codex documents exit 0 with `systemMessage` as a warning; it does not say what other
            // exit codes do for Stop.
            Agent::Codex => Reply::new(0, &json_line(json!({ "systemMessage": msg })), &with_newline(&msg)),
            Agent::Copilot | Agent::Cursor | Agent::Devin | Agent::Gemini => Reply::new(1, "", &with_newline(&msg)),
        }
    }
}

pub struct Reply {
    pub code: u8,
    pub stdout: String,
    pub stderr: String,
}

impl Reply {
    fn new(code: u8, stdout: &str, stderr: &str) -> Reply {
        Reply { code, stdout: stdout.to_string(), stderr: stderr.to_string() }
    }
}

fn json_line(v: Value) -> String {
    v.to_string() + "\n"
}

fn with_newline(s: &str) -> String {
    format!("{}\n", s.trim_end())
}

fn field<'a>(v: &'a Value, keys: &[&str]) -> Option<&'a str> {
    keys.iter().find_map(|k| v.get(*k).and_then(Value::as_str).filter(|s| !s.is_empty()))
}

/// The project folder: the agent's own environment variable, then the input `cwd`, then the
/// first workspace root (Cursor). `hooks::discover` still tries `CLAUDE_PROJECT_DIR` first.
fn project_dir(agent: Agent, input: &Value) -> Option<String> {
    let env = agent.spec().project_env.and_then(std::env::var_os).filter(|s| !s.is_empty()).map(|s| s.to_string_lossy().into_owned());
    let root = input.get("workspace_roots").and_then(Value::as_array).and_then(|a| a.first()).and_then(Value::as_str).filter(|s| !s.is_empty());
    env.or_else(|| field(input, &["cwd"]).map(String::from)).or_else(|| root.map(String::from))
}

/// The input the Claude Code hooks read: `session_id`, `cwd` and `source`.
fn claude_input(agent: Agent, input: &Value) -> Result<Value> {
    let keys = agent.id_keys();
    let id = field(input, keys).with_context(|| format!("hook input has no {}", keys.join(" or ")))?;
    let mut v = json!({ "session_id": format!("{}-{id}", agent.name()) });
    if let Some(dir) = project_dir(agent, input) {
        v["cwd"] = json!(dir);
    }
    if let Some(source) = field(input, &["source"]) {
        v["source"] = json!(source);
    }
    Ok(v)
}

/// A stop with no record (the session-start hook did not run, as in Cursor cloud agents, or
/// greenwash was installed mid-session) saves HEAD as the base, so later stops still see what
/// the agent commits from then on. Every stop shows the note.
fn ensure_record(claude: &Value) -> Result<()> {
    let id = claude["session_id"].as_str().unwrap_or_default();
    let repo = hooks::discover(claude)?;
    let path = hooks::state_path(&repo, id)?;
    match std::fs::symlink_metadata(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        // Present, or unreadable: `hooks::stop` reports it.
        _ => return Ok(()),
    }
    let st = SessionState {
        base: repo.resolve("HEAD")?,
        session_id: id.to_string(),
        source: "stop".to_string(),
        created_unix: hooks::now_unix(),
        root: repo.root.to_string_lossy().into_owned(),
        note: LATE_NOTE.to_string(),
        blocked: Vec::new(),
    };
    // If it cannot be written, `hooks::stop` reports the missing record itself.
    let _ = hooks::write_atomic(&path, (serde_json::to_string_pretty(&st)? + "\n").as_bytes());
    Ok(())
}

/// Save the session's base. Never blocks the session.
pub fn session_start(agent: Agent, input: &Value) -> Reply {
    match claude_input(agent, input).and_then(|c| hooks::session_start(&c)) {
        Ok(()) => agent.quiet(),
        Err(e) => agent.error(&e),
    }
}

/// Check the session's changes and send the agent back once per new finding.
pub fn stop(agent: Agent, input: &Value) -> Reply {
    stop_inner(agent, input).unwrap_or_else(|e| agent.error(&e))
}

fn stop_inner(agent: Agent, input: &Value) -> Result<Reply> {
    // Cursor also runs `stop` when the user aborts the turn or it fails. Check finished turns only,
    // so a finding is not spent on a follow-up the agent never acts on.
    if agent == Agent::Cursor && field(input, &["status"]).is_some_and(|s| s != "completed") {
        return Ok(agent.quiet());
    }
    let claude = claude_input(agent, input)?;
    ensure_record(&claude)?;
    let out = hooks::stop(&claude)?;
    if out.code == 2 {
        // Without a record every stop blocks again. Claude Code and Copilot cap that loop, Cursor
        // has `loop_limit`, but Codex, Gemini CLI and Devin document no cap: once the turn was
        // already sent back, report instead.
        let again = input.get("stop_hook_active").and_then(Value::as_bool).unwrap_or(false)
            || input.get("loop_count").and_then(Value::as_u64).is_some_and(|n| n > 0);
        if again && out.stderr.contains(SAVE_FAILED) {
            return Ok(agent.report(&out.stderr));
        }
        return Ok(agent.block(&out.stderr));
    }
    if out.stdout.trim().is_empty() {
        return Ok(agent.quiet());
    }
    let v: Value = serde_json::from_str(out.stdout.trim()).context("unexpected output from the stop check")?;
    Ok(agent.report(v["systemMessage"].as_str().unwrap_or_default()))
}

enum Change {
    Same,
    Added,
    Updated,
}

/// The command an entry's text runs ends with our arguments, or its exec form runs greenwash
/// with exactly them.
fn is_ours(e: &Value, args: &[&str]) -> bool {
    let Some(o) = e.as_object() else { return false };
    if o.get("type").and_then(Value::as_str).is_some_and(|t| t != "command") {
        return false;
    }
    if let Some(exec) = o.get("exec").and_then(Value::as_str) {
        let stem = Path::new(exec).file_stem().and_then(|s| s.to_str()).unwrap_or("").to_ascii_lowercase();
        let same = o.get("args").and_then(Value::as_array).is_some_and(|a| a.len() == args.len() && a.iter().zip(args).all(|(x, y)| x.as_str() == Some(*y)));
        if stem == "greenwash" && same {
            return true;
        }
    }
    let line = args.join(" ");
    ["command", "bash", "powershell"]
        .iter()
        .filter_map(|k| o.get(*k).and_then(Value::as_str))
        .any(|c| c.contains("greenwash") && c.trim_end().ends_with(&line))
}

/// A command name that every shell reads as one word.
fn plain(cmd: &str) -> bool {
    !cmd.is_empty() && cmd.chars().all(|c| c.is_ascii_alphanumeric() || "-_./:+".contains(c) || (cfg!(windows) && c == '\\'))
}

/// The entry that runs `cmd args`.
fn entry(agent: Agent, cmd: &str, args: &[&str]) -> Result<Map<String, Value>> {
    let rest = args.join(" ");
    let line = if plain(cmd) {
        format!("{cmd} {rest}")
    } else if agent == Agent::Copilot {
        // Copilot CLI runs `exec` + `args` without a shell, so nothing needs quoting.
        let v = json!({ "type": "command", "exec": cmd, "args": args });
        return Ok(v.as_object().cloned().unwrap_or_default());
    } else if !cfg!(windows) {
        format!("'{}' {rest}", cmd.replace('\'', "'\\''"))
    } else if agent == Agent::Cursor {
        // Cursor runs hook commands through PowerShell on Windows.
        // PowerShell also ends a single-quoted string at the curly quotes.
        let quoted: String = cmd
            .chars()
            .map(|c| if matches!(c, '\'' | '\u{2018}'..='\u{201b}') { format!("{c}{c}") } else { c.to_string() })
            .collect();
        format!("& '{quoted}' {rest}")
    } else {
        bail!(
            "--command {cmd} needs quoting, and the {} docs do not say which shell runs hook commands on Windows. Put greenwash on PATH and run init without --command, or use a path without spaces or quotes; nothing was written",
            agent.title()
        );
    };
    let v = match agent {
        Agent::Cursor => json!({ "command": line }),
        Agent::Gemini => {
            let name = if args.contains(&"stop") { "greenwash-stop" } else { "greenwash-session-start" };
            json!({ "name": name, "type": "command", "command": line })
        }
        Agent::Codex | Agent::Copilot | Agent::Devin => json!({ "type": "command", "command": line }),
    };
    Ok(v.as_object().cloned().unwrap_or_default())
}

fn same_command(e: &Value, want: &Map<String, Value>) -> bool {
    COMMAND_KEYS.iter().all(|k| e.get(*k) == want.get(*k))
}

/// The event map of the config, created if missing.
fn events_mut<'a>(v: &'a mut Value, spec: &Spec, file: &str) -> Result<&'a mut Map<String, Value>> {
    let top = v.as_object_mut().with_context(|| format!("{file} is not a JSON object"))?;
    match spec.root {
        Some(k) => top.entry(k).or_insert_with(|| json!({})).as_object_mut().with_context(|| format!("\"{k}\" in {file} is not an object")),
        None => Ok(top),
    }
}

/// Add our entry to `event`, or, with `replace`, point every existing one at the wanted command.
fn ensure(v: &mut Value, spec: &Spec, file: &str, event: &str, want: &Map<String, Value>, args: &[&str], replace: bool) -> Result<Change> {
    let events = events_mut(v, spec, file)?;
    let list = events.entry(event).or_insert_with(|| json!([]));
    let list = list.as_array_mut().with_context(|| format!("\"{event}\" in {file} is not a list"))?;
    let mut change = None;
    for item in list.iter_mut() {
        let entries: Vec<&mut Value> = if spec.grouped {
            match item.get_mut("hooks").and_then(Value::as_array_mut) {
                Some(hs) => hs.iter_mut().collect(),
                None => continue,
            }
        } else {
            vec![item]
        };
        for e in entries.into_iter().filter(|e| is_ours(e, args)) {
            change.get_or_insert(Change::Same);
            if replace
                && !same_command(e, want)
                && let Some(o) = e.as_object_mut()
            {
                for k in COMMAND_KEYS.iter().filter(|k| !want.contains_key(**k)) {
                    o.shift_remove(*k);
                }
                // Insert keeps each key where it was, so the rest of the entry is untouched.
                for k in COMMAND_KEYS {
                    if let Some(x) = want.get(k) {
                        o.insert(k.to_string(), x.clone());
                    }
                }
                change = Some(Change::Updated);
            }
        }
    }
    if let Some(c) = change {
        return Ok(c);
    }
    let e = Value::Object(want.clone());
    list.push(if spec.grouped { json!({ "hooks": [e] }) } else { e });
    Ok(Change::Added)
}

/// Our entries for `event` (none when the layout is not what we expect).
fn ours<'a>(v: &'a Value, spec: &Spec, event: &str, args: &[&str]) -> Vec<&'a Value> {
    let events = match spec.root {
        Some(k) => &v[k],
        None => v,
    };
    let items = events[event].as_array().into_iter().flatten();
    let entries: Vec<&Value> = if spec.grouped { items.filter_map(|g| g["hooks"].as_array()).flatten().collect() } else { items.collect() };
    entries.into_iter().filter(|e| is_ours(e, args)).collect()
}

/// True when one of our entries starts plain `greenwash`, which the agent finds only on PATH.
fn runs_bare_name(v: &Value, spec: &Spec, all_args: &[[&str; 4]]) -> bool {
    [spec.start, spec.stop].iter().zip(all_args).any(|(event, args)| {
        ours(v, spec, event, args).iter().any(|e| {
            let c = e.get("command").and_then(Value::as_str).unwrap_or("").trim_start();
            c.starts_with("greenwash ") || e.get("exec").and_then(Value::as_str) == Some("greenwash")
        })
    })
}

/// The project's Claude Code settings already run greenwash at Stop.
fn claude_runs_greenwash(root: &Path) -> bool {
    ["settings.json", "settings.local.json"].iter().any(|name| {
        let Ok(text) = std::fs::read_to_string(root.join(".claude").join(name)) else { return false };
        let Ok(v) = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')) else { return false };
        v["hooks"]["Stop"].as_array().into_iter().flatten().filter_map(|g| g["hooks"].as_array()).flatten().any(|h| {
            let cmd = h.get("command").and_then(Value::as_str).unwrap_or("");
            cmd.contains("greenwash")
        })
    })
}

fn install_hint(agent: Agent) -> String {
    let (install, exe) = if cfg!(windows) {
        ("irm https://raw.githubusercontent.com/Unknown-333/Greenwash/main/install.ps1 | iex", "greenwash.exe")
    } else {
        ("curl -fsSL https://raw.githubusercontent.com/Unknown-333/Greenwash/main/install.sh | sh", "greenwash")
    };
    format!(
        "greenwash: note: `greenwash` is not on PATH, so {} cannot start it yet.\n  Install it with `{install}`\n  or run init again with --agent {} --command <full path to {exe}>.\n",
        agent.title(),
        agent.name()
    )
}

fn hook_names(events: &[&str]) -> String {
    match events {
        [one] => format!("the {one} hook"),
        _ => format!("the {} hooks", events.join(" and ")),
    }
}

/// `text` with `//` and `/* */` comments outside strings blanked out.
fn without_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    let mut in_string = false;
    while let Some(c) = chars.next() {
        if in_string {
            out.push(c);
            if c == '\\' {
                out.extend(chars.next());
            } else if c == '"' {
                in_string = false;
            }
        } else if c == '/' && chars.peek() == Some(&'/') {
            while chars.peek().is_some_and(|&c| c != '\n') {
                chars.next();
            }
        } else if c == '/' && chars.peek() == Some(&'*') {
            chars.next();
            let mut last = ' ';
            for c in chars.by_ref() {
                if last == '*' && c == '/' {
                    break;
                }
                last = c;
            }
            out.push(' ');
        } else {
            in_string = c == '"';
            out.push(c);
        }
    }
    out
}

/// Add the session-start and stop hooks to the agent's project config, or with `--command`,
/// update the command of the ones already there. Running it again changes nothing.
pub fn init(agent: Agent, cwd: &Path, command: Option<String>) -> Result<String> {
    let spec = agent.spec();
    // The hooks read git history, so outside a repository they could only fail later.
    let root = Repo::discover(cwd)
        .context("init must run inside the git checkout of your project (the hooks need git); nothing was written")?
        .root;
    let file = spec.file.iter().fold(root.clone(), |p, part| p.join(part));
    let label = hooks::shown(&file);
    let original = if file.exists() { Some(std::fs::read(&file).with_context(|| format!("cannot read {label}"))?) } else { None };
    let fresh = || if spec.version { json!({ "version": 1 }) } else { json!({}) };
    let mut v: Value = match &original {
        Some(bytes) => {
            let t = String::from_utf8_lossy(bytes);
            let t = t.trim_start_matches('\u{feff}');
            // Gemini CLI allows comments in its settings file. Writing it back drops them
            // (the backup keeps the original).
            let t = if agent == Agent::Gemini { without_comments(t) } else { t.to_string() };
            if t.trim().is_empty() { fresh() } else { serde_json::from_str(&t).with_context(|| format!("{label} is not valid JSON; nothing was changed"))? }
        }
        None => fresh(),
    };
    let replace = command.is_some();
    let cmd = command.unwrap_or_else(|| "greenwash".to_string());
    let all_args = [["hook", "session-start", "--agent", agent.name()], ["hook", "stop", "--agent", agent.name()]];
    let mut added = Vec::new();
    let mut updated = Vec::new();
    for (event, args) in [spec.start, spec.stop].into_iter().zip(&all_args) {
        let want = entry(agent, &cmd, args)?;
        match ensure(&mut v, &spec, &label, event, &want, args, replace)? {
            Change::Added => added.push(event),
            Change::Updated => updated.push(event),
            Change::Same => {}
        }
    }
    let mut msg = String::new();
    if added.is_empty() && updated.is_empty() {
        msg.push_str(&format!("greenwash: {} hooks already in {label}; nothing changed.\n", agent.title()));
    } else {
        if spec.version
            && let Some(o) = v.as_object_mut()
        {
            o.entry("version").or_insert(json!(1));
        }
        if let Some(bytes) = &original {
            let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let mut backup = file.with_file_name(format!("{name}.greenwash-backup"));
            let mut n = 2;
            while backup.exists() {
                backup = file.with_file_name(format!("{name}.greenwash-backup-{n}"));
                n += 1;
            }
            std::fs::write(&backup, bytes).with_context(|| format!("cannot write backup {}", hooks::shown(&backup)))?;
            msg.push_str(&format!("greenwash: saved a backup to {}\n", hooks::shown(&backup)));
        }
        hooks::write_atomic(&file, (serde_json::to_string_pretty(&v)? + "\n").as_bytes())?;
        if !added.is_empty() {
            msg.push_str(&format!("greenwash: added {} to {label}\n", hook_names(&added)));
        }
        if !updated.is_empty() {
            msg.push_str(&format!("greenwash: updated {} in {label} to run {cmd}\n", hook_names(&updated)));
        }
        if agent == Agent::Codex {
            msg.push_str("greenwash: Codex runs new or changed project hooks only after you trust them: open /hooks in Codex and trust the greenwash hooks.\n");
        }
    }
    if spec.reads_claude && claude_runs_greenwash(&root) {
        msg.push_str(&format!(
            "greenwash: note: {} also runs the Claude Code hooks in .claude/settings.json, so each finding can be reported twice. If only {} works in this project, remove the greenwash hooks from .claude.\n",
            agent.title(),
            agent.title()
        ));
    }
    if runs_bare_name(&v, &spec, &all_args) && !hooks::on_path("greenwash") {
        msg.push_str(&install_hint(agent));
    }
    Ok(msg)
}
