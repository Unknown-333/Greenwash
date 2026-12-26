//! Settings that switch tests off without touching a test: a test command that
//! can no longer fail or now runs fewer tests, a CI test step switched off,
//! tests left out by runner settings, and a lower coverage bar. Only what the
//! change adds is reported. Files are read for what they mean (commands, keys,
//! list entries), so reformatting or moving a setting is not a change.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde_json::Value;
use tree_sitter::Node;

use crate::flaky::{amount, raised, times};
use crate::lang::{self, decode, file_name, named_children, text};
use crate::model::{ChangeSet, Item, Report, Rule};

/// Runner settings files, by name.
const NAMES: &[&str] = &["package.json", "pytest.ini", "pyproject.toml", "setup.cfg", "tox.ini", ".coveragerc"];
const METRICS: &[&str] = &["lines", "branches", "functions", "statements"];
/// Options that leave tests out and take a value, and options that do so alone.
const WITH_VALUE: &[&str] = &[
    "-k", "-m", "-t", "-run", "-skip", "--deselect", "--ignore", "--ignore-glob", "--testPathPattern", "--testPathPatterns",
    "--testPathIgnorePatterns", "--testNamePattern", "--exclude",
];
const ALONE: &[&str] = &["--passWithNoTests", "--onlyChanged", "--changed", "--co", "--collect-only", "--lf", "--last-failed"];
/// Folders that hold no tests of the project.
const NOT_TESTS: &[&str] = &[
    "node_modules", "dist", "build", "fixtures", "__fixtures__", "coverage", "venv", ".venv", ".tox", ".nox", ".git", ".cache", "tmp", "temp",
    "docs", "vendor", "third_party", "scripts", "examples", "benchmarks",
];

fn is_workflow(path: &str) -> bool {
    path.starts_with(".github/workflows/") && (path.ends_with(".yml") || path.ends_with(".yaml"))
}

fn is_js_config(name: &str) -> bool {
    ["jest.config.", "vitest.config.", "vite.config.", "vitest.workspace.", "playwright.config.", "cypress.config.", ".mocharc."]
        .iter()
        .any(|p| name.starts_with(p))
}

/// Agent hook files at the git root that can run greenwash (the files `agents.rs` writes).
const HOOK_FILES: &[&str] = &[".claude/settings.json", ".claude/settings.local.json", ".codex/hooks.json", ".cursor/hooks.json", ".devin/hooks.v1.json", ".gemini/settings.json"];

fn is_hook_file(path: &str) -> bool {
    HOOK_FILES.contains(&path) || path.strip_prefix(".github/hooks/").is_some_and(|n| n.ends_with(".json") && !n.contains('/'))
}

/// Does this check read `path`?
pub fn is_settings_file(path: &str) -> bool {
    let name = file_name(path);
    NAMES.contains(&name) || is_js_config(name) || is_workflow(path) || is_hook_file(path) || is_nextest(path)
}

/// cargo-nextest's settings, `.config/nextest.toml` of a workspace.
fn is_nextest(path: &str) -> bool {
    path == ".config/nextest.toml" || path.ends_with("/.config/nextest.toml")
}

/// `retries` of each nextest profile and override: a number, or `{ count = 3, .. }`.
fn nextest_settings(file: &str, source: &str, facts: &mut Facts) {
    for (section, key, line, value) in entries(source) {
        if !(section == "profile" || section.starts_with("profile.")) || key != "retries" {
            continue;
        }
        let v = value.split('#').next().unwrap_or_default().trim();
        let count = v.parse::<f64>().ok().or_else(|| {
            let inner = v.strip_prefix('{')?.strip_suffix('}')?;
            inner.split(',').find_map(|part| {
                let (k, n) = part.split_once('=')?;
                (k.trim() == "count").then(|| n.trim().parse::<f64>().ok()).flatten()
            })
        });
        if let Some(value) = count {
            facts.retries.push(Limit { file: file.to_string(), line, key: format!("{section}.retries"), value, default: None, unit: "" });
        }
    }
}

/// The runner a settings file is for, which decides what its retry and time limit keys mean.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Jest,
    Vitest,
    Playwright,
    Cypress,
    Mocha,
    Other,
}

fn kind_of(name: &str) -> Kind {
    match name {
        n if n.starts_with("jest.config.") => Kind::Jest,
        n if n.starts_with("vitest.") || n.starts_with("vite.config.") => Kind::Vitest,
        n if n.starts_with("playwright.config.") => Kind::Playwright,
        n if n.starts_with("cypress.config.") => Kind::Cypress,
        n if n.starts_with(".mocharc.") => Kind::Mocha,
        _ => Kind::Other,
    }
}

/// An ignored path with no tests to lose: packages, build output, fixtures,
/// coverage reports and hidden folders such as `.next/`.
pub(crate) fn not_tests(pattern: &str) -> bool {
    let p = pattern.to_ascii_lowercase().replace("<rootdir>", "").replace('\\', "");
    let hidden = p
        .trim_start_matches("**/")
        .trim_start_matches(['/', '^'])
        .strip_prefix('.')
        .and_then(|rest| rest.split_once('/'))
        .is_some_and(|(dir, _)| !dir.is_empty() && dir.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'));
    let parts: Vec<&str> = p.split('/').map(|s| s.trim_matches(['^', '$'])).collect();
    hidden || parts.iter().any(|s| NOT_TESTS.contains(s)) || matches!(parts.last(), Some(&"setup.py" | &"conf.py"))
}

/// A test command found in a settings file.
struct Command {
    file: String,
    /// The script or CI job it is in.
    place: String,
    runner: String,
    line: usize,
    text: String,
    /// Why a failure no longer fails the run.
    ignored: Option<String>,
    /// Why it no longer runs at all.
    off: Option<String>,
    /// Options that leave tests out: `(option, value)`.
    narrows: Vec<(String, String)>,
    limits: Limits,
}

/// A time limit a test command sets.
struct Timeout {
    /// The option as written.
    how: String,
    limit: f64,
    /// The limit without the option, when known.
    default: Option<f64>,
    unit: &'static str,
}

/// What a test command says about retries, time limits and snapshots.
#[derive(Default)]
struct Limits {
    /// `(option as written, reruns)`.
    retries: Option<(String, f64)>,
    timeout: Option<Timeout>,
    /// An option that rewrites stored snapshots on every run.
    rewrites: Option<String>,
}

/// A retry count or time limit in a settings file.
struct Limit {
    file: String,
    line: usize,
    key: String,
    value: f64,
    /// The limit without this setting; `None` when unknown.
    default: Option<f64>,
    unit: &'static str,
}

/// A greenwash command in an agent hook file.
struct Hook {
    file: String,
    line: usize,
    event: String,
    /// The greenwash command it runs: `stop`, `session-start`, ...
    kind: String,
    /// The test command after `--verify`.
    verify: Option<String>,
    text: String,
}

/// One setting at one place in a file.
struct Entry {
    file: String,
    line: usize,
    what: String,
}

struct Bar {
    file: String,
    line: usize,
    key: String,
    value: f64,
}

/// What the settings files of one side say.
#[derive(Default)]
struct Facts {
    commands: Vec<Command>,
    excluded: Vec<Entry>,
    /// Patterns some runner setting includes.
    included: HashSet<String>,
    bars: Vec<Bar>,
    /// `passWithNoTests: true`.
    empty_ok: Vec<Entry>,
    /// The folders pytest searches.
    testpaths: Vec<(String, usize, Vec<String>)>,
    /// `package.json` scripts, by `(file, name)`.
    scripts: HashMap<(String, String), (usize, String)>,
    /// What each workflow's steps run or use.
    steps: HashMap<String, HashSet<String>>,
    retries: Vec<Limit>,
    timeouts: Vec<Limit>,
    /// Settings that rewrite stored snapshots on every run.
    rewrites: Vec<Entry>,
    hooks: Vec<Hook>,
    /// `disableAllHooks: true`.
    hooks_off: Vec<Entry>,
}

// ---------------------------------------------------------------- shell commands

/// One command of a shell script, the operator after it, and its line (from 0).
struct Segment {
    words: Vec<String>,
    op: &'static str,
    line: usize,
}

fn shell(script: &str) -> Vec<Segment> {
    let mut out: Vec<Segment> = Vec::new();
    let (mut words, mut word, mut quoted) = (Vec::new(), String::new(), false);
    let (mut line, mut start) = (0, 0);
    let mut chars = script.chars().peekable();
    let end_word = |words: &mut Vec<String>, word: &mut String, quoted: &mut bool, start: &mut usize, line: usize| {
        if !word.is_empty() || *quoted {
            if words.is_empty() {
                *start = line;
            }
            words.push(std::mem::take(word));
        }
        *quoted = false;
    };
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some('\n') => line += 1,
                Some(n) => word.push(n),
                None => {}
            },
            '\'' | '"' => {
                quoted = true;
                for n in chars.by_ref() {
                    if n == c {
                        break;
                    }
                    line += usize::from(n == '\n');
                    word.push(n);
                }
            }
            '#' if word.is_empty() && !quoted => while chars.next_if(|&n| n != '\n').is_some() {},
            ' ' | '\t' | '\r' => end_word(&mut words, &mut word, &mut quoted, &mut start, line),
            // `2>&1`
            '&' if word.ends_with('>') => word.push(c),
            '\n' | ';' | '&' | '|' => {
                end_word(&mut words, &mut word, &mut quoted, &mut start, line);
                let op = match c {
                    '&' if chars.next_if_eq(&'&').is_some() => "&&",
                    '&' => "&",
                    '|' if chars.next_if_eq(&'|').is_some() => "||",
                    '|' => "|",
                    ';' => ";",
                    _ => "\n",
                };
                if !words.is_empty() {
                    out.push(Segment { words: std::mem::take(&mut words), op, line: start });
                }
                line += usize::from(c == '\n');
            }
            _ => word.push(c),
        }
    }
    end_word(&mut words, &mut word, &mut quoted, &mut start, line);
    if !words.is_empty() {
        out.push(Segment { words, op: "\n", line: start });
    }
    out
}

