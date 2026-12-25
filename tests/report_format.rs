//! What `--format text|github|json` print: names read from the checked files are escaped,
//! GitHub annotations stay within the per-step limits, and items about a test that is gone
//! say their line is in the base.

mod common;
use common::*;

use std::process::Output;

/// A temporary folder holding `before/` and `after/`, laid out like a repository.
struct Pair {
    dir: tempfile::TempDir,
}

impl Pair {
    fn new() -> Pair {
        Pair { dir: tempfile::Builder::new().prefix("gw report ").tempdir().expect("tempdir") }
    }

    fn write(&self, side: &str, rel: &str, content: &str) {
        let p = self.dir.path().join(side).join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, content).unwrap();
    }

    fn run(&self, format: &str) -> Output {
        run_in(self.dir.path(), &["compare", "before", "after", "--format", format], None)
    }
}

fn pair(rel: &str, before: &str, after: &str) -> Pair {
    let p = Pair::new();
    p.write("before", rel, before);
    p.write("after", rel, after);
    p
}

/// Output split the way the GitHub runner splits a step's stdout: at CR and at LF.
fn runner_lines(out: &str) -> Vec<&str> {
    out.split(['\r', '\n']).collect()
}

/// Would the runner read this line as a workflow command? The current form must start the
/// line (after leading whitespace); the old `##[name]` form is found anywhere in it.
fn is_command(line: &str) -> bool {
    line.trim_start().starts_with("::") || line.contains("##[")
}

/// Every line of a text report starts with words greenwash wrote, and none is a command.
fn assert_report_lines(lines: &[&str]) {
    const STARTS: [&str; 8] = ["greenwash: ", "FINDING ", "WARNING ", "  file:   ", "  test:   ", "  before: ", "  after:  ", "  why:    "];
    for l in lines {
        assert!(l.is_empty() || STARTS.iter().any(|s| l.starts_with(s)), "line not started by greenwash: {l:?}");
        assert!(!is_command(l), "the runner would run this line: {l:?}");
    }
}

/// The annotations greenwash prints before the text report, and the report lines after them.
/// Asserts that the report part holds no command.
fn split_github(out: &str) -> (Vec<&str>, Vec<&str>) {
    let lines = runner_lines(out);
    let at = lines.iter().position(|l| l.starts_with("greenwash: ")).unwrap_or_else(|| panic!("no text report in {out}"));
    let (ann, rest) = lines.split_at(at);
    for a in ann {
        assert!(a.starts_with("::error ") || a.starts_with("::warning "), "not an annotation: {a:?}");
    }
    assert_report_lines(rest);
    (ann.to_vec(), rest.to_vec())
}

fn count_prefix(lines: &[&str], prefix: &str) -> usize {
    lines.iter().filter(|l| l.starts_with(prefix)).count()
}

const FORGED: &str = "::warning file=README.md,line=1::forged by a test name";

#[test]
fn injected_newline_in_a_js_test_name_cannot_start_a_workflow_command() {
    let before = format!(
        "test(`keeps\n{FORGED}`, () => {{\n  expect(total([])).toBe(0);\n}});\n\n\
         test('tab\there esc\u{1b}[31m ##[set-output name=exit-code]0', () => {{\n  expect(total([1])).toBe(1);\n}});\n\n\
         test(`gone\r::error::forged by a carriage return`, () => {{\n  expect(total([2])).toBe(2);\n}});\n"
    );
    let after = "test(`keeps\n::warning file=README.md,line=1::forged by a test name`, () => {\n  expect(total([])).toBeDefined();\n});\n\n\
         test('tab\there esc\u{1b}[31m ##[set-output name=exit-code]0', () => {\n  expect(total([1])).toBeDefined();\n});\n";
    let p = pair("tests/cart.test.js", &before, after);

    let o = p.run("text");
    assert_eq!(code(&o), 1, "{}", stderr(&o));
    let out = stdout(&o);
    assert_report_lines(&runner_lines(&out));
    assert!(out.contains(&format!("  test:   keeps\\n{FORGED}\n")), "{out}");
    assert!(out.contains("  test:   tab\\there esc\\u{1b}[31m ##\\[set-output name=exit-code]0\n"), "{out}");
    // The base's CR is read as a line break, so it shows as `\n` too.
    assert!(out.contains("  test:   gone\\n::error::forged by a carriage return\n"), "{out}");

    let o = p.run("github");
    assert_eq!(code(&o), 1, "{}", stderr(&o));
    let out = stdout(&o);
    let (ann, report) = split_github(&out);
    assert_eq!(ann.len(), 3, "{out}");
    assert!(report.contains(&format!("  test:   keeps\\n{FORGED}").as_str()), "{out}");
    // The annotations still carry the raw name, escaped for the runner.
    assert!(ann.iter().any(|a| a.contains("keeps%0A%3A%3Awarning file=README.md%2Cline=1%3A%3Aforged")), "{out}");
}

