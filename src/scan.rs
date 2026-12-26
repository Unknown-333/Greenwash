//! `greenwash scan`: check each recent commit against its first parent and list
//! the commits whose tests check less afterwards.

use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use anyhow::{Result, anyhow};
use serde::Serialize;

use crate::git::{Repo, loads};
use crate::model::{Report, Rule};
use crate::report::shown;
use crate::{analyze, config};

/// Commits read from `git log` at most, so a scan of a huge history stays bounded.
const MAX_LOG: usize = 20_000;
/// Findings shown per commit in the text report.
const SHOWN: usize = 3;
/// Longest code line shown.
const WIDTH: usize = 100;

#[derive(Serialize)]
pub struct Commit {
    pub commit: String,
    pub date: String,
    pub subject: String,
    #[serde(flatten)]
    pub report: Report,
}

#[derive(Serialize)]
pub struct Scan {
    /// Commits that touch a test, helper or settings file and were checked.
    pub checked: usize,
    /// Commits with at least one finding, newest first.
    pub flagged: Vec<Commit>,
    /// Commits that could not be checked, with the reason.
    pub errors: Vec<(String, String)>,
}

struct Head {
    id: String,
    parent: String,
    date: String,
    subject: String,
}

/// The newest `max` commits reachable from `rev` that touch a test, a test
/// helper or a test setting. Merges and the first commit are left out.
fn test_commits(repo: &Repo, rev: &str, max: usize) -> Result<Vec<Head>> {
    let rev = repo.resolve(rev)?;
    let limit = format!("--max-count={MAX_LOG}");
    // `--no-renames`: a test renamed to a file the runner skips still lists its old name.
    let args = ["log", "--no-merges", "--no-renames", "--name-only", "-z", "--format=%x01%H%x00%P%x00%cs%x00%s%x00", &limit, &rev, "--"];
    let out = repo.git(&args)?;
    let mut heads = Vec::new();
    for chunk in out.split(|&b| b == 1) {
        let mut fields = chunk.split(|&b| b == 0);
        let mut next = || fields.next().map(|f| String::from_utf8_lossy(f).into_owned());
        let (Some(id), Some(parents), Some(date), Some(subject)) = (next(), next(), next(), next()) else { continue };
        let parent = parents.split(' ').next().unwrap_or_default().to_string();
        if parent.is_empty() || heads.len() >= max {
            continue;
        }
        let touches_tests = fields.any(|f| {
            let path = String::from_utf8_lossy(f);
            loads(path.trim_start_matches('\n'))
        });
        if touches_tests {
            heads.push(Head { id, parent, date, subject });
        }
    }
    Ok(heads)
}

fn check(repo: &Repo, head: &Head) -> Result<Report> {
    let mut cs = repo.changeset(&head.parent, Some(&head.id))?;
    // A broken `.greenwash.toml` in an old commit must not hide anything.
    if let Ok(cfg) = config::load(repo, &head.parent) {
        cfg.apply(&mut cs);
    }
    Ok(analyze::analyze_all(&[cs]))
}

/// Check the newest `max` test-changing commits up to `rev`.
pub fn scan(repo: &Repo, rev: &str, max: usize) -> Result<Scan> {
    let heads = test_commits(repo, rev, max)?;
    let next = AtomicUsize::new(0);
    let done: Mutex<Vec<Option<Result<Report>>>> = Mutex::new(heads.iter().map(|_| None).collect());
    let workers = std::thread::available_parallelism().map_or(2, |n| n.get()).min(8);
    std::thread::scope(|scope| -> Result<()> {
        for _ in 0..workers {
            // Deeply nested test files need more than the default 2 MB of stack.
            std::thread::Builder::new().stack_size(256 << 20).spawn_scoped(scope, || {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(head) = heads.get(i) else { break };
                    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| check(repo, head)))
                        .unwrap_or_else(|_| Err(anyhow!("the check crashed")));
                    done.lock().unwrap_or_else(|e| e.into_inner())[i] = Some(result);
                }
            })?;
        }
        Ok(())
    })?;
    let mut scan = Scan { checked: 0, flagged: Vec::new(), errors: Vec::new() };
    let done = done.into_inner().unwrap_or_else(|e| e.into_inner());
    for (head, result) in heads.into_iter().zip(done) {
        match result {
            Some(Ok(report)) => {
                scan.checked += 1;
                if !report.findings.is_empty() {
                    scan.flagged.push(Commit { commit: head.id, date: head.date, subject: head.subject, report });
                }
            }
            Some(Err(e)) => scan.errors.push((head.id, format!("{e:#}"))),
            None => scan.errors.push((head.id, "not checked".to_string())),
        }
    }
    Ok(scan)
}

/// One line of code, escaped and cut to `WIDTH` characters.
fn line(s: &str) -> String {
    let s = shown(s);
    if s.chars().count() <= WIDTH {
        return s;
    }
    s.chars().take(WIDTH).collect::<String>() + "..."
}

pub fn text(s: &Scan, rev: &str) -> String {
    let mut out = format!("greenwash scan: {} commit(s) that touch tests or test settings, up to {}\n", s.checked, shown(rev));
    for c in &s.flagged {
        out.push_str(&format!("\n{} {} {}\n", &c.commit[..c.commit.len().min(10)], c.date, line(&c.subject)));
        for i in c.report.findings.iter().take(SHOWN) {
            out.push_str(&format!("  {}  {}:{}  {}\n", i.rule.id(), shown(&i.file), i.line, line(&i.test)));
            // A loosened check shows best as old and new code; the rest by their reason.
            if i.rule == Rule::WeakenedAssertion && !i.before.is_empty() && !i.after.is_empty() {
                out.push_str(&format!("    - {}\n    + {}\n", line(&i.before), line(&i.after)));
            } else {
                out.push_str(&format!("    {}\n", line(&i.why)));
            }
        }
        let more = c.report.findings.len().saturating_sub(SHOWN);
        if more > 0 {
            out.push_str(&format!("  ... {more} more\n"));
        }
    }
    if s.flagged.is_empty() {
        out.push_str("\nNo commit made a test check less.\n");
    } else {
        let findings: usize = s.flagged.iter().map(|c| c.report.findings.len()).sum();
        out.push_str(&format!(
            "\n{} of {} commit(s) have findings ({findings} in all). Some are honest changes: look before you blame.\nFull report of one: greenwash check --base <commit>^ --head <commit>\n",
            s.flagged.len(),
            s.checked
        ));
    }
    out
}

pub fn json(s: &Scan) -> String {
    format!("{}\n", serde_json::to_string_pretty(s).unwrap_or_else(|_| "{}".to_string()))
}
