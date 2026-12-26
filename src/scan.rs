//! `greenwash scan`: check each recent commit against its first parent and list
//! the commits whose tests check less afterwards.

use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use anyhow::{Result, anyhow};
use serde::Serialize;

use crate::git::{Repo, affects_tests};
use crate::model::{Item, Report, Rule};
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
    /// What the scan could not see.
    pub notes: Vec<String>,
}

struct Head {
    id: String,
    parent: String,
    date: String,
    subject: String,
}

/// Is `fields[i]` the commit id that starts a record of the log below? It follows an
/// empty field and comes before the parents, then the date. No file name can do both.
fn is_header(fields: &[&[u8]], i: usize) -> bool {
    let id = |f: &[u8]| matches!(f.len(), 40 | 64) && f.iter().all(u8::is_ascii_hexdigit);
    let date = |f: &[u8]| f.len() == 10 && f[4] == b'-' && f[7] == b'-';
    i > 0 && fields[i - 1].is_empty() && id(fields[i]) && fields.get(i + 2).is_some_and(|f| date(f))
}

/// The newest `max` commits reachable from `rev` that touch a test, a test helper,
/// a test setting or `.greenwash.toml`, and whether the log was cut short. Merges
/// and the first commit are left out.
fn test_commits(repo: &Repo, rev: &str, max: usize) -> Result<(Vec<Head>, bool)> {
    let rev = repo.resolve(rev)?;
    let limit = format!("--max-count={MAX_LOG}");
    // `--no-renames`: a test renamed to a file the runner skips still lists its old name.
    // Every part ends in NUL, the one byte no subject or file name can hold.
    let args = ["log", "--no-merges", "--no-renames", "--name-only", "-z", "--format=%x00%H%x00%P%x00%cs%x00%s%x00", &limit, &rev, "--"];
    let out = repo.git(&args)?;
    let fields: Vec<&[u8]> = out.split(|&b| b == 0).collect();
    let text = |i: usize| fields.get(i).map(|f| String::from_utf8_lossy(f).into_owned()).unwrap_or_default();
    let mut heads = Vec::new();
    let (mut i, mut read) = (0, 0);
    while i < fields.len() {
        if !is_header(&fields, i) {
            i += 1;
            continue;
        }
        read += 1;
        let parent = text(i + 1).split(' ').next().unwrap_or_default().to_string();
        let head = Head { id: text(i), parent, date: text(i + 2), subject: text(i + 3) };
        i += 4;
        let mut wanted = false;
        while i < fields.len() && !is_header(&fields, i) {
            let path = String::from_utf8_lossy(fields[i]);
            let path = path.trim_start_matches('\n');
            wanted |= affects_tests(path) || path == config::FILE;
            i += 1;
        }
        if wanted && !head.parent.is_empty() && heads.len() < max {
            heads.push(head);
        }
    }
    let cut = read >= MAX_LOG && heads.len() < max;
    Ok((heads, cut))
}

fn check(repo: &Repo, head: &Head) -> Result<Report> {
    let mut cs = repo.changeset(&head.parent, Some(&head.id))?;
    // A broken `.greenwash.toml` in an old commit must not hide anything.
    let before = config::load(repo, &head.parent).unwrap_or_default();
    before.apply(&mut cs);
    let mut report = analyze::analyze_all(&[cs]);
    if before.strict {
        report.make_strict();
    }
    // Later commits are checked with these ignores, so adding one is shown here.
    if let Ok(after) = config::load(repo, &head.id) {
        for pattern in after.ignore.iter().filter(|p| !before.ignore.contains(p)) {
            report.push(Item {
                rule: Rule::WeakenedConfig,
                file: config::FILE.to_string(),
                line: 1,
                test: String::new(),
                before_line: None,
                before: String::new(),
                after_line: Some(1),
                after: pattern.clone(),
                why: format!("greenwash now ignores `{pattern}`: what matches is no longer checked"),
            });
        }
    }
    Ok(report)
}

/// Check the newest `max` test-changing commits up to `rev`. `strict` fails on warnings too.
pub fn scan(repo: &Repo, rev: &str, max: usize, strict: bool) -> Result<Scan> {
    let (heads, cut) = test_commits(repo, rev, max)?;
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
                        .unwrap_or_else(|_| Err(anyhow!("the check crashed")))
                        .map(|mut report| {
                            if strict {
                                report.make_strict();
                            }
                            report
                        });
                    done.lock().unwrap_or_else(|e| e.into_inner())[i] = Some(result);
                }
            })?;
        }
        Ok(())
    })?;
    let mut notes = Vec::new();
    if repo.git(&["rev-parse", "--is-shallow-repository"])?.starts_with(b"true") {
        notes.push("this is a shallow clone: older commits are not scanned; fetch more history".to_string());
    }
    if cut {
        notes.push(format!("only the newest {MAX_LOG} commits were read; give an older commit to scan further back"));
    }
    let mut scan = Scan { checked: 0, flagged: Vec::new(), errors: Vec::new(), notes };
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
    for (commit, why) in s.errors.iter().take(SHOWN) {
        out.push_str(&format!("\n{} could not be checked: {}\n", &commit[..commit.len().min(10)], line(why)));
    }
    for note in &s.notes {
        out.push_str(&format!("\nNote: {note}.\n"));
    }
    if s.flagged.is_empty() {
        if s.errors.is_empty() {
            out.push_str("\nNo commit made a test check less.\n");
        }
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