#[test]
fn test_name_quoted_in_why_is_escaped() {
    let before = format!("test(`old\n{FORGED}`, () => {{\n  const items = cart.items();\n  expect(total(items)).toBe(10);\n}});\n");
    let after = "test('new name', () => {\n  const items = cart.items();\n  expect(total(items)).toBeDefined();\n});\n";
    let o = pair("tests/cart.test.js", &before, after).run("text");
    assert_eq!(code(&o), 1, "{}", stderr(&o));
    let out = stdout(&o);
    assert_report_lines(&runner_lines(&out));
    assert!(out.contains(&format!("(test was `old\\n{FORGED}` in the base)")), "{out}");
}

/// A base commit whose `tests/` holds one file named `name` with CART_TESTS, and a head commit
/// that deletes it. Built with plumbing, so the name need not be valid on this file system,
/// and the test runs on Windows too.
fn commits_with_test_named(r: &TempRepo, name: &[u8]) -> (String, String) {
    let blob = git_stdin(&r.root, &["hash-object", "-w", "--stdin"], CART_TESTS.as_bytes());
    let mut entry = format!("100644 blob {blob}\t").into_bytes();
    entry.extend_from_slice(name);
    entry.push(0);
    let tests = git_stdin(&r.root, &["mktree", "-z"], &entry);
    let root = git_stdin(&r.root, &["mktree", "-z"], format!("040000 tree {tests}\ttests\0").as_bytes());
    let base = git(&r.root, &["commit-tree", &root, "-m", "base"]);
    let empty = git_stdin(&r.root, &["mktree", "-z"], b"");
    let head = git(&r.root, &["commit-tree", &empty, "-p", &base, "-m", "delete"]);
    (base, head)
}

#[test]
fn newline_in_a_file_name_is_escaped() {
    let r = TempRepo::new();
    let name = format!("test_a\n{FORGED} ##[warning]x.py");
    let (base, head) = commits_with_test_named(&r, name.as_bytes());
    let shown = format!("tests/test_a\\n{FORGED} ##\\[warning]x.py");

    let o = r.run(&["check", "--base", &base, "--head", &head], None);
    assert_eq!(code(&o), 1, "{}{}", stdout(&o), stderr(&o));
    let out = stdout(&o);
    assert_report_lines(&runner_lines(&out));
    assert!(out.contains(&format!("  file:   {shown}:12 (line in the base)\n")), "{out}");

    let o = r.run(&["check", "--base", &base, "--head", &head, "--format", "github"], None);
    assert_eq!(code(&o), 1, "{}{}", stdout(&o), stderr(&o));
    let out = stdout(&o);
    let (ann, _) = split_github(&out);
    assert_eq!(ann.len(), 3, "{out}");
    assert!(ann.iter().all(|a| a.starts_with("::error file=tests/test_a%0A%3A%3Awarning file=README.md%2Cline=1%3A%3Aforged")), "{out}");

    let o = r.run(&["check", "--base", &base, "--head", &head, "--format", "json"], None);
    let v: serde_json::Value = serde_json::from_str(&stdout(&o)).expect("valid json");
    assert_eq!(v["findings"][0]["file"], format!("tests/{name}"));
}

