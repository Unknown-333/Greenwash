//! `--format sarif`, `--format markdown` and `--summary <file>`: SARIF that GitHub code
//! scanning accepts, and Markdown in which a test name cannot add HTML, links or table cells.

mod common;
use common::*;

use std::process::Output;

use greenwash::model::{Item, Report, Rule};
use serde_json::Value;

/// A temporary folder holding `before/` and `after/`, laid out like a repository.
struct Pair {
    dir: tempfile::TempDir,
}

impl Pair {
    fn new() -> Pair {
        Pair { dir: tempfile::Builder::new().prefix("gw formats ").tempdir().expect("tempdir") }
    }

    fn write(&self, side: &str, rel: &str, content: &str) {
        let p = self.dir.path().join(side).join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, content).unwrap();
    }

    fn run(&self, args: &[&str]) -> Output {
        let mut all = vec!["compare", "before", "after"];
        all.extend_from_slice(args);
        run_in(self.dir.path(), &all, None)
    }

    fn out(&self, format: &str) -> (i32, String) {
        let o = self.run(&["--format", format]);
        assert!(stderr(&o).is_empty(), "{}", stderr(&o));
        (code(&o), stdout(&o))
    }
}

fn pair(rel: &str, before: &str, after: &str) -> Pair {
    let p = Pair::new();
    p.write("before", rel, before);
    p.write("after", rel, after);
    p
}

/// A JS test file in a folder whose name needs percent-encoding: one weakened assertion, one
/// deleted test (its line is in the base) and one changed expected value (a warning).
fn mixed() -> Pair {
    let before = "test('keeps total', () => {\n  expect(total([])).toBe(0);\n});\n\n\
                  test('adds tax', () => {\n  expect(total([1])).toEqual(90);\n});\n\n\
                  test('gone', () => {\n  expect(total([2])).toBe(2);\n});\n";
    let after = "test('keeps total', () => {\n  expect(total([])).toBeDefined();\n});\n\n\
                 test('adds tax', () => {\n  expect(total([1])).toEqual(91);\n});\n";
    pair("tests/my cart#1/cart.test.js", before, after)
}

fn sarif_of(p: &Pair) -> (i32, Value) {
    let (c, out) = p.out("sarif");
    (c, serde_json::from_str(&out).unwrap_or_else(|e| panic!("not JSON ({e}): {out}")))
}

fn results(v: &Value) -> &Vec<Value> {
    v["runs"][0]["results"].as_array().expect("results array")
}

fn fingerprint(r: &Value) -> &str {
    r["partialFingerprints"]["greenwash/v1"].as_str().expect("greenwash/v1 fingerprint")
}