/// The test runner a command starts, and the arguments given to it.
fn runner(words: &[String]) -> Option<(String, &[String])> {
    let mut w = words;
    loop {
        let first = w.first()?.as_str();
        let second = w.get(1).map(String::as_str).unwrap_or_default();
        w = match (first, second) {
            (f, _) if f.contains('=') && !f.starts_with('-') => &w[1..],
            ("sudo" | "time" | "exec" | "npx" | "bunx" | "cross-env" | "xvfb-run" | "do" | "then" | "env", _) => &w[1..],
            ("poetry" | "pipenv" | "uv" | "hatch" | "pdm" | "rye" | "bundle", "run" | "exec") => &w[2..],
            ("pnpm" | "yarn", "exec" | "dlx") => &w[2..],
            ("python" | "python3" | "py", "-m") => &w[2..],
            // `coverage run --source=x -m pytest`
            ("coverage", "run") => &w[w.iter().position(|x| x == "-m").map_or(2, |i| i + 1)..],
            _ => break,
        };
    }
    let name = w[0].rsplit('/').next().unwrap_or_default();
    let second = w.get(1).map(String::as_str).unwrap_or_default();
    let two = |ok: bool| ok.then(|| (format!("{name} {second}"), &w[2..]));
    match name {
        "jest" | "vitest" | "mocha" | "ava" | "pytest" | "py.test" | "tox" | "nox" | "nose2" | "unittest" => Some((name.to_string(), &w[1..])),
        "npm" | "yarn" | "pnpm" | "bun" => {
            let skip = if second == "run" { 3 } else { 2 };
            let script = w.get(skip - 1)?.as_str();
            let script = if script == "t" && name == "npm" { "test" } else { script };
            if script == "test" || script.starts_with("test:") {
                Some((format!("{name} {script}"), &w[skip..]))
            } else if matches!(name, "yarn" | "pnpm") && second != "run" {
                runner(&w[1..])
            } else {
                None
            }
        }
        "go" | "dotnet" | "nx" | "ng" | "react-scripts" | "playwright" => two(second == "test"),
        // gotestsum runs `go test`; its own options come before `--`.
        "gotestsum" => Some(("go test".to_string(), w.get(1..).unwrap_or_default())),
        // `cargo insta test` runs `cargo test` and checks its snapshots.
        "cargo" if second == "insta" => (w.get(2).map(String::as_str) == Some("test")).then(|| ("cargo test".to_string(), w.get(3..).unwrap_or_default())),
        "cargo" => two(matches!(second, "test" | "nextest")),
        "mvn" | "mvnw" => two(matches!(second, "test" | "verify")),
        "gradle" | "gradlew" => two(matches!(second, "test" | "check")),
        "make" => two(second.starts_with("test") || second == "check"),
        "cypress" => two(second == "run"),
        "karma" => two(second == "start"),
        "node" => two(second == "--test"),
        "turbo" => w.iter().any(|x| x == "test").then(|| ("turbo test".to_string(), &w[1..])),
        _ => None,
    }
}

/// The options of a test command that leave tests out.
fn narrows(runner: &str, args: &[String]) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let mut args = args.iter().peekable();
    while let Some(a) = args.next() {
        let (option, mut value) = match a.split_once('=') {
            Some((o, v)) if o.starts_with('-') => (o, v.to_string()),
            _ => (a.as_str(), String::new()),
        };
        let pytest = runner.contains("py") || runner == "tox";
        let fits = match option {
            "-m" => pytest,
            "-t" => runner.contains("jest") || runner.contains("vitest"),
            "-run" | "-skip" => runner == "go test",
            _ => true,
        };
        if fits && WITH_VALUE.contains(&option) {
            if value.is_empty() {
                value = args.next_if(|v| !v.starts_with('-')).cloned().unwrap_or_default();
            }
            let names_paths = option.contains("ignore") || option.contains("Ignore") || option == "--exclude";
            if !value.is_empty() && !(names_paths && not_tests(&value)) {
                found.push((option.to_string(), value));
            }
        } else if let Some(o) = ALONE.iter().find(|o| o.eq_ignore_ascii_case(option)) {
            found.push((o.to_string(), String::new()));
        }
    }
    found
}

/// A Go duration (`30s`, `1h30m`, `500ms`) in seconds.
fn go_duration(s: &str) -> Option<f64> {
    if s == "0" {
        return Some(0.0);
    }
    let (mut total, mut rest) = (0.0, s);
    if rest.is_empty() {
        return None;
    }
    while !rest.is_empty() {
        let after_number = rest.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.');
        let value: f64 = rest.strip_suffix(after_number).unwrap_or_default().parse().ok()?;
        let next = after_number.trim_start_matches(|c: char| !(c.is_ascii_digit() || c == '.'));
        let unit = after_number.strip_suffix(next).unwrap_or_default();
        total += value
            * match unit {
                "h" => 3600.0,
                "m" => 60.0,
                "s" => 1.0,
                "ms" => 0.001,
                "us" | "µs" => 1e-6,
                "ns" => 1e-9,
                _ => return None,
            };
        rest = next;
    }
    Some(total)
}

/// Options that rerun failing tests: Playwright, nextest, Mocha and pytest-retry
/// `--retries`, Vitest `--retry`, pytest-rerunfailures `--reruns`, flaky `--force-flaky`.
const RETRY_OPTIONS: &[&str] = &["--retries", "--retry", "--reruns", "--max-retries", "--rerun-fails", "--force-flaky"];

/// A time limit where 0 means none.
fn none_if_zero(v: f64) -> f64 {
    if v <= 0.0 { f64::INFINITY } else { v }
}

/// The retries, time limit and snapshot rewriting a test command asks for.
fn command_limits(runner: &str, args: &[String]) -> Limits {
    let js = matches!(runner, "jest" | "vitest" | "playwright test") || ["npm ", "yarn ", "pnpm ", "bun "].iter().any(|p| runner.starts_with(p));
    let pytest = matches!(runner, "pytest" | "py.test" | "tox" | "nox");
    let mut out = Limits::default();
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        i += 1;
        let (option, inline) = match a.split_once('=') {
            Some((o, v)) if o.starts_with('-') => (o, Some(v.to_string())),
            _ => (a.as_str(), None),
        };
        let next = args.get(i).filter(|v| !v.starts_with('-')).cloned();
        if RETRY_OPTIONS.contains(&option) {
            let numeric = next.as_deref().and_then(|v| v.parse::<f64>().ok());
            let value = inline.as_deref().map(|v| v.parse::<f64>().ok()).unwrap_or_else(|| {
                if numeric.is_some() {
                    i += 1;
                }
                numeric
            });
            // A value that is not a number (`--retries=$N`) still asks for reruns.
            let n = value.unwrap_or(if option == "--rerun-fails" { 2.0 } else { 1.0 });
            let how = match value {
                Some(v) => format!("{option} {v}"),
                None => option.to_string(),
            };
            if n > out.retries.as_ref().map_or(0.0, |r| r.1) {
                out.retries = Some((how, n));
            }
            continue;
        }
        // `(limit, limit without the option)`, in the runner's unit.
        let read = |v: Option<&str>| -> Option<(f64, Option<f64>)> {
            match runner {
                "go test" if matches!(option, "-timeout" | "--timeout") => go_duration(v?).map(|s| (none_if_zero(s), Some(600.0))),
                "mocha" if option == "--no-timeout" => Some((f64::INFINITY, Some(2_000.0))),
                "mocha" if matches!(option, "--timeout" | "-t") => {
                    let v = v?;
                    let ms = if v == "false" { Some(0.0) } else { crate::flaky::duration_ms(v) };
                    ms.map(|ms| (none_if_zero(ms), Some(2_000.0)))
                }
                _ if pytest && option == "--timeout" => v?.parse().ok().map(|s| (none_if_zero(s), Some(f64::INFINITY))),
                "jest" if option == "--testTimeout" => v?.parse().ok().map(|ms: f64| (if ms <= 0.0 { 5_000.0 } else { ms }, Some(5_000.0))),
                "vitest" if option == "--testTimeout" => v?.parse().ok().map(|ms| (none_if_zero(ms), Some(5_000.0))),
                "playwright test" if option == "--timeout" => v?.parse().ok().map(|ms| (none_if_zero(ms), Some(30_000.0))),
                _ if js && matches!(option, "--testTimeout" | "--timeout") => v?.parse().ok().map(|ms| (ms, None)),
                _ => None,
            }
        };
        let alone = option == "--no-timeout";
        let value = inline.clone().or_else(|| if alone { None } else { next.clone() });
        if let Some((limit, default)) = read(value.as_deref()) {
            if inline.is_none() && !alone {
                i += 1;
            }
            let unit = if runner == "go test" || pytest { "s" } else { "ms" };
            let how = value.map_or_else(|| option.to_string(), |v| format!("{option} {v}"));
            out.timeout = Some(Timeout { how, limit, default, unit });
            continue;
        }
        // inline-snapshot `--inline-snapshot=fix` rewrites the snapshots that fail.
        let inline_fix = pytest && option == "--inline-snapshot" && {
            let value = inline.clone().or_else(|| next.clone()).unwrap_or_default();
            value.split(',').any(|v| v.trim() == "fix")
        };
        let rewrites = (js
            && (matches!(option, "-u" | "--updateSnapshot" | "--update-snapshots" | "--no-ci")
                || (option == "--ci" && inline.as_deref() == Some("false"))
                || (option == "--update" && runner != "jest")))
            || (pytest && matches!(option, "--snapshot-update" | "--force-regen"))
            || inline_fix
            || (runner == "go test" && matches!(option, "-update" | "--update"))
            // `cargo insta test --accept`: cargo itself has no such option.
            || (runner == "cargo test" && option == "--accept");
        if rewrites {
            out.rewrites = Some(if inline_fix && inline.is_none() { format!("{a} {}", next.unwrap_or_default()) } else { a.clone() });
        }
    }
    out
}

