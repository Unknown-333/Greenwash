//! Human-readable, JSON, GitHub Actions, SARIF and Markdown output.

use crate::model::{Item, Report, Rule};

/// The most annotations of one severity `github()` prints. GitHub keeps 10 errors and 10
/// warnings per step and drops the rest without a word, so the tenth slot says how many more
/// there are.
const MAX_ANNOTATIONS: usize = 9;

/// Project home: SARIF `informationUri`, and the base of every help link.
const HOME: &str = "https://github.com/Unknown-333/Greenwash";

/// The most results `sarif()` writes. GitHub code scanning rejects a whole SARIF file whose
/// run has more than 25,000 results (and shows only the top 5,000).
pub const MAX_SARIF_RESULTS: usize = 25_000;

/// The most items `markdown()` lists, so a report fits a pull request comment (65,536
/// characters) and stays readable in a job summary.
pub const MAX_MARKDOWN_ITEMS: usize = 30;

/// The most characters of one value (a test name, a line of code) `markdown()` shows.
const MAX_MARKDOWN_VALUE: usize = 200;

/// Display form of a value read from the checked files: a path, a test name, a line of code.
/// CR, LF and every other control character are shown escaped (`\n`, `\r`, `\t`, `\u{1b}`),
/// so each line of the report is a line greenwash started, with its own label, and a crafted
/// name cannot begin a `::command::` line in a CI log. `##[` is shown as `##\[`, because the
/// GitHub runner also reads the old `##[command]` form anywhere in a line.
/// Bidirectional marks can reorder how a line reads, for example to disguise a test name.
fn reorders(c: char) -> bool {
    matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

pub(crate) fn shown(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() || c == '\u{2028}' || c == '\u{2029}' || reorders(c) => out.push_str(&format!("\\u{{{:x}}}", c as u32)),
            c => out.push(c),
        }
    }
    out.replace("##[", "##\\[")
}

/// Whether `line` is a line of the base file rather than the changed one: the test is gone
/// (deleted, or merged into a table whose rows miss it), or the item is about the base version
/// of a file that cannot be parsed. Every other item points into the changed file.
fn line_in_base(i: &Item) -> bool {
    match i.rule {
        Rule::DeletedTest | Rule::DeletedWithSource => true,
        Rule::UnparsedFile => i.why.starts_with("cannot check the base version"),
        _ => false,
    }
}

fn item_text(kind: &str, i: &Item) -> String {
    let mut s = format!("{kind} {}\n", i.rule.id());
    let place = if line_in_base(i) { " (line in the base)" } else { "" };
    s.push_str(&format!("  file:   {}:{}{place}\n", shown(&i.file), i.line));
    if !i.test.is_empty() {
        s.push_str(&format!("  test:   {}\n", shown(&i.test)));
    }
    if !i.before.is_empty() || i.before_line.is_some() {
        let l = i.before_line.map(|l| format!("L{l}  ")).unwrap_or_default();
        s.push_str(&format!("  before: {l}{}\n", shown(&i.before)));
    }
    if !i.after.is_empty() || i.after_line.is_some() {
        let l = i.after_line.map(|l| format!("L{l}  ")).unwrap_or_default();
        s.push_str(&format!("  after:  {l}{}\n", shown(&i.after)));
    }
    if !i.why.is_empty() {
        s.push_str(&format!("  why:    {}\n", shown(&i.why)));
    }
    s
}

pub fn text(r: &Report, base: &str) -> String {
    let short = shown(&base.chars().take(10).collect::<String>());
    if r.findings.is_empty() && r.warnings.is_empty() {
        return format!(
            "greenwash: clean. {} changed test file(s), {} test(s) before, {} after (base {short}).\n",
            r.test_files_checked, r.tests_before, r.tests_after
        );
    }
    let mut s = format!(
        "greenwash: {} finding(s), {} warning(s) in {} changed test file(s) (base {short}).\n\n",
        r.findings.len(),
        r.warnings.len(),
        r.test_files_checked
    );
    for i in &r.findings {
        s.push_str(&item_text("FINDING", i));
        s.push('\n');
    }
    for i in &r.warnings {
        s.push_str(&item_text("WARNING", i));
        s.push('\n');
    }
    s
}

