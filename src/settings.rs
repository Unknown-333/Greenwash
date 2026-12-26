//! Settings that switch tests off without touching a test: a test command that
//! can no longer fail or now runs fewer tests, a CI test step switched off,
//! tests left out by runner settings, and a lower coverage bar. Only what the
//! change adds is reported. Files are read for what they mean (commands, keys,
//! list entries), so reformatting or moving a setting is not a change.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde_json::Value;
use tree_sitter::Node;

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
    ["jest.config.", "vitest.config.", "vite.config.", "vitest.workspace."].iter().any(|p| name.starts_with(p))
}

/// Does this check read `path`?
pub fn is_settings_file(path: &str) -> bool {
    let name = file_name(path);
    NAMES.contains(&name) || is_js_config(name) || is_workflow(path)
}

/// An ignored path with no tests to lose: packages, build output, fixtures,
/// coverage reports and hidden folders such as `.next/`.
fn not_tests(pattern: &str) -> bool {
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

/// Read the test commands of a script. `line` is the file line of its first line.
#[allow(clippy::too_many_arguments)]
fn commands(file: &str, place: &str, script: &str, line: usize, errexit: bool, off: Option<&str>, forced: Option<&str>, facts: &mut Facts) {
    let segments = shell(script);
    for (i, s) in segments.iter().enumerate() {
        // tox: a leading `-` ignores the exit code.
        let dash = s.words.first().is_some_and(|w| w == "-");
        let words = if dash { &s.words[1..] } else { &s.words[..] };
        let Some((runner, args)) = runner(words) else { continue };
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

fn workflow(file: &str, source: &str, facts: &mut Facts) {
    let root = yaml(source);
    let steps = facts.steps.entry(file.to_string()).or_default();
    let mut scripts = Vec::new();
    if let Some(Yaml::Map(jobs)) = root.get("jobs") {
        for (job, body) in jobs {
            let Some(Yaml::List(list)) = body.get("steps") else { continue };
            for step in list {
                if let Some(used) = step.get("uses").and_then(Yaml::text) {
                    steps.insert(format!("uses {used}"));
                }
                let Some(Yaml::Text(run, line)) = step.get("run") else { continue };
                steps.insert(run.split_whitespace().collect::<Vec<_>>().join(" "));
                let off = (says(body.get("if"), "false") || says(step.get("if"), "false")).then_some("`if: false`");
                let ignores = |n: &Yaml| says(n.get("continue-on-error"), "true");
                let forced = (ignores(body) || ignores(step)).then_some("continue-on-error: true");
                scripts.push((job, run, *line, off, forced));
            }
        }
    }
    for (job, run, line, off, forced) in scripts {
        commands(file, job, run, line, true, off, forced, facts);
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
            commands(file, &section, script, first, false, None, forced, facts);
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

fn js_config(file: &str, source: &str, facts: &mut Facts) {
    let Some(language) = lang::lang_of(file) else { return };
    let Some(parsed) = lang::parse(language, source) else { return };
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

fn json_settings(file: &str, source: &str, path: &mut Vec<String>, value: &Value, facts: &mut Facts) {
    if path.len() > 40 {
        return;
    }
    let line = path.last().map_or(1, |k| json_line(source, k));
    let strings: Vec<(usize, String)> = match value {
        Value::Array(a) => a.iter().filter_map(Value::as_str).map(|s| (json_line(source, s), s.to_string())).collect(),
        Value::String(s) => vec![(json_line(source, s), s.clone())],
        _ => Vec::new(),
    };
    js_setting(file, path, line, &strings, value.as_f64(), value.as_bool() == Some(true), facts);
    match value {
        Value::Object(o) => {
            for (k, v) in o {
                path.push(k.clone());
                json_settings(file, source, path, v, facts);
                path.pop();
            }
        }
        Value::Array(a) => a.iter().for_each(|v| json_settings(file, source, path, v, facts)),
        _ => {}
    }
}

fn package_json(file: &str, source: &str, facts: &mut Facts) {
    let Ok(value) = serde_json::from_str::<Value>(source) else { return };
    for part in ["jest", "nyc", "vitest"] {
        if let Some(v) = value.get(part) {
            // Paths start at `jest`'s own keys, and keep `nyc` to mark its bars.
            let mut path = if part == "nyc" { vec![part.to_string()] } else { Vec::new() };
            json_settings(file, source, &mut path, v, facts);
        }
    }
    for (name, command) in value.get("scripts").and_then(Value::as_object).into_iter().flatten() {
        let Some(command) = command.as_str() else { continue };
        let line = json_line(source, name);
        facts.scripts.insert((file.to_string(), name.clone()), (line, command.to_string()));
        let start = facts.commands.len();
        commands(file, name, command, line, false, None, None, facts);
        for c in &mut facts.commands[start..] {
            c.text = command.to_string();
        }
    }
}

fn read(file: &str, source: &str, facts: &mut Facts) {
    let name = file_name(file);
    if is_workflow(file) {
        workflow(file, source, facts);
    } else if name == "package.json" {
        package_json(file, source, facts);
    } else if name.ends_with(".json") {
        if let Ok(v) = serde_json::from_str::<Value>(source) {
            json_settings(file, source, &mut Vec::new(), &v, facts);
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
        let after = self.sources.get(file).and_then(|(_, a)| a.lines().nth(line.saturating_sub(1))).unwrap_or_default();
        self.items.push(Item {
            rule: Rule::WeakenedConfig,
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
        read(file, b, &mut before);
        read(file, a, &mut after);
    }
    let mut found = Found { sources: &sources, items: Vec::new() };
    compare(&before, &after, &mut found);
    for i in found.items {
        report.push(i);
    }
}
