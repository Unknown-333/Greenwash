//! Human-readable, JSON and GitHub Actions output.

use crate::model::{Item, Report, Rule};

/// The most annotations of one severity `github()` prints. GitHub keeps 10 errors and 10
/// warnings per step and drops the rest without a word, so the tenth slot says how many more
/// there are.
const MAX_ANNOTATIONS: usize = 9;

/// Display form of a value read from the checked files: a path, a test name, a line of code.
/// CR, LF and every other control character are shown escaped (`\n`, `\r`, `\t`, `\u{1b}`),
/// so each line of the report is a line greenwash started, with its own label, and a crafted
/// name cannot begin a `::command::` line in a CI log. `##[` is shown as `##\[`, because the
/// GitHub runner also reads the old `##[command]` form anywhere in a line.
fn shown(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() || c == '\u{2028}' || c == '\u{2029}' => out.push_str(&format!("\\u{{{:x}}}", c as u32)),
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