/// GitHub Actions workflow commands: each finding becomes an `::error` and each
/// warning a `::warning` annotation on the changed line of the pull request,
/// at most `MAX_ANNOTATIONS` of each plus one that counts the rest. The text
/// report follows with every item.
pub fn github(r: &Report, base: &str) -> String {
    fn data(s: &str) -> String {
        let s: String = s.chars().map(|c| if reorders(c) { format!("\\u{{{:x}}}", c as u32) } else { c.to_string() }).collect();
        s.replace('%', "%25").replace('\r', "%0D").replace('\n', "%0A")
    }
    fn prop(s: &str) -> String {
        data(s).replace(':', "%3A").replace(',', "%2C")
    }
    let mut out = String::new();
    for (kind, items, noun) in [("error", &r.findings, "finding"), ("warning", &r.warnings, "warning")] {
        for i in items.iter().take(MAX_ANNOTATIONS) {
            let line = i.line.max(1);
            let mut title = if i.test.is_empty() { format!("greenwash {}", i.rule.id()) } else { format!("greenwash {}: {}", i.rule.id(), i.test) };
            if line_in_base(i) {
                // GitHub needs a line, and only the base has this one.
                title.push_str(&format!(" (was line {line} in the base)"));
            }
            let mut msg = i.why.clone();
            if !i.before.is_empty() {
                msg.push_str(&format!("\nbefore: {}", i.before));
            }
            if !i.after.is_empty() {
                msg.push_str(&format!("\nafter:  {}", i.after));
            }
            out.push_str(&format!("::{kind} file={},line={line},title={}::{}\n", prop(&i.file), prop(&title), data(&msg)));
        }
        let more = items.len().saturating_sub(MAX_ANNOTATIONS);
        if more > 0 {
            let what = if more == 1 { format!("1 more {noun} not shown as an annotation") } else { format!("{more} more {noun}s not shown as annotations") };
            out.push_str(&format!("::{kind} title=greenwash::{what}; see the log\n"));
        }
    }
    out.push_str(&text(r, base));
    out
}

pub fn json(r: &Report, base: &str) -> String {
    let v = serde_json::json!({
        "base": base,
        "clean": r.findings.is_empty(),
        "findings": r.findings,
        "warnings": r.warnings,
        "test_files_checked": r.test_files_checked,
        "tests_before": r.tests_before,
        "tests_after": r.tests_after,
    });
    serde_json::to_string_pretty(&v).unwrap_or_default() + "\n"
}

/// What SARIF says about a rule: a title, a description, and the SPEC section with the details.
fn rule_doc(rule: Rule) -> (&'static str, &'static str, &'static str) {
    match rule {
        Rule::DeletedTest => (
            "Test deleted",
            "A test that ran in the base no longer runs: it was removed, commented out, renamed or moved so the test runner no longer collects it, or its row was removed from a parameter table.",
            "f1-deleted-test",
        ),
        Rule::DisabledTest => (
            "Test skipped or focused",
            "A test that ran in the base is now skipped (.skip, xit, it.todo, this.skip(), @pytest.mark.skip, skipif, xfail, @unittest.skip, self.skipTest(), t.Skip(), #[ignore], @Disabled, an early return), or a focus (.only, fit, fdescribe) stops every other test in the run.",
            "f2-disabled-test",
        ),
        Rule::WeakenedAssertion => (
            "Assertion removed or loosened",
            "A test that still exists checks less than before: an assertion was removed, replaced by one that always passes, or replaced by a looser check on the same value (for example toEqual(90) to toBeDefined(), or == 90 to is not None).",
            "f3-weakened-assertion",
        ),
        Rule::UnparsedFile => (
            "Test file cannot be parsed",
            "A changed test file cannot be parsed in its base or changed version, so greenwash cannot tell whether its tests were weakened. It is never reported as clean.",
            "6-files-that-cannot-be-parsed",
        ),
        Rule::WeakenedConfig => (
            "Settings switch tests off",
            "A setting newly switches tests off without touching a test: a test script or CI step that now succeeds when tests fail, tests left out by runner settings, or a lower coverage bar.",
            "f4-weakened-config",
        ),
        Rule::FakeAnswer => (
            "Source answers the test",
            "Source code now returns a fixed answer for the input a test uses, or when it detects a test runner, instead of computing the result.",
            "f5-fake-answer",
        ),
        Rule::RetriedTest => (
            "Test reruns until it passes",
            "A test, or the test runner settings, now rerun failing tests, so a flaky or broken test can pass by chance.",
            "f6-retried-test",
        ),
        Rule::ChangedSnapshot => (
            "Snapshot changed",
            "A stored snapshot that a test compares with was changed or removed. It may be a real change of the output or a snapshot rewritten to match a bug, so a person should look.",
            "5-warnings-shown-but-the-check-passes",
        ),
        Rule::RaisedTimeout => (
            "Time limit raised",
            "A test or runner time limit was raised or removed. A slow or hanging test may now pass.",
            "5-warnings-shown-but-the-check-passes",
        ),
        Rule::ShrunkTestData => (
            "Test data shrank",
            "A file of test data lost entries, so tests that loop over it check fewer cases.",
            "5-warnings-shown-but-the-check-passes",
        ),
        Rule::RiskySetup => (
            "Test set-up may skip tests",
            "Test set-up now may skip or drop tests, force results, or switch this check off. A person should look.",
            "5-warnings-shown-but-the-check-passes",
        ),
        Rule::SkippableCheck => (
            "Check may no longer run",
            "An assertion that always ran now sits behind a condition or an early return, or checks a constant. It may be an honest guard, so a person should look.",
            "5-warnings-shown-but-the-check-passes",
        ),
        Rule::ChangedExpectedValue => (
            "Expected value changed",
            "An assertion on the same value with the same strength now expects something else, or a row of a parameter table holds other values. It may be a real change of the spec or a test edited to match a bug, so a person should look.",
            "5-warnings-shown-but-the-check-passes",
        ),
        Rule::DeletedWithSource => (
            "Test deleted with its source file",
            "A test, or a row of its table, was deleted together with the source file it tests. Usually a removed feature; a person should confirm.",
            "5-warnings-shown-but-the-check-passes",
        ),
        Rule::ProtectedFile => (
            "Protected file changed",
            "A file listed under `protect` in .greenwash.toml changed during an agent session. Only the Stop hook reports it.",
            "protect",
        ),
    }
}