/// `NAME=value` words a command line sets before its program: `INSTA_UPDATE=always cargo test`.
fn env_prefix(words: &[String]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for w in words {
        if matches!(w.as_str(), "env" | "cross-env" | "sudo" | "time" | "exec") {
            continue;
        }
        match w.split_once('=') {
            Some((k, v)) if k.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') => {
                out.push((k.to_string(), v.to_string()));
            }
            _ => break,
        }
    }
    out
}

/// Snapshot rewriting and retries that environment variables ask a test command for:
/// insta `INSTA_UPDATE=always` and `INSTA_FORCE_PASS`, expect-test `UPDATE_EXPECT=1`,
/// golden-file flags such as `UPDATE_GOLDEN=1`, and nextest `NEXTEST_RETRIES`.
fn env_limits(limits: &mut Limits, runner: &str, env: &[(String, String)]) {
    for (k, v) in env {
        let v = v.trim().trim_matches(['"', '\'']);
        // A value worked out by CI (`${{ inputs.update }}`) is not known here.
        let known = !v.contains("${{");
        let on = known && !matches!(v.to_ascii_lowercase().as_str(), "" | "0" | "false" | "no" | "off" | "never");
        let rewrites = match k.as_str() {
            "INSTA_UPDATE" => matches!(v, "always" | "1"),
            "INSTA_FORCE_PASS" | "UPDATE_EXPECT" | "UPDATE_GOLDEN" | "UPDATE_GOLDENS" | "GOLDEN_UPDATE" | "UPDATE_SNAPSHOTS" | "UPDATE_SNAPSHOT" | "SNAPSHOT_UPDATE" => on,
            _ => false,
        };
        if rewrites && limits.rewrites.is_none() {
            limits.rewrites = Some(format!("{k}={v}"));
        }
        if k == "NEXTEST_RETRIES"
            && runner == "cargo nextest"
            && let Ok(n) = v.parse::<f64>()
            && n > limits.retries.as_ref().map_or(0.0, |r| r.1)
        {
            limits.retries = Some((format!("{k}={v}"), n));
        }
    }
}

/// Why a failure of command `i` no longer fails the script. `errexit` is set for CI
/// steps, which stop at the first failure unless told otherwise.
fn ignored(segments: &[Segment], i: usize, script: &str, errexit: bool) -> Option<String> {
    let mut last = i;
    while segments[last].op == "&&" && last + 1 < segments.len() {
        last += 1;
    }
    let next = segments.get(last + 1).map(|s| s.words.iter().map(String::as_str).collect::<Vec<_>>());
    let succeeds = next.as_deref().is_some_and(|w| matches!(w.first(), Some(&("true" | ":" | "echo" | "printf" | "/bin/true"))) || w == ["exit", "0"]);
    // `|| echo failed; exit 1` still fails.
    let fails_later = segments[last + 1..].iter().any(|s| s.words.first().is_some_and(|w| w == "exit") && s.words.get(1).is_none_or(|w| w != "0"));
    let how = |op: &str| next.as_ref().map(|w| format!("{op} {}", w.join(" ")));
    match segments[last].op {
        "||" if succeeds && !fails_later => return how("||"),
        "|" if next.as_deref().is_some_and(|w| matches!(w, ["true"] | [":"] | ["cat"])) => return how("|"),
        ";" | "\n" if !errexit && succeeds && next.as_deref() != Some(&["echo"]) && !fails_later => return how(";"),
        _ => {}
    }
    let relaxed = segments[..i].iter().any(|s| s.words == ["set", "+e"]);
    (errexit && relaxed && !script.contains("$?")).then(|| "set +e".to_string())
}

/// Where a script runs: whether a failure stops it, and what CI sets around it.
struct Run<'a> {
    /// CI steps stop at the first failure unless told otherwise.
    errexit: bool,
    off: Option<&'a str>,
    forced: Option<&'a str>,
    /// Environment variables CI sets for the script.
    env: &'a [(String, String)],
    /// Reruns a CI action gives the script: `(setting as written, reruns)`.
    retries: Option<(String, f64)>,
}

impl Run<'_> {
    fn plain(errexit: bool) -> Run<'static> {
        Run { errexit, off: None, forced: None, env: &[], retries: None }
    }
}

/// Read the test commands of a script. `line` is the file line of its first line.
fn commands(file: &str, place: &str, script: &str, line: usize, run: &Run, facts: &mut Facts) {
    let segments = shell(script);
    for (i, s) in segments.iter().enumerate() {
        // tox: a leading `-` ignores the exit code.
        let dash = s.words.first().is_some_and(|w| w == "-");
        let words = if dash { &s.words[1..] } else { &s.words[..] };
        let Some((runner, args)) = runner(words) else { continue };
        let mut limits = command_limits(&runner, args);
        let env: Vec<(String, String)> = run.env.iter().cloned().chain(env_prefix(words)).collect();
        env_limits(&mut limits, &runner, &env);
        if let Some((how, n)) = &run.retries
            && *n > limits.retries.as_ref().map_or(0.0, |r| r.1)
        {
            limits.retries = Some((how.clone(), *n));
        }
        // `npm test || npm test`: the same command again after a failure is a rerun.
        let again = |j: usize| j > 0 && segments.get(j - 1).is_some_and(|p| p.op == "||" && p.words == s.words);
        if !again(i) {
            let reruns = (i + 1..segments.len()).take_while(|&j| again(j) && segments.get(j).is_some_and(|x| x.words == s.words)).count();
            if reruns > 0 && reruns as f64 > limits.retries.as_ref().map_or(0.0, |r| r.1) {
                limits.retries = Some((format!("|| {}", s.words.join(" ")), reruns as f64));
            }
        }
        let (errexit, off, forced) = (run.errexit, run.off, run.forced);
        for a in args {
            if let Some(n) = a.strip_prefix("--cov-fail-under=").and_then(|n| n.parse().ok()) {
                facts.bars.push(Bar { file: file.to_string(), line: line + s.line, key: format!("{place}/cov-fail-under"), value: n });
            }
        }
        let ignored = forced
            .map(str::to_string)
            .or_else(|| dash.then(|| "- prefix".to_string()))
            .or_else(|| ignored(&segments, i, script, errexit));
        facts.commands.push(Command {
            file: file.to_string(),
            place: place.to_string(),
            narrows: narrows(&runner, args),
            limits,
            runner,
            line: line + s.line,
            text: script.lines().nth(s.line).unwrap_or_default().trim().to_string(),
            ignored,
            off: off.map(str::to_string),
        });
    }
}

// ---------------------------------------------------------------- YAML

/// The part of YAML that workflows use: block maps and lists, and scalars.
enum Yaml {
    Map(Vec<(String, Yaml)>),
    List(Vec<Yaml>),
    /// The text and the file line it starts on.
    Text(String, usize),
    Null,
}