/// The structure GitHub code scanning requires (docs.github.com, "SARIF support for code
/// scanning"), the limits it enforces, and greenwash's own conventions. Returns the results.
fn assert_valid_sarif(v: &Value) -> &Vec<Value> {
    assert_eq!(v["$schema"], "https://json.schemastore.org/sarif-2.1.0.json");
    assert_eq!(v["version"], "2.1.0");
    let runs = v["runs"].as_array().expect("runs");
    assert_eq!(runs.len(), 1, "one run (GitHub allows 20)");
    let driver = &runs[0]["tool"]["driver"];
    assert_eq!(driver["name"], "greenwash");
    assert_eq!(driver["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(driver["informationUri"], "https://github.com/Unknown-333/Greenwash");
    let rules = driver["rules"].as_array().expect("rules array, even when empty");
    let ids: Vec<&str> = rules.iter().map(|r| r["id"].as_str().expect("rule id")).collect();
    let unique: std::collections::HashSet<&&str> = ids.iter().collect();
    assert_eq!(unique.len(), ids.len(), "rule ids are unique: {ids:?}");
    for r in rules {
        for key in ["shortDescription", "fullDescription"] {
            let text = r[key]["text"].as_str().unwrap_or_else(|| panic!("{key}: {r}"));
            assert!(!text.is_empty() && text.chars().count() <= 1024, "GitHub allows 1024 characters: {r}");
        }
        assert!(r["helpUri"].as_str().unwrap().starts_with("https://github.com/Unknown-333/Greenwash#"), "{r}");
        let level = r["defaultConfiguration"]["level"].as_str().unwrap();
        let finding = !matches!(r["id"].as_str().unwrap(), "changed-expected-value" | "deleted-with-source");
        assert_eq!(level, if finding { "error" } else { "warning" }, "{r}");
    }
    let results = results(v);
    assert!(results.len() <= 25_000, "GitHub rejects a run with more than 25,000 results");
    for r in results {
        let id = r["ruleId"].as_str().expect("ruleId");
        let index = r["ruleIndex"].as_u64().expect("ruleIndex") as usize;
        assert_eq!(ids.get(index), Some(&id), "ruleIndex points at the rule: {r}");
        assert_eq!(r["level"], rules[index]["defaultConfiguration"]["level"], "{r}");
        assert!(!r["message"]["text"].as_str().unwrap().is_empty(), "{r}");
        let locations = r["locations"].as_array().unwrap();
        assert_eq!(locations.len(), 1, "one location (GitHub allows 1,000): {r}");
        let loc = &locations[0]["physicalLocation"];
        let uri = loc["artifactLocation"]["uri"].as_str().unwrap();
        assert_eq!(loc["artifactLocation"]["uriBaseId"], "%SRCROOT%");
        assert!(!uri.is_empty() && !uri.contains('\\') && !uri.starts_with('/') && !uri.contains(':'), "relative, forward slashes: {uri}");
        assert!(uri.bytes().all(|b| b.is_ascii_graphic() && b != b'#' && b != b'?'), "percent-encoded: {uri}");
        assert!(loc["region"]["startLine"].as_u64().unwrap() >= 1, "{r}");
        let fp = fingerprint(r);
        assert_eq!(fp.len(), 32, "{fp}");
        assert_eq!(r["partialFingerprints"]["primaryLocationLineHash"], fp, "GitHub reads only this key");
    }
    let used: std::collections::BTreeSet<&str> = results.iter().map(|r| r["ruleId"].as_str().unwrap()).collect();
    let listed: std::collections::BTreeSet<&str> = ids.iter().copied().collect();
    assert_eq!(used, listed, "one rule per rule id used, no more");
    results
}

#[test]
fn sarif_has_what_github_code_scanning_requires() {
    let (c, v) = sarif_of(&mixed());
    assert_eq!(c, 1, "findings still exit 1");
    let results = assert_valid_sarif(&v);
    assert_eq!(results.len(), 3, "{v:#}");
    let by_rule = |id: &str| results.iter().find(|r| r["ruleId"] == id).unwrap_or_else(|| panic!("no {id}: {v:#}"));

    let weak = by_rule("weakened-assertion");
    assert_eq!(weak["level"], "error");
    let loc = &weak["locations"][0]["physicalLocation"];
    assert_eq!(loc["artifactLocation"]["uri"], "tests/my%20cart%231/cart.test.js");
    assert_eq!(loc["region"]["startLine"], 2);
    let msg = weak["message"]["text"].as_str().unwrap();
    assert!(msg.starts_with("Assertion removed or loosened: `keeps total`. Strict check (level 3) replaced by a looser one (level 1)."), "{msg}");
    assert!(msg.contains("\nBefore (line 2): expect(total([])).toBe(0)\nAfter (line 2): expect(total([])).toBeDefined()"), "{msg}");
    assert!(!msg.contains("base version"), "{msg}");

    let gone = by_rule("deleted-test");
    assert_eq!(gone["locations"][0]["physicalLocation"]["region"]["startLine"], 9);
    let msg = gone["message"]["text"].as_str().unwrap();
    assert!(msg.starts_with("Test deleted: `gone`. Removed."), "{msg}");
    assert!(msg.ends_with("\nLine 9 is a line of the base version of this file, not of the changed file."), "{msg}");

    let warn = by_rule("changed-expected-value");
    assert_eq!(warn["level"], "warning");
    assert_eq!(v["runs"][0]["tool"]["driver"]["rules"][warn["ruleIndex"].as_u64().unwrap() as usize]["defaultConfiguration"]["level"], "warning");
}

#[test]
fn sarif_fingerprints_are_stable_and_distinct() {
    let p = mixed();
    let (_, first) = p.out("sarif");
    let (_, second) = p.out("sarif");
    assert_eq!(first, second, "same change, same bytes");
    let v: Value = serde_json::from_str(&first).unwrap();
    let fps: Vec<&str> = results(&v).iter().map(fingerprint).collect();
    let unique: std::collections::HashSet<&&str> = fps.iter().collect();
    assert_eq!(unique.len(), fps.len(), "one fingerprint per item: {fps:?}");

    // Lines added above the tests move every item, but each keeps its fingerprint.
    let shifted = Pair::new();
    for side in ["before", "after"] {
        let src = std::fs::read_to_string(p.dir.path().join(side).join("tests/my cart#1/cart.test.js")).unwrap();
        shifted.write(side, "tests/my cart#1/cart.test.js", &format!("// a\n// b\n\n{src}"));
    }
    let (_, moved) = sarif_of(&shifted);
    let line = |v: &Value, id: &str| results(v).iter().find(|r| r["ruleId"] == id).unwrap()["locations"][0]["physicalLocation"]["region"]["startLine"].as_u64().unwrap();
    assert_eq!(line(&moved, "weakened-assertion"), line(&v, "weakened-assertion") + 3);
    let moved_fps: Vec<&str> = results(&moved).iter().map(fingerprint).collect();
    assert_eq!(moved_fps, fps);

    // Another weakening of the same test is another alert.
    let other = pair("tests/my cart#1/cart.test.js", "test('keeps total', () => {\n  expect(total([])).toBe(0);\n});\n", "test('keeps total', () => {\n  expect(total([])).toBeTruthy();\n});\n");
    let (_, o) = sarif_of(&other);
    let ofp = fingerprint(&results(&o)[0]);
    assert!(!fps.contains(&ofp), "{ofp} in {fps:?}");
}

#[test]
fn sarif_without_findings_is_valid_and_empty() {
    // A reformatted test: one test file checked, nothing reported.
    let p = pair("tests/test_cart.py", CART_TESTS, &CART_TESTS.replace("== 7", "==  7"));
    let (c, v) = sarif_of(&p);
    assert_eq!(c, 0);
    assert_valid_sarif(&v);
    assert_eq!(results(&v).len(), 0);
    assert_eq!(v["runs"][0]["tool"]["driver"]["rules"].as_array().unwrap().len(), 0);
    assert!(v["runs"][0].get("invocations").is_none(), "{v:#}");

    // Only warnings: still exit 0, results at level warning.
    let p = pair("tests/test_cart.py", CART_TESTS, &CART_TESTS.replace("== 180", "== 181"));
    let (c, v) = sarif_of(&p);
    assert_eq!(c, 0);
    let r = assert_valid_sarif(&v);
    assert_eq!(r.len(), 1);
    assert_eq!(r[0]["level"], "warning");
}

#[test]
fn sarif_message_cannot_carry_a_link_or_a_line_of_its_own() {
    let name = "x [click](https://evil.example) \\\\](y) ::warning";
    let before = format!("test(`{name}\nsecond`, () => {{\n  expect(f()).toBe(1);\n}});\n");
    let (_, v) = sarif_of(&pair("tests/a.test.js", &before, ""));
    let msg = results(&v)[0]["message"]["text"].as_str().unwrap().to_string();
    // SARIF 3.11.6: an escaped `]` cannot close an embedded link.
    assert!(msg.starts_with("Test deleted: `x [click\\](https://evil.example) \\\\\\](y) ::warning\\nsecond`."), "{msg}");
    assert_eq!(msg.lines().count(), 4, "{msg}");
}

fn item(rule: Rule, n: usize) -> Item {
    Item {
        rule,
        file: "tests/test_many.py".into(),
        line: n + 1,
        test: format!("test_n{n}"),
        before_line: Some(n + 1),
        before: format!("def test_n{n}():"),
        after_line: None,
        after: "(no longer exists)".into(),
        why: "removed".into(),
    }
}

#[test]
fn sarif_stops_at_githubs_result_limit_and_says_so() {
    let mut r = Report { test_files_checked: 1, ..Report::default() };
    for n in 0..25_001 {
        r.findings.push(item(Rule::DeletedTest, n));
    }
    r.warnings.push(item(Rule::ChangedExpectedValue, 0));
    let v: Value = serde_json::from_str(&greenwash::report::sarif(&r)).unwrap();
    assert_eq!(results(&v).len(), greenwash::report::MAX_SARIF_RESULTS);
    assert_eq!(greenwash::report::MAX_SARIF_RESULTS, 25_000);
    assert!(results(&v).iter().all(|x| x["level"] == "error"), "findings come first");
    let note = &v["runs"][0]["invocations"][0];
    assert_eq!(note["executionSuccessful"], true);
    let text = note["toolExecutionNotifications"][0]["message"]["text"].as_str().unwrap();
    assert!(text.starts_with("2 more result(s) not included"), "{text}");
}

/// The table lines of a Markdown report.
fn table_lines(md: &str) -> Vec<&str> {
    md.lines().filter(|l| l.starts_with('|')).collect()
}

/// The cells of a table line, split where GitHub's table parser splits them: at a `|` that
/// does not follow a backslash (`\|` keeps the pipe in the cell, `\\` is an escaped backslash).
fn cells(line: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                out.last_mut().unwrap().push(c);
                if let Some(n) = chars.next() {
                    out.last_mut().unwrap().push(n);
                }
            }
            '|' => out.push(String::new()),
            c => out.last_mut().unwrap().push(c),
        }
    }
    out
}

