use std::collections::HashSet;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, anyhow};
use clap::{Parser, Subcommand, ValueEnum};
use greenwash::model::{Item, Report};
use greenwash::{agents, analyze, config, fixture, git::Repo, hooks, report, scan, verify};

const ROOT_HELP: &str = "\
Examples:
  greenwash check                     HEAD vs the working tree (staged, unstaged, untracked)
  greenwash check --base main         everything since main
  greenwash check --base A --head B   two commits
  greenwash init                      add the Claude Code hooks to this project
  greenwash init --block-edits        also stop test edits that weaken a test before they are made
  greenwash init --verify \"npm test\"  also run the tests at each Stop
  greenwash init --agent cursor       add the hooks for another agent (see init --help)

Exit codes: 0 clean (warnings allowed), 1 findings, 2 tool error.
Rules and details: https://github.com/Unknown-333/Greenwash";

const CHECK_HELP: &str = "\
Run it inside the git checkout. Test files are found by the runners' default names
(*.test.*, *.spec.*, __tests__/, test*.py, *_test.py).
During a merge (MERGE_HEAD exists) with the default base, only problems found against
every parent are reported: changes the other branch brings in were checked there.

Examples:
  greenwash check
  greenwash check --staged
  greenwash check --base main
  greenwash check --base HEAD~1 --head HEAD --format json

Exit codes: 0 clean (warnings allowed), 1 findings, 2 tool error.";

const SCAN_HELP: &str = "\
Examples:
  greenwash scan              # the last 100 commits that touch tests or test settings
  greenwash scan -n 500 main  # more history, on another branch

Merge commits are not checked. Reads git history only; never runs the code. Exit codes: 0 nothing found, 1 findings, 2 error.";

const COMPARE_HELP: &str = "\
Paths inside each folder are read as repository paths, so the test-file names apply
(for example before/tests/test_cart.py and after/tests/test_cart.py).

Example:
  greenwash compare old-copy new-copy

Exit codes: 0 clean (warnings allowed), 1 findings, 2 tool error.";

const INIT_HELP: &str = "\
Writes .claude/settings.json at the git root (never the user-wide file), keeps existing
hooks, saves a backup before changing the file, and changes nothing when run again.
Run it inside the git checkout of your project.

Claude Code only:
  --block-edits    adds a PreToolUse hook on Edit, Write and MultiEdit. An edit that would weaken
                   a test is refused once per finding, with the reason; the same edit then goes
                   through. Paths under `protect` in .greenwash.toml are always refused.
  --verify CMD     the Stop hook runs CMD (cmd.exe on Windows, sh elsewhere) in the checkout
                   after its check, when files changed. A failing run sends the agent back once
                   per working-tree state; a passing one shows a receipt. The command comes only
                   from this option, never from a file in the repository. Nothing runs without it.
  Running init again without these options keeps them.

With --agent, writes that agent's project file instead (same rules):
  claude   .claude/settings.json          SessionStart, Stop
  codex    .codex/hooks.json              SessionStart, Stop
  copilot  .github/hooks/greenwash.json   sessionStart, agentStop
  cursor   .cursor/hooks.json             sessionStart, stop
  devin    .devin/hooks.v1.json           SessionStart, Stop (Devin CLI, Devin Desktop / Windsurf)
  gemini   .gemini/settings.json          SessionStart, AfterAgent";

#[derive(Parser)]
#[command(
    name = "greenwash",
    version,
    about = "Catch changes that weaken a test suite (Jest, Vitest, Mocha, node:test, pytest, unittest, Go, Rust, JUnit).",
    after_help = ROOT_HELP
)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Clone, Copy, ValueEnum, Default)]
enum Format {
    /// Readable report (default).
    #[default]
    Text,
    /// One JSON object with every finding and warning.
    Json,
    /// GitHub Actions annotations (`::error file=...`) followed by the text report.
    Github,
    /// SARIF 2.1.0, for GitHub code scanning (upload-sarif) and other SARIF tools.
    Sarif,
    /// Markdown, for a GitHub job summary or a pull request comment.
    Markdown,
}