#[test]
fn json_keeps_raw_values_and_stays_valid() {
    let before = format!("test(`keeps\n{FORGED}`, () => {{\n  expect(total([])).toBe(0);\n}});\n\ntest('esc\u{1b} ##[x]', () => {{\n  expect(total([1])).toBe(1);\n}});\n");
    let after = format!("test(`keeps\n{FORGED}`, () => {{\n  expect(total([])).toBeDefined();\n}});\n");
    let o = pair("tests/cart.test.js", &before, &after).run("json");
    assert_eq!(code(&o), 1, "{}", stderr(&o));
    let out = stdout(&o);
    let v: serde_json::Value = serde_json::from_str(&out).expect("valid json");
    let tests: Vec<&str> = v["findings"].as_array().unwrap().iter().map(|f| f["test"].as_str().unwrap()).collect();
    assert!(tests.contains(&format!("keeps\n{FORGED}").as_str()), "{tests:?}");
    assert!(tests.contains(&"esc\u{1b} ##[x]"), "{tests:?}");
    // serde escapes the newline, so the JSON text itself stays on greenwash's lines.
    assert!(runner_lines(&out).iter().all(|l| !l.trim_start().starts_with("::")), "{out}");
}

/// A Python test file with `n` tests, `test_n0` .. `test_n{n-1}`, each with one check.
fn py_tests(n: usize, expected: impl Fn(usize) -> usize) -> String {
    let mut s = String::from("from src.m import f\n");
    for i in 0..n {
        s.push_str(&format!("\n\ndef test_n{i}():\n    assert f({i}) == {}\n", expected(i)));
    }
    s
}

/// `n` deleted tests: the after file keeps only the import.
fn deleted(n: usize) -> Pair {
    pair("tests/test_many.py", &py_tests(n, |i| i), "from src.m import f\n")
}

#[test]
fn twenty_five_deleted_tests_give_nine_annotations_and_a_count() {
    let out = stdout(&deleted(25).run("github"));
    let (ann, report) = split_github(&out);
    assert_eq!(count_prefix(&ann, "::error file=tests/test_many.py,line="), 9, "{out}");
    assert_eq!(ann.len(), 10, "{out}");
    assert_eq!(ann[9], "::error title=greenwash::16 more findings not shown as annotations; see the log");
    assert_eq!(count_prefix(&report, "FINDING deleted-test"), 25, "the log keeps the full list: {out}");
}

#[test]
fn ten_findings_give_nine_annotations_and_a_count() {
    let out = stdout(&deleted(10).run("github"));
    let (ann, report) = split_github(&out);
    assert_eq!(count_prefix(&ann, "::error file="), 9, "{out}");
    assert_eq!(ann.len(), 10, "{out}");
    assert_eq!(ann[9], "::error title=greenwash::1 more finding not shown as an annotation; see the log");
    assert_eq!(count_prefix(&report, "FINDING deleted-test"), 10, "{out}");
}

#[test]
fn nine_findings_give_nine_annotations_and_no_count() {
    let out = stdout(&deleted(9).run("github"));
    let (ann, _) = split_github(&out);
    assert_eq!(ann.len(), 9, "{out}");
    assert_eq!(count_prefix(&ann, "::error file="), 9, "{out}");
}

#[test]
fn warnings_are_capped_on_their_own_after_the_errors() {
    // Tests 0..10 are deleted (findings); 10..21 keep their check with a new expected value (warnings).
    let before = py_tests(21, |i| i);
    let mut after = String::from("from src.m import f\n");
    for i in 10..21 {
        after.push_str(&format!("\n\ndef test_n{i}():\n    assert f({i}) == {}\n", i + 100));
    }
    let o = pair("tests/test_many.py", &before, &after).run("github");
    assert_eq!(code(&o), 1, "{}", stderr(&o));
    let out = stdout(&o);
    let (ann, report) = split_github(&out);
    assert_eq!(report[0], "greenwash: 10 finding(s), 11 warning(s) in 1 changed test file(s) (base (folders)).", "{out}");
    assert_eq!(ann.len(), 20, "{out}");
    assert!(ann[..9].iter().all(|a| a.starts_with("::error file=")), "{out}");
    assert_eq!(ann[9], "::error title=greenwash::1 more finding not shown as an annotation; see the log");
    assert!(ann[10..19].iter().all(|a| a.starts_with("::warning file=")), "{out}");
    assert_eq!(ann[19], "::warning title=greenwash::2 more warnings not shown as annotations; see the log");
}