/// A cell that is exactly one code span: opened and closed by the same run of backticks, with
/// no run of that length inside.
fn assert_code_span(cell: &str) {
    let cell = cell.trim();
    let n = cell.chars().take_while(|&c| c == '`').count();
    assert!(n > 0 && cell.len() > 2 * n, "not a code span: {cell:?}");
    let fence = "`".repeat(n);
    assert!(cell.ends_with(&fence), "{cell:?}");
    let inner = &cell[n..cell.len() - n];
    assert!(!inner.starts_with('`') && !inner.ends_with('`'), "{cell:?}");
    let runs: Vec<usize> = inner.split(|c| c != '`').map(str::len).filter(|&l| l > 0).collect();
    assert!(!runs.contains(&n), "closes early: {cell:?}");
}

/// Markdown text outside fenced blocks, with code spans and `<code>` elements removed.
fn outside_code(md: &str) -> String {
    let mut out = String::new();
    let mut fence: Option<String> = None;
    for line in md.lines() {
        let ticks: String = line.chars().take_while(|&c| c == '`').collect();
        match &fence {
            Some(f) if ticks.len() >= f.len() && line.trim_start_matches('`').is_empty() => fence = None,
            Some(_) => {}
            None if ticks.len() >= 3 => fence = Some(ticks),
            None => {
                let mut rest = line.to_string();
                while let (Some(a), Some(b)) = (rest.find("<code>"), rest.find("</code>")) {
                    rest.replace_range(a..b + 7, "");
                }
                for cell in if line.starts_with('|') { cells(&rest) } else { vec![rest] } {
                    let t = cell.trim();
                    out.push_str(if t.starts_with('`') { "" } else { t });
                    out.push(' ');
                }
                out.push('\n');
            }
        }
    }
    assert!(fence.is_none(), "unclosed fence in {md}");
    out
}

