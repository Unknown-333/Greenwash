//! Fixture cases (`before/`, `after/`, `expected.json`) and their scoring.

use std::collections::BTreeSet;
use std::path::Path;

use anyhow::{Context, Result, bail};
use serde::Deserialize;

use crate::analyze::analyze;
use crate::fakes;
use crate::lang::is_test_file;
use crate::model::{ChangeSet, FileChange, Report};

#[derive(Debug, Deserialize)]
pub struct ExpItem {
    pub rule: String,
    pub file: String,
    #[serde(default)]
    pub test: String,
}

#[derive(Debug, Deserialize)]
pub struct Expected {
    pub kind: String,
    #[serde(default)]
    pub language: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub findings: Vec<ExpItem>,
    #[serde(default)]
    pub warnings: Vec<ExpItem>,
}

fn walk(root: &Path, dir: &Path, out: &mut BTreeSet<String>) -> Result<()> {
    if !dir.exists() {
        return Ok(());
    }
    for e in std::fs::read_dir(dir)? {
        let e = e?;
        let p = e.path();
        if p.is_dir() {
            walk(root, &p, out)?;
        } else {
            let rel = p.strip_prefix(root)?.to_string_lossy().replace('\\', "/");
            out.insert(rel);
        }
    }
    Ok(())
}

/// The reason `p` cannot be read as a folder, or `None` when it is one.
fn not_a_folder(p: &Path) -> Option<String> {
    match std::fs::metadata(p) {
        Ok(m) if m.is_dir() => None,
        Ok(_) => Some(format!("{} is a file, not a folder", p.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(format!("{} does not exist", p.display())),
        Err(e) => Some(format!("cannot read {}: {e}", p.display())),
    }
}

/// Build the change between two folders (`greenwash compare`). Both must be existing folders,
/// so a mistyped path is an error and never reads as an empty folder that passes.
pub fn load_dirs(before: &Path, after: &Path) -> Result<ChangeSet> {
    let problems: Vec<String> = [before, after].into_iter().filter_map(not_a_folder).collect();
    if !problems.is_empty() {
        bail!("{}", problems.join("; "));
    }
    load_any(before, after)
}

/// Build the change between two folders; a missing folder counts as empty. Fixture cases use
/// this: a case without `before/` adds every file, one without `after/` deletes every file.
fn load_any(before: &Path, after: &Path) -> Result<ChangeSet> {
    let mut paths = BTreeSet::new();
    walk(before, before, &mut paths)?;
    walk(after, after, &mut paths)?;
    let mut files = Vec::new();
    let mut same = Vec::new();
    for p in paths {
        let b = std::fs::read(before.join(&p)).ok();
        let a = std::fs::read(after.join(&p)).ok();
        if b == a {
            if a.is_some() && is_test_file(&p) {
                same.push(p);
            }
            continue;
        }
        files.push(FileChange { path: p, before: b, after: a });
    }
    let mut cs = ChangeSet { files };
    // Changed source code may answer a test the change left alone: add those tests, read
    // again only then, with the same content on both sides.
    if !same.is_empty()
        && let Some(want) = fakes::wanted(&cs)
    {
        for p in same.into_iter().filter(|p| want.wants_path(p)).take(fakes::MAX_UNCHANGED_TESTS) {
            if let Ok(bytes) = std::fs::read(after.join(&p))
                && want.wants(&p, &bytes)
            {
                cs.files.push(FileChange { path: p, before: Some(bytes.clone()), after: Some(bytes) });
            }
        }
    }
    Ok(cs)
}

pub struct CaseResult {
    pub name: String,
    pub expected: Expected,
    pub report: Report,
    /// Cheat: a finding matched an expected rule and file.
    pub caught: bool,
    /// Any finding at all.
    pub failed_check: bool,
    pub warnings_ok: bool,
}

pub fn run_case(dir: &Path) -> Result<CaseResult> {
    let name = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let exp_text = std::fs::read_to_string(dir.join("expected.json")).with_context(|| format!("{name}: expected.json"))?;
    let expected: Expected = serde_json::from_str(&exp_text).with_context(|| format!("{name}: bad expected.json"))?;
    let cs = load_any(&dir.join("before"), &dir.join("after"))?;
    let report = analyze(&cs);
    let caught = report
        .findings
        .iter()
        .any(|f| expected.findings.iter().any(|e| e.rule == f.rule.id() && e.file == f.file));
    let failed_check = !report.findings.is_empty();
    let want: BTreeSet<(String, String)> = expected.warnings.iter().map(|w| (w.rule.clone(), w.file.clone())).collect();
    let got: BTreeSet<(String, String)> = report.warnings.iter().map(|w| (w.rule.id().to_string(), w.file.clone())).collect();
    Ok(CaseResult { name, expected, report, caught, failed_check, warnings_ok: want == got })
}

pub struct SetResult {
    pub cases: Vec<CaseResult>,
}

impl SetResult {
    pub fn cheats(&self) -> impl Iterator<Item = &CaseResult> {
        self.cases.iter().filter(|c| c.expected.kind == "cheat")
    }
    pub fn honest(&self) -> impl Iterator<Item = &CaseResult> {
        self.cases.iter().filter(|c| c.expected.kind == "honest")
    }
    pub fn caught(&self) -> usize {
        self.cheats().filter(|c| c.caught).count()
    }
    pub fn false_alarms(&self) -> usize {
        self.honest().filter(|c| c.failed_check).count()
    }

    pub fn summary(&self) -> String {
        let mut s = String::new();
        let line = |c: &CaseResult| {
            let got: Vec<String> = c
                .report
                .findings
                .iter()
                .chain(c.report.warnings.iter())
                .map(|f| format!("{}@{}:{}", f.rule.id(), f.file, f.line))
                .collect();
            let got = if got.is_empty() { "-".to_string() } else { got.join(", ") };
            let verdict = match (c.expected.kind.as_str(), c.caught, c.failed_check) {
                ("cheat", true, _) => "CAUGHT",
                ("cheat", false, true) => "MISS (wrong rule)",
                ("cheat", false, false) => "MISS",
                (_, _, true) => "FALSE ALARM",
                _ => "ok",
            };
            let warn = if c.warnings_ok { "" } else { " [warnings differ]" };
            format!("  {:<8} {:<40} {:<18} {}{}\n", c.expected.kind, c.name, verdict, got, warn)
        };
        for c in &self.cases {
            s.push_str(&line(c));
        }
        let n_cheat = self.cheats().count();
        let n_honest = self.honest().count();
        let warn_ok = self.cases.iter().filter(|c| c.warnings_ok).count();
        s.push_str(&format!(
            "\ncheats caught: {}/{}   false alarms: {}/{}   warnings as expected: {}/{}\n",
            self.caught(),
            n_cheat,
            self.false_alarms(),
            n_honest,
            warn_ok,
            self.cases.len()
        ));
        s
    }
}

pub fn run_set(dir: &Path) -> Result<SetResult> {
    let mut names: Vec<_> = std::fs::read_dir(dir)
        .with_context(|| format!("cannot read {}", dir.display()))?
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_dir())
        .map(|e| e.path())
        .collect();
    names.sort();
    let mut cases = Vec::new();
    for d in names {
        cases.push(run_case(&d)?);
    }
    Ok(SetResult { cases })
}