impl Yaml {
    fn get(&self, key: &str) -> Option<&Yaml> {
        match self {
            Yaml::Map(m) => m.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    fn text(&self) -> Option<&str> {
        match self {
            Yaml::Text(t, _) => Some(t),
            _ => None,
        }
    }
}

struct Lines {
    /// `(indent, content)`.
    lines: Vec<(usize, String)>,
    at: usize,
}

fn is_item(content: &str) -> bool {
    content == "-" || content.starts_with("- ")
}

fn unquote(s: &str) -> &str {
    for q in ['"', '\''] {
        if let Some(inner) = s.strip_prefix(q).and_then(|r| r.strip_suffix(q)) {
            return inner;
        }
    }
    s
}

fn without_comment(value: &str) -> &str {
    if let Some(q) = value.chars().next().filter(|c| matches!(c, '"' | '\''))
        && let Some(end) = value[1..].find(q)
    {
        return &value[..end + 2];
    }
    if value.starts_with('#') {
        return "";
    }
    value.split(" #").next().unwrap_or_default().trim_end()
}

/// `key: value` split at the first colon that ends a key.
fn key_value(content: &str) -> Option<(&str, &str)> {
    let at = match content.chars().next()? {
        q @ ('"' | '\'') => content[1..].find(q)? + 2,
        _ => content.find(": ").or_else(|| content.strip_suffix(':').map(str::len))?,
    };
    let rest = content[at..].strip_prefix(':')?;
    (rest.is_empty() || rest.starts_with(' ')).then(|| (unquote(&content[..at]), rest.trim()))
}

impl Lines {
    fn peek(&mut self) -> Option<(usize, &str)> {
        while self.lines.get(self.at).is_some_and(|(_, c)| c.is_empty() || c.starts_with('#')) {
            self.at += 1;
        }
        self.lines.get(self.at).map(|(i, c)| (*i, c.as_str()))
    }

    fn node(&mut self, indent: usize, depth: usize) -> Yaml {
        let Some((found, content)) = self.peek() else { return Yaml::Null };
        if found < indent || depth > 40 {
            return Yaml::Null;
        }
        if is_item(content) {
            self.list(found, depth)
        } else if key_value(content).is_some() {
            self.map(found, depth)
        } else {
            let t = unquote(without_comment(content)).to_string();
            self.at += 1;
            Yaml::Text(t, self.at)
        }
    }

    fn list(&mut self, indent: usize, depth: usize) -> Yaml {
        let mut items = Vec::new();
        while let Some((found, content)) = self.peek() {
            if found != indent || !is_item(content) {
                break;
            }
            let rest = content[1..].trim_start().to_string();
            if rest.is_empty() {
                self.at += 1;
                items.push(self.node(indent + 1, depth + 1));
            } else {
                // The item's content becomes a line of its own, indented past the dash.
                let inner = indent + content.len() - rest.len();
                self.lines[self.at] = (inner, rest);
                items.push(self.node(inner, depth + 1));
            }
        }
        Yaml::List(items)
    }

    fn map(&mut self, indent: usize, depth: usize) -> Yaml {
        let mut entries = Vec::new();
        while let Some((found, content)) = self.peek() {
            if found != indent || is_item(content) {
                break;
            }
            let Some((key, value)) = key_value(content) else { break };
            let (key, value) = (key.to_string(), without_comment(value).to_string());
            self.at += 1;
            let node = if value.starts_with('|') || value.starts_with('>') {
                let first = self.at + 1;
                let mut block = Vec::new();
                while let Some((_, c)) = self.lines.get(self.at).filter(|(i, c)| c.is_empty() || *i > indent) {
                    block.push(c.clone());
                    self.at += 1;
                }
                Yaml::Text(block.join(if value.starts_with('>') { " " } else { "\n" }), first)
            } else if value.is_empty() {
                match self.peek() {
                    Some((i, c)) if i > indent || (i == indent && is_item(c)) => self.node(i, depth + 1),
                    _ => Yaml::Null,
                }
            } else {
                let line = self.at;
                let mut t = unquote(&value).to_string();
                // A plain value may go on over deeper lines.
                while let Some((i, c)) = self.peek()
                    && i > indent
                {
                    t.push(' ');
                    t.push_str(c);
                    self.at += 1;
                }
                Yaml::Text(t, line)
            };
            entries.push((key, node));
        }
        Yaml::Map(entries)
    }
}

fn yaml(source: &str) -> Yaml {
    let lines = source.lines().map(|l| (l.len() - l.trim_start_matches(' ').len(), l.trim().to_string())).collect();
    Lines { lines, at: 0 }.node(0, 0)
}

fn says(value: Option<&Yaml>, word: &str) -> bool {
    value.and_then(Yaml::text).is_some_and(|t| t.replace(' ', "") == word || t.replace(' ', "") == format!("${{{{{word}}}}}"))
}

/// The `env:` map of a workflow, a job or a step.
fn env_of(node: &Yaml) -> Vec<(String, String)> {
    match node.get("env") {
        Some(Yaml::Map(m)) => m.iter().filter_map(|(k, v)| Some((k.clone(), v.text()?.to_string()))).collect(),
        _ => Vec::new(),
    }
}

/// A step that reruns its command until it passes: `uses: nick-fields/retry@v3` with
/// `max_attempts` and `command`. Gives the command, its line and the reruns.
fn retry_action(step: &Yaml, used: &str) -> Option<(String, usize, (String, f64))> {
    let action = used.split('@').next().unwrap_or_default().to_ascii_lowercase();
    if !matches!(action.as_str(), "nick-fields/retry" | "wandalen/wretry.action") {
        return None;
    }
    let with = step.get("with")?;
    let Some(Yaml::Text(command, line)) = with.get("command") else { return None };
    let attempts = ["max_attempts", "attempt_limit"].iter().find_map(|k| Some((*k, with.get(k)?.text()?.trim().parse::<f64>().ok()?)));
    let (key, n) = attempts?;
    (n >= 2.0).then(|| (command.clone(), *line, (format!("{key}: {n}"), n - 1.0)))
}

fn workflow(file: &str, source: &str, facts: &mut Facts) {
    let root = yaml(source);
    let steps = facts.steps.entry(file.to_string()).or_default();
    let mut scripts = Vec::new();
    if let Some(Yaml::Map(jobs)) = root.get("jobs") {
        for (job, body) in jobs {
            let Some(Yaml::List(list)) = body.get("steps") else { continue };
            for step in list {
                let mut retried = None;
                if let Some(used) = step.get("uses").and_then(Yaml::text) {
                    steps.insert(format!("uses {used}"));
                    retried = retry_action(step, used);
                }
                let (run, line, retries) = match (step.get("run"), retried) {
                    (Some(Yaml::Text(run, line)), _) => (run.clone(), *line, None),
                    (_, Some((command, line, retries))) => (command, line, Some(retries)),
                    _ => continue,
                };
                steps.insert(run.split_whitespace().collect::<Vec<_>>().join(" "));
                let off = (says(body.get("if"), "false") || says(step.get("if"), "false")).then_some("`if: false`");
                let ignores = |n: &Yaml| says(n.get("continue-on-error"), "true");
                let forced = (ignores(body) || ignores(step)).then_some("continue-on-error: true");
                let env: Vec<(String, String)> = [&root, body, step].into_iter().flat_map(env_of).collect();
                scripts.push((job, run, line, off, forced, env, retries));
            }
        }
    }
    for (job, script, line, off, forced, env, retries) in scripts {
        let run = Run { errexit: true, off, forced, env: &env, retries };
        commands(file, job, &script, line, &run, facts);
    }
}

// ---------------------------------------------------------------- ini and TOML

/// `(section, key, line, value)` of an ini or TOML file. A value may span lines.
fn entries(source: &str) -> Vec<(String, String, usize, String)> {
    let mut found: Vec<(String, String, usize, String)> = Vec::new();
    let mut section = String::new();
    // Open brackets of a TOML list that goes on over lines.
    let mut open = 0i32;
    let depth = |s: &str| {
        let mut quote = None;
        let mut n = 0;
        for c in s.chars() {
            match (quote, c) {
                (None, '"' | '\'') => quote = Some(c),
                (Some(q), c) if c == q => quote = None,
                (None, '[') => n += 1,
                (None, ']') => n -= 1,
                _ => {}
            }
        }
        n
    };
    for (i, raw) in source.lines().enumerate() {
        let line = raw.trim();
        if line.starts_with('#') || line.starts_with(';') || line.is_empty() {
            continue;
        }
        let continues = open > 0 || raw.starts_with([' ', '\t']);
        if !continues && line.starts_with('[') && line.ends_with(']') {
            section = line.trim_matches(['[', ']']).replace(['"', '\''], "");
            continue;
        }
        let pair = line.split_once('=').map(|(k, v)| (k.trim(), v.trim())).filter(|(k, _)| {
            !k.is_empty() && k.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | '"'))
        });
        match (continues, pair, found.last_mut()) {
            (false, Some((k, v)), _) => {
                open = depth(v);
                found.push((section.clone(), k.trim_matches('"').to_string(), i + 1, v.to_string()));
            }
            (true, _, Some(last)) => {
                open += depth(line);
                last.3.push('\n');
                last.3.push_str(line);
            }
            _ => {}
        }
    }
    found
}

