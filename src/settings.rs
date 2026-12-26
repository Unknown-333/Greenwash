//! Settings that switch tests off without touching a test: a test script or CI
//! step that can no longer fail, tests left out by runner settings, and a lower
//! coverage bar. Only what the change adds is reported.

use std::collections::HashSet;

use crate::lang::{decode, file_name};
use crate::model::{ChangeSet, Item, Report, Rule};

/// Runner settings files, by name.
const NAMES: &[&str] = &["package.json", "pytest.ini", "pyproject.toml", "setup.cfg", "tox.ini", ".coveragerc"];

/// Words that mean "this line runs tests".
const RUNNERS: &[&str] = &[
    "npm test", "npm run test", "yarn test", "pnpm test", "pnpm run test", "bun test", "jest", "vitest", "mocha", "pytest",
    "py.test", "unittest", "cargo test", "cargo nextest", "go test", "mvn test", "mvn verify", "gradle test", "gradlew test", "tox",
];

/// Endings that make a command succeed whatever happens.
const ALWAYS_PASSES: &[&str] = &["|| true", "|| exit 0", "|| :", "|| echo", "; true", "; exit 0", "--passwithnotests"];

fn is_workflow(path: &str) -> bool {
    path.starts_with(".github/workflows/") && (path.ends_with(".yml") || path.ends_with(".yaml"))
}

fn is_js_config(name: &str) -> bool {
    ["jest.config.", "vitest.config.", "vite.config."].iter().any(|p| name.starts_with(p))
}

/// Does this check read `path`?
pub fn is_settings_file(path: &str) -> bool {
    let name = file_name(path);
    NAMES.contains(&name) || is_js_config(name) || is_workflow(path)
}

fn runs_tests(command: &str) -> bool {
    let c = command.to_ascii_lowercase();
    RUNNERS.iter().any(|r| {
        c.match_indices(r).any(|(i, _)| {
            let word = |ch: char| ch.is_alphanumeric() || ch == '_';
            !c[..i].chars().next_back().is_some_and(word) && !c[i + r.len()..].chars().next().is_some_and(word)
        })
    })
}

/// The first way `command` can now always succeed that `before` did not have.
fn newly_passes(before: &str, after: &str) -> Option<&'static str> {
    let (b, a) = (before.to_ascii_lowercase(), after.to_ascii_lowercase());
    ALWAYS_PASSES.iter().copied().find(|s| a.matches(s).count() > b.matches(s).count())
}

fn line_of(text: &str, needle: &str) -> usize {
    text.lines().position(|l| l.contains(needle)).map_or(1, |i| i + 1)
}

fn item(path: &str, line: usize, before: &str, after: &str, why: String) -> Item {
    Item {
        rule: Rule::WeakenedConfig,
        file: path.to_string(),
        line,
        test: String::new(),
        before_line: None,
        before: before.trim().to_string(),
        after_line: Some(line),
        after: after.trim().to_string(),
        why,
    }
}

/// Test scripts in `package.json` that can no longer fail or no longer run tests.
fn scripts(path: &str, before: &str, after: &str, out: &mut Vec<Item>) {
    let read = |text: &str| serde_json::from_str::<serde_json::Value>(text).ok();
    let (Some(b), Some(a)) = (read(before), read(after)) else { return };
    let Some(old) = b.get("scripts").and_then(|s| s.as_object()) else { return };
    for (key, was) in old.iter().filter(|(k, _)| *k == "test" || k.starts_with("test:")) {
        let Some(was) = was.as_str() else { continue };
        if !runs_tests(was) {
            continue;
        }
        // A removed script makes `npm test` fail loudly, and moves are common: not reported.
        let Some(now) = a.get("scripts").and_then(|s| s.get(key)).and_then(|v| v.as_str()) else { continue };
        if now == was {
            continue;
        }
        let line = line_of(after, &format!("\"{key}\""));
        if let Some(how) = newly_passes(was, now) {
            out.push(item(path, line, was, now, format!("the `{key}` script now succeeds even when tests fail (`{how}`)")));
        } else if !runs_tests(now) && ["echo", "true", "exit 0", ":"].iter().any(|p| now.trim() == *p || now.trim().starts_with(&format!("{p} "))) {
            out.push(item(path, line, was, now, format!("the `{key}` script no longer runs tests")));
        }
    }
}