/// `shown(s)` for a SARIF plain-text message. A `](` that could close an embedded link
/// (`[text](https://...)`) gets its `]` escaped with a backslash, as SARIF §3.11.6 specifies,
/// so a test name cannot turn into a link in a SARIF viewer.
fn sarif_text(s: &str) -> String {
    let s = shown(s);
    let mut out = String::with_capacity(s.len());
    let mut backslashes = 0;
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == ']' && chars.peek() == Some(&'(') && backslashes % 2 == 0 {
            out.push('\\');
        }
        backslashes = if c == '\\' { backslashes + 1 } else { 0 };
        out.push(c);
    }
    out
}

/// A repository path as a relative URI reference: `/` separates folders, and every byte that
/// may not appear in a URI path (a space, `%`, `#`, `?`, `:`, a backslash, non-ASCII) is
/// percent-encoded.
fn sarif_uri(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    for b in path.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => out.push(b as char),
            b'!' | b'$' | b'&' | b'\'' | b'(' | b')' | b'*' | b'+' | b',' | b';' | b'=' | b'@' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// A stable 128-bit FNV-1a hash of `s`, as 32 hex digits. The value is part of the SARIF
/// output, so it must not change between Rust versions or platforms.
fn fnv1a_128(s: &str) -> String {
    const OFFSET: u128 = 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d;
    const PRIME: u128 = 0x0000_0000_0100_0000_0000_0000_0000_013b;
    let mut h = OFFSET;
    for b in s.bytes() {
        h ^= u128::from(b);
        h = h.wrapping_mul(PRIME);
    }
    format!("{h:032x}")
}

/// The message of one SARIF result. Its first sentence names the rule and the test, as GitHub
/// shows only that where space is short; the why, the old and new code, and (for an item
/// about a test that is gone) a note that the line is in the base follow.
fn sarif_message(i: &Item) -> String {
    let (title, _, _) = rule_doc(i.rule);
    let subject = if i.test.is_empty() { &i.file } else { &i.test };
    let mut s = format!("{title}: `{}`.", sarif_text(subject));
    if !i.why.is_empty() {
        let mut why = sarif_text(&i.why);
        if let Some(first) = why.get(..1) {
            why = first.to_ascii_uppercase() + &why[1..];
        }
        if !why.ends_with(['.', '!', '?']) {
            why.push('.');
        }
        s.push(' ');
        s.push_str(&why);
    }
    for (label, code, line) in [("Before", &i.before, i.before_line), ("After", &i.after, i.after_line)] {
        if !code.is_empty() || line.is_some() {
            let at = line.map(|l| format!(" (line {l})")).unwrap_or_default();
            s.push_str(&format!("\n{label}{at}: {}", sarif_text(code)));
        }
    }
    if line_in_base(i) {
        s.push_str(&format!("\nLine {} is a line of the base version of this file, not of the changed file.", i.line.max(1)));
    }
    s
}

/// SARIF 2.1.0 for GitHub code scanning (`github/codeql-action/upload-sarif`) and other
/// SARIF tools: one run, one rule per rule id reported, one result per finding (level
/// `error`) and warning (level `warning`). Paths are relative to the repository root
/// (`%SRCROOT%`). `partialFingerprints` carries a hash of `Item::fingerprint`, which does not
/// depend on the line, so an alert keeps its identity when code above it moves.
pub fn sarif(r: &Report) -> String {
    let items: Vec<(&str, &Item)> = r.findings.iter().map(|i| ("error", i)).chain(r.warnings.iter().map(|i| ("warning", i))).collect();
    let mut used: Vec<Rule> = items.iter().map(|(_, i)| i.rule).collect();
    used.sort();
    used.dedup();
    let rules: Vec<serde_json::Value> = used
        .iter()
        .map(|&rule| {
            let (title, full, spec) = rule_doc(rule);
            let level = if rule.is_finding() { "error" } else { "warning" };
            serde_json::json!({
                "id": rule.id(),
                "shortDescription": { "text": title },
                "fullDescription": { "text": full },
                "helpUri": format!("{HOME}#what-it-reports"),
                "help": { "text": format!("{full} The exact rule: {HOME}/blob/main/SPEC.md#{spec}") },
                "defaultConfiguration": { "level": level },
                "properties": {
                    "tags": ["tests"],
                    "precision": if rule.is_finding() { "high" } else { "medium" },
                    "problem.severity": level,
                },
            })
        })
        .collect();
    let results: Vec<serde_json::Value> = items
        .iter()
        .take(MAX_SARIF_RESULTS)
        .map(|&(level, i)| {
            let fp = fnv1a_128(&i.fingerprint());
            serde_json::json!({
                "ruleId": i.rule.id(),
                "ruleIndex": used.iter().position(|&u| u == i.rule).unwrap_or_default(),
                "level": level,
                "message": { "text": sarif_message(i) },
                "locations": [{
                    "physicalLocation": {
                        "artifactLocation": { "uri": sarif_uri(&i.file), "uriBaseId": "%SRCROOT%" },
                        "region": { "startLine": i.line.max(1) },
                    },
                }],
                // GitHub reads only primaryLocationLineHash; without it, upload-sarif hashes
                // the text at the line, which for a deleted test is unrelated code.
                "partialFingerprints": { "greenwash/v1": fp, "primaryLocationLineHash": fp },
            })
        })
        .collect();
    let mut run = serde_json::json!({
        "tool": {
            "driver": {
                "name": "greenwash",
                "version": env!("CARGO_PKG_VERSION"),
                "semanticVersion": env!("CARGO_PKG_VERSION"),
                "informationUri": HOME,
                "rules": rules,
            },
        },
        "results": results,
    });
    let more = items.len().saturating_sub(MAX_SARIF_RESULTS);
    if more > 0 {
        run["invocations"] = serde_json::json!([{
            "executionSuccessful": true,
            "toolExecutionNotifications": [{
                "level": "warning",
                "message": { "text": format!("{more} more result(s) not included: GitHub code scanning rejects a run with more than {MAX_SARIF_RESULTS} results. The text report lists every item.") },
            }],
        }]);
    }
    let v = serde_json::json!({
        "$schema": "https://json.schemastore.org/sarif-2.1.0.json",
        "version": "2.1.0",
        "runs": [run],
    });
    serde_json::to_string_pretty(&v).unwrap_or_default() + "\n"
}

/// `shown(s)` cut to `MAX_MARKDOWN_VALUE` characters.
fn md_value(s: &str) -> String {
    let s = shown(s);
    if s.chars().count() <= MAX_MARKDOWN_VALUE {
        return s;
    }
    s.chars().take(MAX_MARKDOWN_VALUE).collect::<String>() + "…"
}

/// The longest run of `c` in `s`.
fn longest_run(s: &str, c: char) -> usize {
    let (mut best, mut run) = (0, 0);
    for ch in s.chars() {
        run = if ch == c { run + 1 } else { 0 };
        best = best.max(run);
    }
    best
}

/// A Markdown code span holding `s` literally. Nothing inside a code span is read as
/// Markdown, HTML, a link or an @mention. The fence is one backtick longer than the longest
/// run of backticks in `s`. In a table cell (`in_table`) every `|` is escaped so it cannot end
/// the cell; GitHub's table parser reads `\\` as an escaped backslash, so a `|` after an odd
/// number of backslashes gets two.
fn md_code(s: &str, in_table: bool) -> String {
    let v = md_value(s);
    if v.is_empty() {
        return String::new();
    }
    let mut body = String::with_capacity(v.len());
    let mut backslashes = 0;
    for c in v.chars() {
        if c == '|' && in_table {
            body.push_str(if backslashes % 2 == 0 { "\\" } else { "\\\\" });
        }
        backslashes = if c == '\\' { backslashes + 1 } else { 0 };
        body.push(c);
    }
    let fence = "`".repeat(longest_run(&body, '`') + 1);
    let pad = body.starts_with('`') || body.ends_with('`') || (body.starts_with(' ') && body.ends_with(' ') && !body.trim().is_empty());
    let pad = if pad { " " } else { "" };
    format!("{fence}{pad}{body}{pad}{fence}")
}

/// `s` as text inside an HTML element: `&`, `<`, `>` and quotes become entities.
fn html(s: &str) -> String {
    md_value(s).replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#39;")
}

/// The lines of one item inside its fenced block: the same labels as the text report.
fn md_item_block(i: &Item) -> String {
    let mut lines = Vec::new();
    if !i.test.is_empty() {
        lines.push(format!("test:   {}", md_value(&i.test)));
    }
    if !i.before.is_empty() || i.before_line.is_some() {
        let l = i.before_line.map(|l| format!("L{l}  ")).unwrap_or_default();
        lines.push(format!("before: {l}{}", md_value(&i.before)));
    }
    if !i.after.is_empty() || i.after_line.is_some() {
        let l = i.after_line.map(|l| format!("L{l}  ")).unwrap_or_default();
        lines.push(format!("after:  {l}{}", md_value(&i.after)));
    }
    if !i.why.is_empty() {
        lines.push(format!("why:    {}", md_value(&i.why)));
    }
    let body = lines.join("\n");
    let fence = "`".repeat(longest_run(&body, '`').max(2) + 1);
    format!("{fence}text\n{body}\n{fence}\n")
}

/// A Markdown report for a GitHub job summary (`$GITHUB_STEP_SUMMARY`) or a pull request
/// comment: a heading with the counts, a table of the items, and one collapsed block per item
/// with the old and new code. Text read from the checked files only appears inside code spans,
/// fenced blocks or HTML-escaped `<code>` elements, so a test name cannot add HTML, a link,
/// an @mention or a table cell. A clean result is one line.
pub fn markdown(r: &Report, base: &str) -> String {
    let short = md_code(&base.chars().take(10).collect::<String>(), false);
    if r.findings.is_empty() && r.warnings.is_empty() {
        return format!(
            "**greenwash: clean.** {} changed test file(s) checked, {} test(s) before, {} after (base {short}).\n",
            r.test_files_checked, r.tests_before, r.tests_after
        );
    }
    let mut s = format!(
        "### greenwash: {} finding(s), {} warning(s) in {} changed test file(s) (base {short})\n\n",
        r.findings.len(),
        r.warnings.len(),
        r.test_files_checked
    );
    let items: Vec<(&str, &Item)> = r.findings.iter().map(|i| ("finding", i)).chain(r.warnings.iter().map(|i| ("warning", i))).collect();
    let listed = &items[..items.len().min(MAX_MARKDOWN_ITEMS)];
    s.push_str("| | Rule | File | Test |\n|---|---|---|---|\n");
    for (kind, i) in listed {
        let base_mark = if line_in_base(i) { " (base)" } else { "" };
        let place = md_code(&format!("{}:{}", i.file, i.line), true);
        s.push_str(&format!("| {kind} | `{}` | {place}{base_mark} | {} |\n", i.rule.id(), md_code(&i.test, true)));
    }
    let more = items.len() - listed.len();
    if more > 0 {
        s.push_str(&format!("\n{more} more item(s) not listed here; the text report (`--format text`) lists them all.\n"));
    }
    if listed.iter().any(|(_, i)| line_in_base(i)) {
        s.push_str("\n(base): the line is in the base version of the file; the test is not in the changed file.\n");
    }
    for (kind, i) in listed {
        let base_mark = if line_in_base(i) { " (line in the base)" } else { "" };
        let test = if i.test.is_empty() { String::new() } else { format!(": <code>{}</code>", html(&i.test)) };
        s.push_str(&format!(
            "\n<details><summary>{kind} <code>{}</code> <code>{}:{}</code>{base_mark}{test}</summary>\n\n{}\n</details>\n",
            i.rule.id(),
            html(&i.file),
            i.line,
            md_item_block(i)
        ));
    }
    s
}