#[test]
fn markdown_escapes_test_names() {
    let names = [
        "pipe | and `ticks` <script>alert(1)</script> & [x](https://evil.example) @octocat",
        "`starts with a backtick",
        "ends with \\\\",
        "back\\\\|slash",
        "a ``` fence",
        "<img src=x onerror=alert(1)> **bold** #1",
    ];
    let mut before = String::new();
    for (k, n) in names.iter().enumerate() {
        before.push_str(&format!("test('{n}', () => {{\n  expect(f({k})).toBe({k});\n}});\n\n"));
    }
    before.push_str("test(`first\n::warning file=README.md::forged\n| a | b |`, () => {\n  expect(f(9)).toBe(9);\n});\n");
    let (c, md) = pair("tests/a&b 'q'.test.js", &before, "").out("markdown");
    assert_eq!(c, 1);

    assert!(md.starts_with("### greenwash: 7 finding(s), 0 warning(s) in 1 changed test file(s) (base `(folders)`)\n"), "{md}");
    for l in md.lines() {
        assert!(!l.trim_start().starts_with("::") && !l.contains("##["), "the runner would read this line: {l:?}");
    }
    let table = table_lines(&md);
    assert_eq!(table.len(), 2 + 7, "{md}");
    for row in &table {
        assert_eq!(cells(row).len(), 6, "four cells: {row}");
    }
    for row in &table[2..] {
        let c = cells(row);
        assert_eq!(c[1].trim(), "finding");
        assert_eq!(c[2].trim(), "`deleted-test`");
        assert_code_span(c[3].trim().trim_end_matches(" (base)"));
        assert_code_span(&c[4]);
    }
    assert!(table.contains(&"| finding | `deleted-test` | `tests/a&b 'q'.test.js:1` (base) | ``pipe \\| and `ticks` <script>alert(1)</script> & [x](https://evil.example) @octocat`` |"), "{md}");
    assert!(table.iter().any(|r| r.ends_with("| `` `starts with a backtick `` |")), "{md}");
    assert!(table.iter().any(|r| r.ends_with("| `back\\\\\\|slash` |")), "the pipe stays escaped after two backslashes: {md}");
    assert!(table.iter().any(|r| r.ends_with("| ````a ``` fence```` |")), "{md}");
    assert!(table.iter().any(|r| r.ends_with("| `first\\n::warning file=README.md::forged\\n\\| a \\| b \\|` |")), "{md}");

    let summaries: Vec<&str> = md.lines().filter(|l| l.starts_with("<details>")).collect();
    assert_eq!(summaries.len(), 7, "{md}");
    for s in &summaries {
        let tags = s.replace("<details><summary>", "").replace("</summary>", "").replace("<code>", "").replace("</code>", "");
        assert!(!tags.contains('<') && !tags.contains('>'), "raw HTML in {s}");
    }
    assert!(summaries[0].ends_with(
        "<code>tests/a&amp;b &#39;q&#39;.test.js:1</code> (line in the base): <code>pipe | and `ticks` &lt;script&gt;alert(1)&lt;/script&gt; &amp; [x](https://evil.example) @octocat</code></summary>"
    ), "{md}");

    let plain = outside_code(&md);
    for bad in ["<script", "<img", "](", "@octocat", "#1", "**bold**"] {
        assert!(!plain.contains(bad), "{bad} outside code in:\n{plain}");
    }
    // Inside fenced blocks names are literal.
    assert!(md.contains("\ntest:   pipe | and `ticks` <script>alert(1)</script> & [x](https://evil.example) @octocat\n"), "{md}");
    assert!(md.contains("\n````text\ntest:   a ``` fence\n"), "a fence longer than the name's: {md}");
}