#[derive(Subcommand)]
enum Cmd {
    /// Compare a base commit with the working tree (or with --head or --staged). Exit 0 clean, 1 findings, 2 error.
    #[command(after_help = CHECK_HELP)]
    Check {
        /// Base revision: a commit, branch or tag. The default, HEAD, checks only uncommitted changes.
        #[arg(long, default_value = "HEAD")]
        base: String,
        /// Compare with this revision instead of the working tree.
        #[arg(long)]
        head: Option<String>,
        /// Compare the base with the staged changes only (what `git commit` would record). Used by the pre-commit hook.
        #[arg(long, conflicts_with = "head")]
        staged: bool,
        /// Output format.
        #[arg(long, value_enum, default_value_t = Format::Text)]
        format: Format,
        /// Also append the Markdown report to this file, for example "$GITHUB_STEP_SUMMARY".
        #[arg(long, value_name = "FILE")]
        summary: Option<PathBuf>,
        /// Fail on warnings too: changed expected values, snapshots, time limits and test data.
        #[arg(long)]
        strict: bool,
    },
    /// Check each recent commit against its parent and list the ones that weakened tests.
    #[command(after_help = SCAN_HELP)]
    Scan {
        /// Newest commit to scan: a commit, branch or tag.
        #[arg(default_value = "HEAD")]
        rev: String,
        /// How many commits that touch tests or test settings to check.
        #[arg(short = 'n', long, default_value_t = 100)]
        commits: usize,
        /// Print one JSON object.
        #[arg(long)]
        json: bool,
        /// Count warnings as findings.
        #[arg(long)]
        strict: bool,
    },
    /// Compare two folders laid out like a repository, without git.
    #[command(after_help = COMPARE_HELP)]
    Compare {
        /// Folder with the files before the change.
        before: PathBuf,
        /// Folder with the files after the change.
        after: PathBuf,
        /// Output format.
        #[arg(long, value_enum, default_value_t = Format::Text)]
        format: Format,
        /// Also append the Markdown report to this file, for example "$GITHUB_STEP_SUMMARY".
        #[arg(long, value_name = "FILE")]
        summary: Option<PathBuf>,
        /// Fail on warnings too.
        #[arg(long)]
        strict: bool,
    },
    /// Add the SessionStart and Stop hooks to this project's .claude/settings.json (or another agent's file with --agent).
    #[command(after_help = INIT_HELP)]
    Init {
        /// Command the agent should run (default: greenwash, found on PATH). Use a full path if
        /// greenwash is not on PATH. With an existing setup, this updates the hooks in place.
        #[arg(long)]
        command: Option<String>,
        /// The coding agent to set up.
        #[arg(long, value_enum, default_value_t = AgentArg::Claude)]
        agent: AgentArg,
        /// Claude Code: also add a PreToolUse hook that refuses an edit that would weaken a test.
        #[arg(long)]
        block_edits: bool,
        /// Claude Code: test command the Stop hook runs in the checkout after its check, for example "npm test".
        #[arg(long, value_name = "COMMAND")]
        verify: Option<String>,
        /// Seconds the --verify command may run before it is stopped with every process it started [default: 300].
        #[arg(long, value_name = "SECS", requires = "verify", value_parser = clap::value_parser!(u64).range(1..=86_400))]
        verify_timeout: Option<u64>,
    },
    /// Hook entry points for coding agents (set up by `greenwash init`). They read the hook JSON on stdin.
    Hook {
        #[command(subcommand)]
        which: HookCmd,
        /// The agent that runs the hook: it decides the input and output format.
        #[arg(long, global = true, value_enum, default_value_t = AgentArg::Claude)]
        agent: AgentArg,
        /// Claude Code: do nothing, without an error, outside a git repository (the plugin uses this).
        #[arg(long, global = true)]
        quiet_outside_git: bool,
    },
    /// Score a fixture set (folders with before/, after/ and expected.json).
    #[command(hide = true)]
    Fixtures { dir: PathBuf },
}

#[derive(Clone, Copy, ValueEnum, Default)]
enum AgentArg {
    /// Claude Code
    #[default]
    Claude,
    /// OpenAI Codex CLI
    Codex,
    /// GitHub Copilot CLI and cloud agent
    Copilot,
    /// Cursor
    Cursor,
    /// Devin CLI and Devin Desktop (formerly Windsurf)
    Devin,
    /// Google Gemini CLI
    Gemini,
}