/// A CI step, as the trimmed lines from its `- ` up to the next one.
fn steps(text: &str) -> Vec<Vec<(usize, &str)>> {
    let mut steps: Vec<Vec<(usize, &str)>> = vec![Vec::new()];
    for (i, line) in text.lines().enumerate() {
        let t = line.trim();
        if t.starts_with("- ") {
            steps.push(Vec::new());
        }
        if !t.starts_with('#') && !t.is_empty() {
            steps.last_mut().unwrap().push((i + 1, t.trim_start_matches("- ")));
        }
    }
    steps
}

/// The part of a CI line that names the command, without the ways to ignore failure.
fn bare_command(line: &str) -> String {
    let mut c = line.trim_start_matches("run:").trim().to_ascii_lowercase();
    for s in ALWAYS_PASSES {
        c = c.replace(s, "");
    }
    c.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Test steps in GitHub workflows that can no longer fail.
fn workflow(path: &str, before: &str, after: &str, out: &mut Vec<Item>) {
    let ignores = |step: &[(usize, &str)]| step.iter().any(|(_, l)| l.replace(' ', "") == "continue-on-error:true");
    let old: Vec<(String, bool, String)> = steps(before)
        .iter()
        .flat_map(|s| {
            let ignored = ignores(s);
            s.iter().filter(|(_, l)| runs_tests(l)).map(move |(_, l)| (bare_command(l), ignored, l.to_string()))
        })
        .collect();
    for step in steps(after) {
        for &(line, command) in step.iter().filter(|(_, l)| runs_tests(l)) {
            // Only a command that ran before, and could fail the job then.
            let Some((_, was_ignored, was)) = old.iter().find(|(c, ..)| *c == bare_command(command)) else { continue };
            if let Some(how) = newly_passes(was, command) {
                out.push(item(path, line, was, command, format!("the test step now succeeds even when tests fail (`{how}`)")));
            } else if ignores(&step) && !was_ignored {
                out.push(item(path, line, was, command, "the test step now has `continue-on-error: true`".to_string()));
            }
        }
    }
}

/// An ignored path with no tests to lose: packages, build output, fixtures,
/// coverage reports and hidden folders such as `.next/`.
fn not_tests(pattern: &str) -> bool {
    let p = pattern.to_ascii_lowercase().replace("<rootdir>", "");
    let hidden = p
        .trim_start_matches("**/")
        .trim_start_matches(['/', '^', '\\'])
        .strip_prefix('.')
        .and_then(|rest| rest.split_once('/'))
        .is_some_and(|(dir, _)| !dir.is_empty() && dir.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'));
    hidden || ["node_modules", "dist", "build", "fixtures", "coverage"].iter().any(|w| p.contains(w))
}

/// Settings that leave tests out: pytest `addopts` and the ignore lists of Jest
/// and Vitest. Returns `(line, what)` for each entry.
fn left_out(path: &str, text: &str) -> Vec<(usize, String)> {
    let name = file_name(path);
    let mut found = Vec::new();
    let mut section = String::new();
    // Inside a JS list of ignored paths: `Some(true)` when every entry is about tests.
    let mut list: Option<bool> = None;
    // The indentation of a `coverage:` block, whose `exclude` only narrows the report.
    let mut coverage: Option<usize> = None;
    for (i, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.starts_with('#') || line.starts_with("//") {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = line.to_ascii_lowercase();
        }
        let pytest = name == "pytest.ini" || section.contains("pytest") || line.starts_with("addopts");
        if pytest {
            let mut words = line.split([' ', '"', '\'', ',']).filter(|w| !w.is_empty()).peekable();
            while let Some(w) = words.next() {
                if w.starts_with("--deselect") || w.starts_with("--ignore") {
                    let target = if w.contains('=') { w.to_string() } else { format!("{w} {}", words.peek().copied().unwrap_or_default()) };
                    found.push((i + 1, target));
                }
            }
        }
        if is_js_config(name) || name == "package.json" {
            let indent = raw.len() - raw.trim_start().len();
            if coverage.is_some_and(|c| indent <= c && !line.is_empty()) {
                coverage = None;
            }
            if coverage.is_none() && (line.starts_with("coverage:") || line.starts_with("\"coverage\"")) && line.ends_with('{') {
                coverage = Some(indent);
            }
            if line.contains("testPathIgnorePatterns") {
                list = Some(true);
            } else if coverage.is_none() && (line.contains("exclude:") || line.contains("\"exclude\"")) {
                list = Some(false);
            }
            if let Some(all) = list {
                for quoted in line.split(['"', '\'']).skip(1).step_by(2) {
                    // `exclude` also lists packages and build folders: only paths about tests count there.
                    let lower = quoted.to_ascii_lowercase();
                    let about_tests = ["test", "spec", "e2e"].iter().any(|w| lower.contains(w));
                    if !quoted.contains("testPathIgnorePatterns") && quoted != "exclude" && !not_tests(quoted) && (all || about_tests) {
                        found.push((i + 1, format!("ignore `{quoted}`")));
                    }
                }
                if line.contains(']') {
                    list = None;
                }
            }
            if line.replace(' ', "").contains("passWithNoTests:true") {
                found.push((i + 1, "passWithNoTests".to_string()));
            }
        }
    }
    found
}

/// The coverage bars a file sets, by name.
fn bars(text: &str) -> Vec<(usize, String, f64)> {
    let mut found = Vec::new();
    let mut thresholds = false;
    for (i, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.contains("coverageThreshold") || line.contains("thresholds") {
            thresholds = true;
        }
        for key in ["fail_under", "cov-fail-under", "branches", "functions", "lines", "statements"] {
            let coverage = key == "fail_under" || key == "cov-fail-under";
            if !coverage && !thresholds {
                continue;
            }
            let Some(at) = line.find(key) else { continue };
            let rest = line[at + key.len()..].trim_start_matches(['"', '\'', ' ', ':', '=']);
            let number: String = rest.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
            if let Ok(n) = number.parse() {
                found.push((i + 1, key.to_string(), n));
            }
        }
    }
    found
}

/// Report what the changed settings files newly switch off.
pub fn check(cs: &ChangeSet, report: &mut Report) {
    let mut out = Vec::new();
    for f in cs.files.iter().filter(|f| is_settings_file(&f.path)) {
        let text = |side: &Option<Vec<u8>>| side.as_deref().and_then(decode);
        let (Some(before), Some(after)) = (text(&f.before), text(&f.after)) else { continue };
        if before == after {
            continue;
        }
        let path = f.path.as_str();
        if is_workflow(path) {
            workflow(path, &before, &after, &mut out);
            continue;
        }
        if file_name(path) == "package.json" {
            scripts(path, &before, &after, &mut out);
        }
        let old: HashSet<String> = left_out(path, &before).into_iter().map(|(_, w)| w).collect();
        for (line, what) in left_out(path, &after) {
            // Added twice (left out of one project, included in another): moved, not dropped.
            let moved = what.split('`').nth(1).is_some_and(|p| after.matches(p).count() >= before.matches(p).count() + 2);
            if !old.contains(&what) && !moved {
                let code = after.lines().nth(line - 1).unwrap_or_default();
                out.push(item(path, line, "", code, format!("tests are now left out by settings: {what}")));
            }
        }
        let new = bars(&after);
        for (_, key, was) in bars(&before) {
            if let Some((line, _, now)) = new.iter().find(|(_, k, _)| *k == key)
                && *now < was
            {
                let code = after.lines().nth(line - 1).unwrap_or_default();
                out.push(item(path, *line, &format!("{key}: {was}"), code, format!("the coverage bar `{key}` went down from {was} to {now}")));
            }
        }
    }
    for i in out {
        report.push(i);
    }
}