#[test]
fn markdown_lists_old_and_new_code_and_marks_base_lines() {
    let (c, md) = mixed().out("markdown");
    assert_eq!(c, 1);
    assert!(md.starts_with("### greenwash: 2 finding(s), 1 warning(s) in 1 changed test file(s) (base `(folders)`)\n\n| | Rule | File | Test |\n|---|---|---|---|\n"), "{md}");
    assert!(md.contains("| finding | `weakened-assertion` | `tests/my cart#1/cart.test.js:2` | `keeps total` |\n"), "{md}");
    assert!(md.contains("| finding | `deleted-test` | `tests/my cart#1/cart.test.js:9` (base) | `gone` |\n"), "{md}");
    assert!(md.contains("| warning | `changed-expected-value` | `tests/my cart#1/cart.test.js:6` | `adds tax` |\n"), "{md}");
    assert!(md.contains("\n(base): the line is in the base version of the file; the test is not in the changed file.\n"), "{md}");
    assert!(md.contains(
        "<details><summary>finding <code>weakened-assertion</code> <code>tests/my cart#1/cart.test.js:2</code>: <code>keeps total</code></summary>\n\n\
         ```text\ntest:   keeps total\nbefore: L2  expect(total([])).toBe(0)\nafter:  L2  expect(total([])).toBeDefined()\n\
         why:    strict check (level 3) replaced by a looser one (level 1)\n```\n\n</details>\n"
    ), "{md}");
    assert!(md.contains("<code>tests/my cart#1/cart.test.js:9</code> (line in the base): <code>gone</code>"), "{md}");
    assert!(md.ends_with("</details>\n"), "{md}");
}

#[test]
fn markdown_clean_is_one_line() {
    let p = pair("tests/test_cart.py", CART_TESTS, &format!("{CART_TESTS}\n\ndef test_more():\n    assert total([]) == 0\n"));
    let (c, md) = p.out("markdown");
    assert_eq!(c, 0);
    assert_eq!(md, "**greenwash: clean.** 1 changed test file(s) checked, 3 test(s) before, 4 after (base `(folders)`).\n");
}

