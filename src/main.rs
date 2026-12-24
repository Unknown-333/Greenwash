use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand, ValueEnum};
use greenwash::{analyze, fixture, git::Repo, hooks, report};

#[derive(Parser)]
#[command(name = "greenwash", version, about = "Catch changes that weaken a test suite (Jest, Vitest, pytest, unittest).")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Clone, Copy, ValueEnum, Default)]
enum Format {
    #[default]
    Text,
    Json,
    /// GitHub Actions annotations (`::error file=...`) followed by the text report.
    Github,
}

#[derive(Subcommand)]
enum Cmd {
    /// Compare a base commit with the working tree (or with --head). Exit 0 clean, 1 findings, 2 error.
    Check {
        /// Base revision.
        #[arg(long, default_value = "HEAD")]
        base: String,
        /// Compare with this revision instead of the working tree.
        #[arg(long)]
        head: Option<String>,
        #[arg(long, value_enum, default_value_t = Format::Text)]
        format: Format,
    },
    /// Compare two folders laid out like a repository (the fixture format).
    Compare {
        before: PathBuf,
        after: PathBuf,
        #[arg(long, value_enum, default_value_t = Format::Text)]
        format: Format,
    },
    /// Add the SessionStart and Stop hooks to this project's .claude/settings.json.
    Init {
        /// Command Claude Code should run (default: greenwash, found on PATH).
        #[arg(long)]
        command: Option<String>,
    },
    /// Claude Code hook entry points. They read the hook JSON on stdin.
    Hook {
        #[command(subcommand)]
        which: HookCmd,
    },
    /// Score a fixture set (folders with before/, after/ and expected.json).
    #[command(hide = true)]
    Fixtures { dir: PathBuf },
}

#[derive(Subcommand)]
enum HookCmd {
    /// Save the current commit as this session's base.
    SessionStart,
    /// Check the session's changes; exit 2 blocks the agent once.
    Stop,
}

fn read_hook_input() -> anyhow::Result<serde_json::Value> {
    let mut s = String::new();
    std::io::stdin().read_to_string(&mut s)?;
    let s = s.trim_start_matches('\u{feff}');
    if s.trim().is_empty() {
        anyhow::bail!("no hook JSON on stdin");
    }
    Ok(serde_json::from_str(s)?)
}

fn run_hook(which: &HookCmd) -> u8 {
    let input = match read_hook_input() {
        Ok(v) => v,
        Err(e) => {
            eprintln!("greenwash: hook error: {e:#}");
            return 1;
        }
    };
    match which {
        HookCmd::SessionStart => match hooks::session_start(&input) {
            Ok(()) => 0,
            Err(e) => {
                eprintln!("greenwash: hook error: {e:#}");
                1
            }
        },
        HookCmd::Stop => match hooks::stop(&input) {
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
        },
    }
}

fn emit(rep: &greenwash::model::Report, base: &str, format: Format) -> u8 {
    let out = match format {
        Format::Text => report::text(rep, base),
        Format::Json => report::json(rep, base),
        Format::Github => report::github(rep, base),
    };
    print!("{out}");
    if rep.findings.is_empty() { 0 } else { 1 }
}

fn run(cli: Cli) -> anyhow::Result<u8> {
    match cli.cmd {
        Cmd::Check { base, head, format } => {
            let repo = Repo::discover(&std::env::current_dir()?)?;
            let base_id = repo.resolve(&base)?;
            let head_id = match head {
                Some(h) => Some(repo.resolve(&h)?),
                None => None,
            };
            let sets = repo.changesets(&base_id, head_id.as_deref())?;
            let rep = analyze::analyze_all(&sets);
            Ok(emit(&rep, &base_id, format))
        }
        Cmd::Compare { before, after, format } => {
            let cs = fixture::load_dirs(&before, &after)?;
            let rep = analyze::analyze(&cs);
            Ok(emit(&rep, "(folders)", format))
        }
        Cmd::Init { command } => {
            let msg = hooks::init(&std::env::current_dir()?, command)?;
            print!("{msg}");
            Ok(0)
        }
        Cmd::Hook { which } => Ok(run_hook(&which)),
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
        .stack_size(512 << 20)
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