impl AgentArg {
    /// `None` for Claude Code, whose hooks live in `hooks`.
    fn other(self) -> Option<agents::Agent> {
        match self {
            AgentArg::Claude => None,
            AgentArg::Codex => Some(agents::Agent::Codex),
            AgentArg::Copilot => Some(agents::Agent::Copilot),
            AgentArg::Cursor => Some(agents::Agent::Cursor),
            AgentArg::Devin => Some(agents::Agent::Devin),
            AgentArg::Gemini => Some(agents::Agent::Gemini),
        }
    }
}

#[derive(Subcommand)]
enum HookCmd {
    /// Save the current commit as this session's base.
    SessionStart,
    /// Claude Code PreToolUse on Edit, Write and MultiEdit: refuse an edit that would weaken a test (exit 2), once per finding.
    PreEdit,
    /// Check the session's changes; send the agent back once per new finding (Claude Code: exit 2).
    Stop {
        /// Claude Code: then run this test command in the checkout; a failing run sends the agent back once per working-tree state.
        #[arg(long, value_name = "COMMAND")]
        verify: Option<String>,
        /// Seconds the --verify command may run before it is stopped with every process it started [default: 300].
        #[arg(long, value_name = "SECS", requires = "verify", value_parser = clap::value_parser!(u64).range(1..=86_400))]
        verify_timeout: Option<u64>,
    },
}

fn read_hook_input() -> anyhow::Result<serde_json::Value> {
    read_hook_input_from("Claude Code")
}

fn read_hook_input_from(sender: &str) -> anyhow::Result<serde_json::Value> {
    let mut s = String::new();
    std::io::stdin().read_to_string(&mut s)?;
    let s = s.trim_start_matches('\u{feff}');
    if s.trim().is_empty() {
        anyhow::bail!("no hook JSON on stdin ({sender} sends it; to run a hook by hand, pipe the JSON in)");
    }
    serde_json::from_str(s).context("the hook input on stdin is not valid JSON")
}

/// Hooks of agents other than Claude Code: every reply is already in the agent's own format,
/// errors included, and never blocks on an error.
fn run_agent_hook(agent: agents::Agent, which: &HookCmd) -> u8 {
    let reply = match read_hook_input_from(agent.title()) {
        Err(e) => agent.error(&e),
        Ok(input) => match which {
            HookCmd::SessionStart => agents::session_start(agent, &input),
            HookCmd::Stop { verify: None, .. } => agents::stop(agent, &input),
            HookCmd::PreEdit | HookCmd::Stop { verify: Some(_), .. } => {
                agent.error(&anyhow!("`hook pre-edit` and `hook stop --verify` work with Claude Code hooks only (leave out --agent)"))
            }
        },
    };
    if !reply.stdout.is_empty() {
        print!("{}", reply.stdout);
        let _ = std::io::stdout().flush();
    }
    if !reply.stderr.is_empty() {
        eprint!("{}", reply.stderr);
    }
    reply.code
}

/// Print a hook's answer and give its exit code. An error exits 1, which never blocks.
fn emit_hook(out: anyhow::Result<hooks::StopOutcome>) -> u8 {
    match out {
        Ok(out) => {
            if !out.stdout.is_empty() {
                print!("{}", out.stdout);
                let _ = std::io::stdout().flush();
            }
            if !out.stderr.is_empty() {
                eprint!("{}", out.stderr);
            }
            out.code as u8
        }
        Err(e) => {
            eprintln!("greenwash: hook error: {e:#}");
            1
        }
    }
}

fn run_hook(which: &HookCmd, quiet_outside_git: bool) -> u8 {
    let input = match read_hook_input() {
        Ok(v) => v,
        Err(e) => {
            eprintln!("greenwash: hook error: {e:#}");
            return 1;
        }
    };
    // Before every edit: it finds the checkout from the edited file and lets files outside git
    // through itself, so most edits are decided without starting git.
    if let HookCmd::PreEdit = which {
        return emit_hook(hooks::pre_edit(&input));
    }
    // The plugin's hooks run in every project. Outside git there is nothing to check.
    // A repository git refuses to open is an error to show, not a folder without one.
    let outside = |e: anyhow::Error| {
        let why = format!("{e:#}");
        why.contains("not inside a git repository") && !why.contains("git cannot open")
    };
    if quiet_outside_git && hooks::discover(&input).is_err_and(outside) {
        return 0;
    }
    match which {
        HookCmd::SessionStart => match hooks::session_start(&input) {
            Ok(()) => 0,
            Err(e) => {
                eprintln!("greenwash: hook error: {e:#}");
                1
            }
        },
        HookCmd::PreEdit => emit_hook(hooks::pre_edit(&input)),
        HookCmd::Stop { verify, verify_timeout } => {
            // SECURITY: the test command comes from this command line only, never from the
            // repository or the hook input.
            let spec = match verify {
                Some(c) => match verify::Spec::new(c, verify_timeout.unwrap_or(verify::DEFAULT_TIMEOUT_SECS)) {
                    Ok(s) => Some(s),
                    Err(e) => return emit_hook(Err(e)),
                },
                None => None,
            };
            emit_hook(hooks::stop_with(&input, spec.as_ref()))
        }
    }
}