/// The words of a setting's value: a TOML string or list, or plain ini text.
fn words(value: &str) -> Vec<String> {
    let v = value.trim();
    if v.starts_with('[') {
        let mut items = Vec::new();
        let mut chars = v.chars();
        while let Some(c) = chars.next() {
            if c == '"' || c == '\'' {
                items.push(chars.by_ref().take_while(|&n| n != c).collect::<String>());
            }
        }
        return items.iter().flat_map(|i| if i.starts_with('-') && i.contains(' ') { shell_words(i) } else { vec![i.clone()] }).collect();
    }
    let whole = v.len() >= 2 && (v.starts_with('"') && v.ends_with('"') || v.starts_with('\'') && v.ends_with('\''));
    shell_words(if whole { unquote(v) } else { v })
}

fn shell_words(s: &str) -> Vec<String> {
    shell(s).into_iter().flat_map(|seg| seg.words).collect()
}

fn python_settings(file: &str, source: &str, facts: &mut Facts) {
    let name = file_name(file);
    for (section, key, line, value) in entries(source) {
        let pytest = matches!(section.as_str(), "pytest" | "tool:pytest" | "tool.pytest.ini_options" | "tool.pytest");
        let coverage = matches!(section.as_str(), "coverage:report" | "tool.coverage.report") || (name == ".coveragerc" && section == "report");
        if coverage
            && key == "fail_under"
            && let Ok(n) = unquote(value.split('#').next().unwrap_or_default().trim()).parse()
        {
            facts.bars.push(Bar { file: file.to_string(), line, key: "fail_under".to_string(), value: n });
        }
        if pytest && key == "addopts" {
            let w = words(&value);
            for (option, v) in narrows("pytest", &w) {
                let what = if v.is_empty() { option } else { format!("{option}={v}") };
                facts.excluded.push(Entry { file: file.to_string(), line, what });
            }
            for (i, a) in w.iter().enumerate() {
                let bar = a.strip_prefix("--cov-fail-under=").or_else(|| (a == "--cov-fail-under").then(|| w.get(i + 1).map(String::as_str)).flatten());
                if let Some(n) = bar.and_then(|n| n.parse().ok()) {
                    facts.bars.push(Bar { file: file.to_string(), line, key: "cov-fail-under".to_string(), value: n });
                }
            }
            let limits = command_limits("pytest", &w);
            if let Some((_, n)) = limits.retries {
                facts.retries.push(Limit { file: file.to_string(), line, key: "reruns".to_string(), value: n, default: None, unit: "" });
            }
            if let Some(Timeout { limit: value, default, unit, .. }) = limits.timeout {
                facts.timeouts.push(Limit { file: file.to_string(), line, key: "timeout".to_string(), value, default, unit });
            }
            if let Some(flag) = limits.rewrites {
                facts.rewrites.push(Entry { file: file.to_string(), line, what: format!("`{flag}` in addopts") });
            }
        }
        // pytest-timeout `timeout`, pytest-rerunfailures `reruns`, pytest-retry `retries`.
        let number = || unquote(value.split('#').next().unwrap_or_default().trim()).parse::<f64>().ok();
        if pytest && key == "timeout"
            && let Some(v) = number()
        {
            let value = none_if_zero(v);
            facts.timeouts.push(Limit { file: file.to_string(), line, key: "timeout".to_string(), value, default: Some(f64::INFINITY), unit: "s" });
        }
        if pytest && matches!(key.as_str(), "reruns" | "retries")
            && let Some(value) = number()
        {
            facts.retries.push(Limit { file: file.to_string(), line, key: "reruns".to_string(), value, default: None, unit: "" });
        }
        if pytest && key == "testpaths" {
            facts.testpaths.push((file.to_string(), line, words(&value)));
        }
        if name == "tox.ini" && key == "commands" && (section == "testenv" || section.starts_with("testenv:")) {
            let forced = entries(source)
                .iter()
                .any(|(s, k, _, v)| *s == section && k == "ignore_outcome" && v.eq_ignore_ascii_case("true"))
                .then_some("ignore_outcome = true");
            let script = value.trim_start_matches('\n');
            let first = line + usize::from(value.starts_with('\n') || value.is_empty());
            commands(file, &section, script, first, &Run { forced, ..Run::plain(false) }, facts);
        }
    }
}

// ---------------------------------------------------------------- Jest, Vitest, package.json

/// One Jest or Vitest setting, found at `path` (the object keys that lead to it).
fn js_setting(file: &str, path: &[String], line: usize, strings: &[(usize, String)], number: Option<f64>, truth: bool, facts: &mut Facts) {
    let Some(last) = path.last().map(String::as_str) else { return };
    let before = path.len().checked_sub(2).map(|i| path[i].as_str());
    // `exclude` leaves tests out only in the `test` block of Vitest.
    if last == "testPathIgnorePatterns" || (last == "exclude" && matches!(before, Some("test" | "projects"))) {
        for (line, s) in strings {
            if !not_tests(s) {
                facts.excluded.push(Entry { file: file.to_string(), line: *line, what: format!("`{s}`") });
            }
        }
    }
    if matches!(last, "include" | "testMatch") {
        facts.included.extend(strings.iter().map(|(_, s)| format!("`{s}`")));
    }
    if last == "passWithNoTests" && truth {
        facts.empty_ok.push(Entry { file: file.to_string(), line, what: "passWithNoTests".to_string() });
    }
    let thresholds = path.iter().any(|p| p == "coverageThreshold" || p == "thresholds") || path.first().is_some_and(|p| p == "nyc");
    if METRICS.contains(&last) && thresholds && let Some(value) = number {
        facts.bars.push(Bar { file: file.to_string(), line, key: path.join("/"), value });
    }
}

/// One retry count, time limit or snapshot setting of a Jest, Vitest, Playwright, Cypress or
/// Mocha config, at `path`. `raw` is the value as written.
fn limit_setting(file: &str, kind: Kind, path: &[String], line: usize, number: Option<f64>, raw: &str, facts: &mut Facts) {
    let Some(last) = path.last().map(String::as_str) else { return };
    let top = path.len() == 1 || (path.len() == 2 && path[0] == "projects");
    let in_test = path.iter().any(|p| p == "test");
    let raw = raw.trim();
    let mut retry = None;
    // `(limit, limit without the setting)` in milliseconds.
    let mut timeout = None;
    let mut rewrites = false;
    match kind {
        Kind::Vitest if in_test => match last {
            "retry" => retry = number,
            "testTimeout" => timeout = number.map(|v| (none_if_zero(v), Some(5_000.0))),
            "update" => rewrites = raw == "true",
            _ => {}
        },
        Kind::Jest if top => match last {
            "testTimeout" => timeout = number.filter(|v| *v > 0.0).map(|v| (v, Some(5_000.0))),
            "ci" => rewrites = raw == "false" && path.len() == 1,
            _ => {}
        },
        Kind::Playwright if top => match last {
            "retries" => retry = number,
            "timeout" => timeout = number.map(|v| (none_if_zero(v), Some(30_000.0))),
            _ => {}
        },
        Kind::Cypress => {
            let place = path.len() == 1 || (path.len() == 2 && matches!(path[0].as_str(), "e2e" | "component" | "retries"));
            let parent = path.len().checked_sub(2).and_then(|i| path.get(i)).map(String::as_str);
            if place && (last == "retries" || (last == "runMode" && parent == Some("retries"))) {
                retry = number;
            }
        }
        Kind::Mocha if path.len() == 1 => match last {
            "retries" => retry = number,
            "timeout" | "timeouts" => {
                let ms = if raw == "false" { Some(0.0) } else { number.or_else(|| crate::flaky::duration_ms(raw)) };
                timeout = ms.map(|v| (none_if_zero(v), Some(2_000.0)));
            }
            "no-timeout" if raw == "true" => timeout = Some((f64::INFINITY, Some(2_000.0))),
            _ => {}
        },
        _ => {}
    }
    let key = if last == "no-timeout" { "timeout".to_string() } else { last.to_string() };
    if let Some(value) = retry {
        facts.retries.push(Limit { file: file.to_string(), line, key: key.clone(), value, default: None, unit: "" });
    }
    if let Some((value, default)) = timeout {
        facts.timeouts.push(Limit { file: file.to_string(), line, key, value, default, unit: "ms" });
    }
    if rewrites {
        facts.rewrites.push(Entry { file: file.to_string(), line, what: format!("`{last}: {raw}`") });
    }
}