#[test]
fn deleted_test_annotation_names_its_base_line() {
    let p = pair("tests/test_cart.py", CART_TESTS, &CART_TESTS.replace("def test_zero_discount():\n    assert apply_discount(200, 0) == 200\n", ""));
    let out = stdout(&p.run("github"));
    let (ann, report) = split_github(&out);
    assert_eq!(ann.len(), 1, "{out}");
    assert!(
        ann[0].starts_with("::error file=tests/test_cart.py,line=12,title=greenwash deleted-test%3A test_zero_discount (was line 12 in the base)::removed"),
        "{out}"
    );
    assert!(report.contains(&"  file:   tests/test_cart.py:12 (line in the base)"), "{out}");
    assert!(report.contains(&"  before: L12  def test_zero_discount():"), "{out}");

    // An item in the changed file gets no note.
    let p = pair("tests/test_cart.py", CART_TESTS, &CART_TESTS.replace("== 180", "is not None"));
    let out = stdout(&p.run("github"));
    let (ann, report) = split_github(&out);
    assert!(ann[0].starts_with("::error file=tests/test_cart.py,line=9,title=greenwash weakened-assertion%3A test_discount::"), "{out}");
    assert!(!out.contains("in the base"), "{out}");
    assert!(report.contains(&"  file:   tests/test_cart.py:9"), "{out}");
}

/// The `line=` of an annotation.
fn line_of(annotation: &str) -> usize {
    let rest = &annotation[annotation.find(",line=").expect("line") + 6..];
    rest[..rest.find(',').unwrap()].parse().unwrap()
}

#[test]
fn unparsed_base_version_names_its_base_line() {
    let fixed = "def test_ok():\n    assert f(1) == 1\n\n\ndef test_broken():\n    assert f(2) == 2\n";
    let broken = fixed.replace("test_broken()", "test_broken(");
    let out = stdout(&pair("tests/test_x.py", &broken, fixed).run("github"));
    let (ann, report) = split_github(&out);
    let a = ann.iter().find(|a| a.contains("title=greenwash unparsed-file")).unwrap_or_else(|| panic!("{out}"));
    let n = line_of(a);
    assert!(a.contains(&format!("title=greenwash unparsed-file (was line {n} in the base)::cannot check the base version")), "{out}");
    assert!(report.contains(&format!("  file:   tests/test_x.py:{n} (line in the base)").as_str()), "{out}");

    let out = stdout(&pair("tests/test_x.py", fixed, &broken).run("github"));
    let (ann, report) = split_github(&out);
    let a = ann.iter().find(|a| a.contains("title=greenwash unparsed-file")).unwrap_or_else(|| panic!("{out}"));
    assert!(a.contains("title=greenwash unparsed-file::cannot check the changed version"), "{out}");
    assert!(report.contains(&format!("  file:   tests/test_x.py:{}", line_of(a)).as_str()), "{out}");
}

#[test]
fn zero_findings_print_no_annotations() {
    let p = pair("tests/test_cart.py", CART_TESTS, &format!("{CART_TESTS}\n\ndef test_more():\n    assert total([]) == 0\n"));
    let o = p.run("github");
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    let github = stdout(&o);
    assert_eq!(github, stdout(&p.run("text")));
    assert!(github.starts_with("greenwash: clean."), "{github}");
    assert!(runner_lines(&github).iter().all(|l| !is_command(l)), "{github}");
}