/// Print the report in `format`, and append the Markdown report to `summary` when given
/// (written first, so a summary that cannot be written is a tool error before any output).
fn emit(rep: &Report, base: &str, format: Format, summary: Option<&Path>) -> anyhow::Result<u8> {
    if let Some(path) = summary {
        let write = || -> std::io::Result<()> {
            let mut f = std::fs::OpenOptions::new().create(true).append(true).open(path)?;
            // A blank line keeps the report apart from what an earlier step wrote.
            let gap = if f.metadata()?.len() > 0 { "\n" } else { "" };
            f.write_all(format!("{gap}{}", report::markdown(rep, base)).as_bytes())
        };
        write().with_context(|| format!("cannot write the summary to {}", path.display()))?;
    }
    let out = match format {
        Format::Text => report::text(rep, base),
        Format::Json => report::json(rep, base),
        Format::Github => report::github(rep, base),
        Format::Sarif => report::sarif(rep),
        Format::Markdown => report::markdown(rep, base),
    };
    print!("{out}");
    Ok(if rep.findings.is_empty() { 0 } else { 1 })
}

/// Keep only the findings and warnings of `rep` that `other` also reports. The old text is not
/// compared: the two parents of a merge may quote different old versions of one weakened test.
fn keep_shared(rep: &mut Report, other: &Report) {
    let key = |i: &Item| (i.rule, i.file.clone(), i.test.clone(), i.after.clone());
    let shared: HashSet<_> = other.findings.iter().chain(&other.warnings).map(key).collect();
    rep.findings.retain(|i| shared.contains(&key(i)));
    rep.warnings.retain(|i| shared.contains(&key(i)));
}