#[test]
fn markdown_lists_at_most_thirty_items() {
    let mut before = String::from("from src.m import f\n");
    for i in 0..32 {
        before.push_str(&format!("\n\ndef test_n{i}():\n    assert f({i}) == {i}\n"));
    }
    let (_, md) = pair("tests/test_many.py", &before, "from src.m import f\n").out("markdown");
    assert_eq!(table_lines(&md).len(), 2 + greenwash::report::MAX_MARKDOWN_ITEMS, "{md}");
    assert_eq!(md.matches("<details>").count(), 30, "{md}");
    assert!(md.contains("\n2 more item(s) not listed here; the text report (`--format text`) lists them all.\n"), "{md}");
}

#[test]
fn summary_appends_the_markdown_report_in_the_same_run() {
    let p = mixed();
    let summary = p.dir.path().join("summary dir").join("step summary.md");
    std::fs::create_dir_all(summary.parent().unwrap()).unwrap();
    let s = summary.to_str().unwrap();
    let (_, markdown) = p.out("markdown");

    for format in ["github", "json", "text", "sarif"] {
        let _ = std::fs::remove_file(&summary);
        let (plain_code, plain) = p.out(format);
        let o = p.run(&["--format", format, "--summary", s]);
        assert_eq!(code(&o), plain_code, "{}", stderr(&o));
        assert_eq!(stdout(&o), plain, "--summary does not change the output");
        assert_eq!(std::fs::read_to_string(&summary).unwrap(), markdown);
    }

    // A second run appends after a blank line, as steps share $GITHUB_STEP_SUMMARY.
    let o = p.run(&["--summary", s]);
    assert_eq!(code(&o), 1);
    assert_eq!(std::fs::read_to_string(&summary).unwrap(), format!("{markdown}\n{markdown}"));

    // Clean: the one line.
    let clean = pair("tests/test_cart.py", CART_TESTS, CART_TESTS.replace("== 7", "==  7").as_str());
    let path = clean.dir.path().join("s.md");
    let o = clean.run(&["--summary", path.to_str().unwrap()]);
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    assert!(std::fs::read_to_string(&path).unwrap().starts_with("**greenwash: clean.** 1 changed test file(s) checked"));
}

#[test]
fn summary_that_cannot_be_written_is_a_tool_error() {
    let p = mixed();
    let dir = p.dir.path().join("a folder");
    std::fs::create_dir_all(&dir).unwrap();
    let o = p.run(&["--summary", dir.to_str().unwrap()]);
    assert_eq!(code(&o), 2, "{}", stdout(&o));
    assert!(stderr(&o).starts_with("greenwash: error: cannot write the summary to "), "{}", stderr(&o));
    assert!(stdout(&o).is_empty(), "nothing printed before the error: {}", stdout(&o));
}

#[test]
fn check_writes_sarif_with_repository_paths() {
    let r = TempRepo::new();
    r.write("src/cart.py", CART_SRC);
    r.write("pkg/tests/test_cart.py", CART_TESTS);
    let base = r.commit("base");
    r.write("pkg/tests/test_cart.py", &CART_TESTS.replace("== 180", "is not None"));
    let summary = r.root.join("summary.md");
    let o = r.run(&["check", "--base", &base, "--format", "sarif", "--summary", summary.to_str().unwrap()], None);
    assert_eq!(code(&o), 1, "{}", stderr(&o));
    let v: Value = serde_json::from_str(&stdout(&o)).unwrap();
    let res = assert_valid_sarif(&v);
    assert_eq!(res.len(), 1);
    assert_eq!(res[0]["locations"][0]["physicalLocation"]["artifactLocation"]["uri"], "pkg/tests/test_cart.py");
    assert_eq!(res[0]["locations"][0]["physicalLocation"]["region"]["startLine"], 9);
    let md = std::fs::read_to_string(&summary).unwrap();
    assert!(md.starts_with(&format!("### greenwash: 1 finding(s), 0 warning(s) in 1 changed test file(s) (base `{}`)\n", &base[..10])), "{md}");
}