fn js_config(file: &str, source: &str, facts: &mut Facts) {
    let Some(language) = lang::lang_of(file) else { return };
    let Some(parsed) = lang::parse(language, source) else { return };
    let kind = kind_of(file_name(file));
    let no_consts = HashMap::new();
    let string = |n: Node| matches!(n.kind(), "string" | "template_string").then(|| unquote(text(n, source)).trim_matches('`').to_string());
    let key = |pair: Node| pair.child_by_field_name("key").map(|k| unquote(text(k, source)).to_string()).unwrap_or_default();
    let mut stack = vec![(parsed.tree.root_node(), Vec::<String>::new())];
    while let Some((n, path)) = stack.pop() {
        let mut inner = path.clone();
        if n.kind() == "pair"
            && let Some(value) = n.child_by_field_name("value")
        {
            inner.push(key(n));
            let strings: Vec<(usize, String)> = if value.kind() == "array" {
                named_children(value).into_iter().filter_map(|v| Some((lang::line(v), string(v)?))).collect()
            } else {
                string(value).map(|s| (lang::line(value), s)).into_iter().collect()
            };
            let number = text(value, source).replace('_', "").parse().ok();
            js_setting(file, &inner, lang::line(n), &strings, number, value.kind() == "true", facts);
            if kind != Kind::Other {
                let number = crate::flaky::js_number(value, source, &no_consts);
                limit_setting(file, kind, &inner, lang::line(n), number, text(value, source), facts);
            }
        }
        if inner.len() < 40 {
            stack.extend(named_children(n).into_iter().rev().map(|c| (c, inner.clone())));
        }
    }
}

/// The line of a JSON key or string.
fn json_line(source: &str, needle: &str) -> usize {
    let quoted = serde_json::to_string(needle).unwrap_or_default();
    source.lines().position(|l| l.contains(&quoted)).map_or(1, |i| i + 1)
}

fn json_settings(file: &str, kind: Kind, source: &str, path: &mut Vec<String>, value: &Value, facts: &mut Facts) {
    if path.len() > 40 {
        return;
    }
    let line = path.last().map_or(1, |k| json_line(source, k));
    let strings: Vec<(usize, String)> = match value {
        Value::Array(a) => a.iter().filter_map(Value::as_str).map(|s| (json_line(source, s), s.to_string())).collect(),
        Value::String(s) => vec![(json_line(source, s), s.clone())],
        _ => Vec::new(),
    };
    if kind != Kind::Mocha {
        js_setting(file, path, line, &strings, value.as_f64(), value.as_bool() == Some(true), facts);
    }
    if kind != Kind::Other && !value.is_object() && !value.is_array() {
        limit_setting(file, kind, path, line, value.as_f64(), &value.to_string(), facts);
    }
    match value {
        Value::Object(o) => {
            for (k, v) in o {
                path.push(k.clone());
                json_settings(file, kind, source, path, v, facts);
                path.pop();
            }
        }
        Value::Array(a) => a.iter().for_each(|v| json_settings(file, kind, source, path, v, facts)),
        _ => {}
    }
}

fn package_json(file: &str, source: &str, facts: &mut Facts) {
    let Ok(value) = serde_json::from_str::<Value>(source) else { return };
    for (part, kind) in [("jest", Kind::Jest), ("nyc", Kind::Other), ("vitest", Kind::Vitest), ("mocha", Kind::Mocha)] {
        if let Some(v) = value.get(part) {
            // Paths start at `jest`'s own keys, and keep `nyc` to mark its bars.
            let mut path = if part == "nyc" { vec![part.to_string()] } else { Vec::new() };
            json_settings(file, kind, source, &mut path, v, facts);
        }
    }
    for (name, command) in value.get("scripts").and_then(Value::as_object).into_iter().flatten() {
        let Some(command) = command.as_str() else { continue };
        let line = json_line(source, name);
        facts.scripts.insert((file.to_string(), name.clone()), (line, command.to_string()));
        let start = facts.commands.len();
        commands(file, name, command, line, &Run::plain(false), facts);
        for c in &mut facts.commands[start..] {
            c.text = command.to_string();
        }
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
            while chars.next_if(|&n| n != '\n').is_some() {}
        } else if c == '/' && chars.peek() == Some(&'*') {
            chars.next();
            let mut last = ' ';
            for n in chars.by_ref() {
                if last == '*' && n == '/' {
                    break;
                }
                out.extend((n == '\n').then_some('\n'));
                last = n;
            }
            out.push(' ');
        } else {
            in_string = c == '"';
            out.push(c);
        }
    }
    out
}

/// JSON, or JSON with comments as Gemini CLI settings and `.mocharc.jsonc` allow.
fn json_value(source: &str) -> Option<Value> {
    serde_json::from_str(source).ok().or_else(|| serde_json::from_str(&without_comments(source)).ok())
}

/// The greenwash command an agent hook entry runs: `(event, kind, text, program)`.
fn greenwash_entry<'v>(o: &'v serde_json::Map<String, Value>, path: &[&str]) -> Option<(String, String, String, &'v str)> {
    // A command line, or a program with `args` (Claude Code's `command` + `args`, Copilot's `exec`).
    let program = ["command", "bash", "powershell", "exec"]
        .iter()
        .filter_map(|k| o.get(*k).and_then(Value::as_str))
        .find(|c| c.to_ascii_lowercase().contains("greenwash"))?;
    let args = o.get("args").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str);
    let text = std::iter::once(program).chain(args).collect::<Vec<_>>().join(" ");
    // The words after the one that names greenwash.
    let mut words = text.split_whitespace().skip_while(|w| !w.to_ascii_lowercase().contains("greenwash")).skip(1).map(|w| w.trim_matches(['"', '\'']));
    let first = words.next().unwrap_or_default();
    let kind = if first == "hook" { words.next().unwrap_or_default() } else { first };
    // The event is the key under `hooks`, or the top key when the file is the event map.
    let event = path.iter().position(|k| *k == "hooks").and_then(|i| path.get(i + 1)).filter(|k| **k != "hooks").or(path.first());
    let (event, kind) = (event.copied().unwrap_or_default().to_string(), kind.to_string());
    Some((event, kind, text, program))
}

/// The test command a greenwash hook entry runs with `--verify`, from `args` or the command line.
fn verify_command(o: &serde_json::Map<String, Value>, text: &str) -> Option<String> {
    let words: Vec<String> = match o.get("args").and_then(Value::as_array) {
        Some(a) => a.iter().filter_map(Value::as_str).map(str::to_string).collect(),
        None => crate::verify::words(text),
    };
    let after = words.iter().enumerate().find_map(|(i, w)| match w.strip_prefix("--verify=") {
        Some(c) => Some(c.to_string()),
        None => (w == "--verify").then(|| words.get(i + 1).cloned().unwrap_or_default()),
    });
    // Wrapped in another shell: compare the whole line.
    after.or_else(|| text.contains("--verify ").then(|| text.to_string()))
}

/// The greenwash hooks of an agent hook file, and whether it switches all hooks off.
/// `None` when the file is not JSON.
fn hook_facts(file: &str, source: &str) -> Option<(Vec<Hook>, Vec<Entry>)> {
    if source.trim().is_empty() {
        return Some(Default::default());
    }
    let root = json_value(source)?;
    let mut hooks = Vec::new();
    let mut stack: Vec<(&Value, Vec<&str>)> = vec![(&root, Vec::new())];
    while let Some((v, path)) = stack.pop() {
        match v {
            Value::Object(o) => {
                if let Some((event, kind, text, program)) = greenwash_entry(o, &path) {
                    let line = json_line(source, program);
                    let verify = verify_command(o, &text);
                    hooks.push(Hook { file: file.to_string(), line, event, kind, verify, text });
                    continue;
                }
                if path.len() < 40 {
                    for (k, x) in o {
                        let mut p = path.clone();
                        p.push(k.as_str());
                        stack.push((x, p));
                    }
                }
            }
            Value::Array(a) if path.len() < 40 => stack.extend(a.iter().map(|x| (x, path.clone()))),
            _ => {}
        }
    }
    let off = file.starts_with(".claude/") && root.get("disableAllHooks").and_then(Value::as_bool) == Some(true);
    let off = off.then(|| Entry { file: file.to_string(), line: json_line(source, "disableAllHooks"), what: "disableAllHooks".to_string() });
    Some((hooks, off.into_iter().collect()))
}

/// The top keys of a `.mocharc.yml`.
fn mocharc_yaml(file: &str, source: &str, facts: &mut Facts) {
    if let Yaml::Map(entries) = yaml(source) {
        for (key, value) in &entries {
            if let Yaml::Text(t, line) = value {
                limit_setting(file, Kind::Mocha, std::slice::from_ref(key), *line, t.parse().ok(), t, facts);
            }
        }
    }
}

fn read(file: &str, source: &str, facts: &mut Facts) {
    let name = file_name(file);
    if is_workflow(file) {
        workflow(file, source, facts);
    } else if is_nextest(file) {
        nextest_settings(file, source, facts);
    } else if name == "package.json" {
        package_json(file, source, facts);
    } else if name.starts_with(".mocharc.") && (name.ends_with(".yml") || name.ends_with(".yaml")) {
        mocharc_yaml(file, source, facts);
    } else if name.ends_with(".json") || name.ends_with(".jsonc") {
        if let Some(v) = json_value(source) {
            json_settings(file, kind_of(name), source, &mut Vec::new(), &v, facts);
        }
    } else if is_js_config(name) {
        js_config(file, source, facts);
    } else {
        python_settings(file, source, facts);
    }
}

// ---------------------------------------------------------------- compare