fn run(cli: Cli) -> anyhow::Result<u8> {
    match cli.cmd {
        Cmd::Check { base, head, staged, format, summary, strict } => {
            let repo = Repo::discover(&std::env::current_dir()?).map_err(|e| {
                anyhow!("{e:#}\n  `greenwash check` needs git on PATH and must run inside a git checkout; to compare two folders, use `greenwash compare <before> <after>`")
            })?;
            let base_id = repo.resolve(&base).map_err(|e| {
                anyhow!("{e:#}\n  --base must be a commit, branch or tag in this repository. In a shallow clone (CI), fetch more history, for example actions/checkout with fetch-depth: 0")
            })?;
            let head_id = match head {
                Some(h) => Some(repo.resolve(&h).map_err(|e| anyhow!("{e:#}\n  --head must be a commit, branch or tag in this repository"))?),
                None => None,
            };
            let mut sets = if staged { vec![repo.staged_changeset(&base_id)?] } else { repo.changesets(&base_id, head_id.as_deref())? };
            let changed_config = || match &head_id {
                Some(h) => config::load(&repo, h),
                None => config::load_dir(&repo.root),
            };
            let mut fail_on_warnings = strict;
            match config::load(&repo, &base_id) {
                Ok(cfg) => {
                    fail_on_warnings |= cfg.strict;
                    // A change that breaks the file fails here, not in every check after it.
                    changed_config().context("this change breaks .greenwash.toml")?;
                    cfg.apply_all(&mut sets);
                }
                // The base file is broken. The change that fixes it may pass, checked in full.
                Err(e) => match changed_config() {
                    Ok(_) => eprintln!("greenwash: warning: {e:#}; this change fixes it, and every test file was checked"),
                    Err(_) => return Err(e),
                },
            }
            let mut rep = analyze::analyze_all(&sets);
            // A merge in progress: what the other branch brings in was checked on that branch,
            // so keep only what the new state weakens compared with every parent.
            if base == "HEAD" && head_id.is_none() {
                for parent in repo.merge_heads()? {
                    let sets = if staged { vec![repo.staged_changeset(&parent)?] } else { repo.merge_changesets(&parent)? };
                    keep_shared(&mut rep, &analyze::analyze_all(&sets));
                }
            }
            if fail_on_warnings {
                rep.make_strict();
            }
            emit(&rep, &base_id, format, summary.as_deref())
        }
        Cmd::Scan { rev, commits, json, strict } => {
            let repo = Repo::discover(&std::env::current_dir()?)
                .map_err(|e| anyhow!("{e:#}\n  `greenwash scan` needs git on PATH and must run inside a git checkout"))?;
            let out = scan::scan(&repo, &rev, commits, strict)?;
            print!("{}", if json { scan::json(&out) } else { scan::text(&out, &rev) });
            if let Some((commit, why)) = out.errors.first() {
                eprintln!("greenwash: error: could not check {} commit(s); first: {commit}: {why}", out.errors.len());
            }
            // Never report "clean" when some commit could not be read.
            Ok(if !out.flagged.is_empty() { 1 } else if !out.errors.is_empty() { 2 } else { 0 })
        }
        Cmd::Compare { before, after, format, summary, strict } => {
            // load_dirs names each missing folder or file itself.
            let mut cs = fixture::load_dirs(&before, &after).context("compare takes two folders")?;
            let cfg = config::load_dir(&before)?;
            cfg.apply(&mut cs);
            let mut rep = analyze::analyze(&cs);
            if strict || cfg.strict {
                rep.make_strict();
            }
            emit(&rep, "(folders)", format, summary.as_deref())
        }
        Cmd::Init { command, agent, block_edits, verify, verify_timeout } => {
            let dir = std::env::current_dir()?;
            let msg = match agent.other() {
                None => hooks::init_with(&dir, hooks::InitOptions { command, block_edits, verify, verify_timeout })?,
                Some(_) if block_edits || verify.is_some() => {
                    anyhow::bail!("--block-edits and --verify work with Claude Code hooks only (leave out --agent); nothing was written")
                }
                Some(a) => agents::init(a, &dir, command)?,
            };
            print!("{msg}");
            Ok(0)
        }
        Cmd::Hook { which, agent, quiet_outside_git } => Ok(match agent.other() {
            None => run_hook(&which, quiet_outside_git),
            Some(a) => run_agent_hook(a, &which),
        }),
        Cmd::Fixtures { dir } => {
            let set = fixture::run_set(&dir)?;
            print!("{}", set.summary());
            Ok(0)
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let is_hook = args.get(1).map(String::as_str) == Some("hook");
    let cli = match Cli::try_parse() {
        Ok(c) => c,
        Err(e) => {
            if is_hook && !matches!(e.kind(), clap::error::ErrorKind::DisplayHelp | clap::error::ErrorKind::DisplayVersion) {
                // Hooks must never exit 2 on an error: that would block the agent.
                eprintln!("greenwash: hook error: {e}");
                return ExitCode::from(1);
            }
            e.exit();
        }
    };
    // The parsers and walkers recurse once per syntax-tree level. A very long
    // `'a' + 'b' + ...` chain nests deeply, and a stack overflow cannot be caught
    // like a panic, so the work runs on a thread with a large stack.
    let worker = std::thread::Builder::new()
        .name("greenwash".into())
        .stack_size(greenwash::analyze::STACK_BYTES)
        .spawn(move || std::panic::catch_unwind(|| run(cli)));
    let result = match worker {
        Ok(handle) => handle.join().unwrap_or_else(|_| Err(Box::new("worker thread failed"))),
        Err(e) => {
            eprintln!("greenwash: error: cannot start the worker thread: {e}");
            return ExitCode::from(if is_hook { 1 } else { 2 });
        }
    };
    match result {
        Ok(Ok(code)) => ExitCode::from(code),
        Ok(Err(e)) => {
            eprintln!("greenwash: error: {e:#}");
            ExitCode::from(if is_hook { 1 } else { 2 })
        }
        Err(_) => ExitCode::from(if is_hook { 1 } else { 2 }),
    }
}
