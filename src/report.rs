//! Human-readable and JSON output.

use crate::model::{Item, Report};

fn item_text(kind: &str, i: &Item) -> String {
    let mut s = format!("{kind} {}\n", i.rule.id());
    s.push_str(&format!("  file:   {}:{}\n", i.file, i.line));
    if !i.test.is_empty() {
        s.push_str(&format!("  test:   {}\n", i.test));
    }
    if !i.before.is_empty() || i.before_line.is_some() {
        let l = i.before_line.map(|l| format!("L{l}  ")).unwrap_or_default();
        s.push_str(&format!("  before: {l}{}\n", i.before));
    }
    if !i.after.is_empty() || i.after_line.is_some() {
        let l = i.after_line.map(|l| format!("L{l}  ")).unwrap_or_default();
        s.push_str(&format!("  after:  {l}{}\n", i.after));
    }
    if !i.why.is_empty() {
        s.push_str(&format!("  why:    {}\n", i.why));
    }
    s
}

pub fn text(r: &Report, base: &str) -> String {
    let short: String = base.chars().take(10).collect();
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
/// warning a `::warning` annotation on the changed line of the pull request.
pub fn github(r: &Report, base: &str) -> String {
    fn data(s: &str) -> String {
        s.replace('%', "%25").replace('\r', "%0D").replace('\n', "%0A")
    }
    fn prop(s: &str) -> String {
        data(s).replace(':', "%3A").replace(',', "%2C")
    }
    let mut out = String::new();
    for (kind, items) in [("error", &r.findings), ("warning", &r.warnings)] {
        for i in items {
            let title = if i.test.is_empty() { format!("greenwash {}", i.rule.id()) } else { format!("greenwash {}: {}", i.rule.id(), i.test) };
            let mut msg = i.why.clone();
            if !i.before.is_empty() {
                msg.push_str(&format!("\nbefore: {}", i.before));
            }
            if !i.after.is_empty() {
                msg.push_str(&format!("\nafter:  {}", i.after));
            }
            out.push_str(&format!(
                "::{kind} file={},line={},title={}::{}\n",
                prop(&i.file),
                i.line.max(1),
                prop(&title),
                data(&msg)
            ));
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