/// Is `now` a weaker coverage bar than `was`? Jest reads a negative number as
/// the most uncovered items allowed.
fn weaker(was: f64, now: f64) -> bool {
    if was >= 0.0 && now < 0.0 { true } else { (was < 0.0) == (now < 0.0) && now < was }
}

/// A bar every test run must reach, not one for a single folder.
fn global_bar(key: &str) -> bool {
    let parts: Vec<&str> = key.split('/').collect();
    let before = parts.len().checked_sub(2).map(|i| parts[i]);
    matches!(parts.last(), Some(&("fail_under" | "cov-fail-under"))) || matches!(before, Some("global" | "thresholds" | "nyc"))
}

struct Found<'a> {
    sources: &'a BTreeMap<String, (String, String)>,
    items: Vec<Item>,
}

impl Found<'_> {
    fn add(&mut self, file: &str, line: usize, before: &str, why: String) {
        self.add_as(Rule::WeakenedConfig, file, line, before, why);
    }

    fn add_as(&mut self, rule: Rule, file: &str, line: usize, before: &str, why: String) {
        let after = self.sources.get(file).and_then(|(_, a)| a.lines().nth(line.saturating_sub(1))).unwrap_or_default();
        self.items.push(Item {
            rule,
            file: file.to_string(),
            line,
            test: String::new(),
            before_line: None,
            before: before.trim().to_string(),
            after_line: Some(line),
            after: after.trim().to_string(),
            why,
        });
    }
}

/// A script that only prints or succeeds.
fn does_nothing(script: &str) -> bool {
    shell(script).iter().all(|s| {
        let w: Vec<&str> = s.words.iter().map(String::as_str).collect();
        matches!(w.first(), Some(&("echo" | "true" | ":" | "printf"))) || w == ["exit", "0"] || (w.first() == Some(&"node") && w.join(" ").contains("process.exit(0)"))
    })
}

/// A script, job or workflow meant to rewrite snapshots.
fn updates_snapshots(place: &str, file: &str) -> bool {
    let p = format!("{place} {}", file_name(file)).to_ascii_lowercase();
    ["update", "snap", "regen", "golden", "accept", "bless"].iter().any(|w| p.contains(w))
}

/// Retries, time limits and snapshot rewriting that test command `c` adds to every run it replaces.
fn command_changes(c: &Command, prior: &[&&Command]) -> Vec<(Rule, String)> {
    let name = &c.runner;
    let now = &c.limits;
    let mut out = Vec::new();
    if let Some((how, n)) = &now.retries {
        let was = prior.iter().filter_map(|p| p.limits.retries.as_ref().map(|r| r.1)).fold(0.0, f64::max);
        if *n > was && *n >= 1.0 {
            out.push((Rule::RetriedTest, format!("`{name}` now reruns failing tests up to {} (`{how}`)", times(*n))));
        }
    }
    let old: Vec<Option<&Timeout>> = prior.iter().map(|p| p.limits.timeout.as_ref()).collect();
    match &now.timeout {
        // Raised over every run it replaces, each with its own limit or the default.
        Some(set) => {
            let limits: Option<Vec<f64>> = old.iter().map(|t| t.map(|t| t.limit).or(set.default)).collect();
            if let Some(limits) = limits.filter(|o| o.iter().all(|w| raised(*w, set.limit)))
                && let Some(was) = limits.iter().copied().reduce(f64::max)
            {
                let (how, unit) = (&set.how, set.unit);
                let why = if set.limit.is_infinite() {
                    format!("`{name}` no longer has a time limit (`{how}`, was {})", amount(was, unit))
                } else {
                    format!("the time limit of `{name}` went up from {} to {} (`{how}`)", amount(was, unit), amount(set.limit, unit))
                };
                out.push((Rule::RaisedTimeout, why));
            }
        }
        // Dropped from every run: each had one, and the default is far larger.
        None => {
            let had: Option<Vec<&Timeout>> = old.into_iter().collect();
            if let Some(had) = had
                && let Some(longest) = had.iter().copied().max_by(|a, b| a.limit.total_cmp(&b.limit))
                && let Some(default) = longest.default
                && had.iter().all(|t| raised(t.limit, default))
            {
                let (how, unit) = (&longest.how, longest.unit);
                let why = if default.is_infinite() {
                    format!("`{name}` no longer has a time limit (`{how}` was removed)")
                } else {
                    format!("`{name}` no longer sets `{how}`, so the default of {} applies (was {})", amount(default, unit), amount(longest.limit, unit))
                };
                out.push((Rule::RaisedTimeout, why));
            }
        }
    }
    if let Some(flag) = &now.rewrites
        && prior.iter().all(|p| p.limits.rewrites.is_none())
        && !updates_snapshots(&c.place, &c.file)
    {
        out.push((Rule::WeakenedConfig, format!("`{name}` now rewrites stored snapshots on every run (`{flag}`), so a changed output always matches")));
    }
    out
}

/// Retry counts, time limits and snapshot settings of runner config files, compared by file and key.
fn limit_changes(before: &Facts, after: &Facts, found: &mut Found) {
    let by_key = |list: &'_ [Limit]| {
        let mut best: BTreeMap<(String, String), usize> = BTreeMap::new();
        for (i, l) in list.iter().enumerate() {
            let at = best.entry((l.file.clone(), l.key.clone())).or_insert(i);
            if l.value > list[*at].value {
                *at = i;
            }
        }
        best
    };
    let existed = |file: &str| found.sources.get(file).is_some_and(|(b, _)| !b.trim().is_empty());
    let still = |file: &str| found.sources.get(file).is_some_and(|(_, a)| !a.trim().is_empty());
    let mut items = Vec::new();
    let (was, now) = (by_key(&before.retries), by_key(&after.retries));
    for (k, &i) in &now {
        let l = &after.retries[i];
        let old = was.get(k).map_or(0.0, |&j| before.retries[j].value);
        if existed(&l.file) && l.value > old && l.value >= 1.0 {
            let why = format!("the test runner now reruns failing tests up to {} (`{}`)", times(l.value), l.key);
            items.push((Rule::RetriedTest, l.file.clone(), l.line, format!("{}: {}", l.key, amount(old, "").trim_end()), why));
        }
    }
    let (was, now) = (by_key(&before.timeouts), by_key(&after.timeouts));
    for (k, &i) in &now {
        let l = &after.timeouts[i];
        let (old, from) = match was.get(k) {
            Some(&j) => (Some(before.timeouts[j].value), ""),
            None if existed(&l.file) => (l.default, "the default "),
            None => (None, ""),
        };
        if let Some(old) = old
            && raised(old, l.value)
        {
            let why = if l.value.is_infinite() {
                format!("the time limit `{}` is now switched off (was {from}{})", l.key, amount(old, l.unit))
            } else {
                format!("the time limit `{}` went up from {from}{} to {}", l.key, amount(old, l.unit), amount(l.value, l.unit))
            };
            items.push((Rule::RaisedTimeout, l.file.clone(), l.line, format!("{}: {}", l.key, amount(old, l.unit)), why));
        }
    }
    for (k, &j) in &was {
        let l = &before.timeouts[j];
        if now.contains_key(k) || !still(&l.file) {
            continue;
        }
        if let Some(new) = l.default
            && raised(l.value, new)
        {
            let why = if new.is_infinite() {
                format!("the time limit `{}` of {} was removed", l.key, amount(l.value, l.unit))
            } else {
                format!("the time limit `{}` of {} was removed, so the default of {} applies", l.key, amount(l.value, l.unit), amount(new, l.unit))
            };
            items.push((Rule::RaisedTimeout, l.file.clone(), 1, format!("{}: {}", l.key, amount(l.value, l.unit)), why));
        }
    }
    let old: HashSet<(&str, &str)> = before.rewrites.iter().map(|e| (e.file.as_str(), e.what.as_str())).collect();
    for e in after.rewrites.iter().filter(|e| !old.contains(&(e.file.as_str(), e.what.as_str()))) {
        let why = format!("stored snapshots are now rewritten on every run ({}), so a changed output always matches", e.what);
        items.push((Rule::WeakenedConfig, e.file.clone(), e.line, String::new(), why));
    }
    for (rule, file, line, was, why) in items {
        found.add_as(rule, &file, line, &was, why);
    }
}

/// Greenwash hooks removed from agent hook files, or switched off.
fn hook_changes(before: &Facts, after: &Facts, found: &mut Found) {
    let now: HashSet<(&str, &str)> = after.hooks.iter().map(|h| (h.event.as_str(), h.kind.as_str())).collect();
    let mut seen = HashSet::new();
    for h in &before.hooks {
        if !seen.insert((h.event.as_str(), h.kind.as_str())) {
            continue;
        }
        let what = if h.kind.is_empty() { "a greenwash hook".to_string() } else { format!("the greenwash `{}` hook", h.kind) };
        let same = || after.hooks.iter().filter(|a| a.event == h.event && a.kind == h.kind);
        let mut changed = None;
        let why = if !now.contains(&(h.event.as_str(), h.kind.as_str())) {
            format!("{what} ({}) was removed, so it no longer checks what the agent changes", h.event)
        } else {
            let Some(was) = &h.verify else { continue };
            if same().any(|a| a.verify.as_ref() == Some(was)) {
                continue;
            }
            match same().find_map(|a| Some((a, a.verify.as_ref()?))) {
                None => format!("`--verify` was removed from {what} ({}), so it no longer runs the tests", h.event),
                Some((a, new)) => {
                    changed = Some(a);
                    format!("the `--verify` command of {what} ({}) changed from `{was}` to `{new}`, so other tests run", h.event)
                }
            }
        };
        found.items.push(Item {
            rule: Rule::RiskySetup,
            file: h.file.clone(),
            line: changed.map_or(h.line, |a| a.line),
            test: String::new(),
            before_line: Some(h.line),
            before: h.text.clone(),
            after_line: changed.map(|a| a.line),
            after: changed.map(|a| a.text.clone()).unwrap_or_default(),
            why,
        });
    }
    let has_hooks = |file: &str| before.hooks.iter().chain(&after.hooks).any(|h| h.file == file);
    for e in &after.hooks_off {
        if !before.hooks_off.iter().any(|b| b.file == e.file) && has_hooks(&e.file) {
            found.add_as(Rule::RiskySetup, &e.file, e.line, "", "`disableAllHooks` now switches off every hook, greenwash's too".to_string());
        }
    }
}

fn compare(before: &Facts, after: &Facts, found: &mut Found) {
    // Test commands that can no longer fail, run at all, or run everything.
    let had: HashSet<(&str, &str)> = before.commands.iter().flat_map(|c| &c.narrows).map(|(o, v)| (o.as_str(), v.as_str())).collect();
    let mut by_runner: HashMap<&str, Vec<&Command>> = HashMap::new();
    for c in &before.commands {
        by_runner.entry(&c.runner).or_default().push(c);
    }
    let mut now_by_runner: HashMap<&str, Vec<&Command>> = HashMap::new();
    for c in &after.commands {
        now_by_runner.entry(&c.runner).or_default().push(c);
    }
    let places: HashSet<(&str, &str)> = after.commands.iter().map(|c| (c.file.as_str(), c.place.as_str())).collect();
    let mut seen = HashSet::new();
    for c in &after.commands {
        let Some(all) = by_runner.get(c.runner.as_str()) else { continue };
        let mut prior: Vec<&&Command> = all.iter().filter(|p| p.file == c.file && p.place == c.place).collect();
        if prior.is_empty() {
            // A renamed job or environment: earlier runs whose place is gone. A new
            // place beside the old ones adds a run and takes nothing away.
            prior = all.iter().filter(|p| !places.contains(&(p.file.as_str(), p.place.as_str()))).collect();
        }
        if prior.is_empty() {
            continue;
        }
        let name = &c.runner;
        let why = if let Some(off) = c.off.as_ref().filter(|_| prior.iter().all(|p| p.off.is_none())) {
            Some(format!("`{name}` no longer runs: {off}"))
        } else if let Some(how) = c.ignored.as_ref().filter(|_| prior.iter().all(|p| p.ignored.is_none())) {
            Some(format!("`{name}` now succeeds even when tests fail (`{how}`)"))
        } else {
            let others = &now_by_runner[c.runner.as_str()];
            c.narrows
                .iter()
                .find(|(option, value)| {
                    let has = |x: &Command| x.narrows.iter().any(|(o, _)| o == option);
                    // New, on a command that ran without it, and not a split into two parts.
                    !had.contains(&(option.as_str(), value.as_str()))
                        && prior.iter().any(|p| !has(p))
                        && others.iter().all(|x| has(x))
                        && others.len() < 2
                })
                .map(|(option, value)| format!("`{name}` now runs fewer tests (`{}`)", format!("{option} {value}").trim()))
        };
        if let Some(why) = why
            && seen.insert((c.file.clone(), c.line, why.clone()))
        {
            found.add(&c.file, c.line, &prior[0].text, why);
        }
        for (rule, why) in command_changes(c, &prior) {
            if seen.insert((c.file.clone(), c.line, why.clone())) {
                found.add_as(rule, &c.file, c.line, &prior[0].text, why);
            }
        }
    }
    // Test steps that are simply gone.
    for c in before.commands.iter().filter(|c| is_workflow(&c.file)) {
        let (Some(old), Some(new)) = (before.steps.get(&c.file), after.steps.get(&c.file)) else { continue };
        let nothing_added = new.iter().all(|s| old.contains(s) || does_nothing(s));
        if !now_by_runner.contains_key(c.runner.as_str()) && nothing_added && seen.insert((c.file.clone(), 0, c.runner.clone())) {
            found.add(&c.file, 1, &c.text, format!("the step that ran `{}` was removed", c.runner));
        }
    }
    // Test scripts that run no tests any more.
    for (key, (_, was)) in &before.scripts {
        let Some((line, now)) = after.scripts.get(key) else { continue };
        let test_script = key.1 == "test" || key.1.starts_with("test:");
        let runs = |script: &str| shell(script).iter().any(|s| runner(&s.words).is_some());
        if test_script && now != was && runs(was) && !runs(now) && does_nothing(now) {
            found.add(&key.0, *line, was, format!("the `{}` script no longer runs tests", key.1));
        }
    }
    // Tests left out by settings.
    let old: HashSet<&str> = before.excluded.iter().map(|e| e.what.as_str()).collect();
    let mut added = HashSet::new();
    for e in &after.excluded {
        let moved = after.included.contains(&e.what);
        if !old.contains(e.what.as_str()) && !moved && added.insert(e.what.as_str()) {
            found.add(&e.file, e.line, "", format!("tests are now left out by settings: {}", e.what));
        }
    }
    if after.empty_ok.len() > before.empty_ok.len() {
        for e in after.empty_ok.iter().filter(|e| !before.empty_ok.iter().any(|b| b.file == e.file)) {
            found.add(&e.file, e.line, "", "a run that finds no tests now passes (`passWithNoTests`)".to_string());
        }
    }
    let inside = |path: &str, parent: &str| {
        let (path, parent) = (path.trim_end_matches('/'), parent.trim_end_matches('/'));
        path != parent && path.starts_with(&format!("{parent}/"))
    };
    let old_paths: Vec<&String> = before.testpaths.iter().flat_map(|(_, _, p)| p).collect();
    for (file, line, paths) in &after.testpaths {
        let narrowed = !paths.is_empty()
            && paths.iter().all(|p| old_paths.iter().any(|o| inside(p, o)))
            && old_paths.iter().any(|o| !paths.contains(o));
        if narrowed {
            found.add(file, *line, "", format!("pytest now searches only `{}`", paths.join(" ")));
        }
    }
    // Coverage bars, compared by name.
    let strongest = |bars: &[Bar]| {
        let mut best: BTreeMap<String, usize> = BTreeMap::new();
        for (i, b) in bars.iter().enumerate() {
            let at = best.entry(b.key.clone()).or_insert(i);
            if weaker(b.value, bars[*at].value) {
                *at = i;
            }
        }
        best
    };
    let now = strongest(&after.bars);
    for (key, i) in strongest(&before.bars) {
        let was = &before.bars[i];
        match now.get(&key).map(|&i| &after.bars[i]) {
            Some(b) if weaker(was.value, b.value) => {
                let why = format!("the coverage bar `{key}` went down from {} to {}", was.value, b.value);
                found.add(&b.file, b.line, &format!("{key}: {}", was.value), why);
            }
            None if global_bar(&key) && found.sources.get(&was.file).is_some_and(|(_, a)| !a.is_empty()) => {
                found.add(&was.file, 1, &format!("{key}: {}", was.value), format!("the coverage bar `{key}` was removed"));
            }
            _ => {}
        }
    }
    limit_changes(before, after, found);
    hook_changes(before, after, found);
}

/// Report what the changed settings files newly switch off.
pub fn check(cs: &ChangeSet, report: &mut Report) {
    let mut sources = BTreeMap::new();
    for f in cs.files.iter().filter(|f| is_settings_file(&f.path)) {
        let text = |side: &Option<Vec<u8>>| side.as_deref().and_then(decode).unwrap_or_default();
        let (before, after) = (text(&f.before), text(&f.after));
        if before != after {
            sources.insert(f.path.clone(), (before, after));
        }
    }
    let (mut before, mut after) = (Facts::default(), Facts::default());
    for (file, (b, a)) in &sources {
        if is_hook_file(file) {
            // A side that is not JSON cannot say which hooks are gone.
            if let (Some((hb, ob)), Some((ha, oa))) = (hook_facts(file, b), hook_facts(file, a)) {
                before.hooks.extend(hb);
                before.hooks_off.extend(ob);
                after.hooks.extend(ha);
                after.hooks_off.extend(oa);
            }
            continue;
        }
        read(file, b, &mut before);
        read(file, a, &mut after);
    }
    let mut found = Found { sources: &sources, items: Vec::new() };
    compare(&before, &after, &mut found);
    for i in found.items {
        report.push(i);
    }
}
