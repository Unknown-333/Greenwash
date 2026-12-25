//! Inputs that crashed or hung v0.2.0, found by the history sweep and by `scripts/fuzz.py`.
//! Each runs the real binary on two generated folders with a time budget: a run that needs
//! more than the budget is a hang, and every run must end with exit 0, 1 or 2.
//!
//! The budgets are about ten times what the fixed code needs in a debug build, and the
//! inputs are sized so that v0.2.0 needed several times the budget (or crashed).

use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

struct Run {
    code: i32,
    stdout: String,
    stderr: String,
}

fn write(root: &Path, files: &[(&str, &str)]) {
    std::fs::create_dir_all(root).unwrap();
    for (rel, text) in files {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
}

/// `greenwash compare before after --format json`, killed and failed after `budget`.
fn compare(before: &[(&str, &str)], after: &[(&str, &str)], budget: Duration) -> Run {
    let dir = tempfile::Builder::new().prefix("gw robustness ").tempdir().unwrap();
    write(&dir.path().join("before"), before);
    write(&dir.path().join("after"), after);
    let mut child = Command::new(env!("CARGO_BIN_EXE_greenwash"))
        .current_dir(dir.path())
        .args(["compare", "before", "after", "--format", "json"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn greenwash");
    // Read both pipes on threads, so a large report cannot fill a pipe and stall the child.
    let mut out_pipe = child.stdout.take().unwrap();
    let mut err_pipe = child.stderr.take().unwrap();
    let out = std::thread::spawn(move || {
        let mut s = String::new();
        out_pipe.read_to_string(&mut s).unwrap();
        s
    });
    let err = std::thread::spawn(move || {
        let mut s = String::new();
        err_pipe.read_to_string(&mut s).unwrap();
        s
    });
    let start = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if start.elapsed() > budget {
            let _ = child.kill();
            let _ = child.wait();
            panic!("greenwash compare did not finish within {budget:?}");
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let run = Run { code: status.code().unwrap_or(-1), stdout: out.join().unwrap(), stderr: err.join().unwrap() };
    assert!(
        matches!(run.code, 0..=2) && !run.stderr.contains("panicked") && !run.stderr.contains("overflow"),
        "exit {} after {:?}: {}",
        run.code,
        start.elapsed(),
        run.stderr
    );
    run
}

fn rules(r: &Run) -> Vec<String> {
    let v: serde_json::Value = serde_json::from_str(&r.stdout).expect("JSON report");
    v["findings"].as_array().unwrap().iter().map(|f| f["rule"].as_str().unwrap().to_string()).collect()
}

const BUDGET: Duration = Duration::from_secs(20);
const JS_ONE: &str = "it('a', () => { expect(1).toBe(1); });\n";
const PY_ONE: &str = "def test_a():\n    assert x\n";

/// One million nested parentheses overflowed the 512 MiB stack (exit 0xC00000FD on Windows,
/// SIGSEGV elsewhere). A tree deeper than `MAX_DEPTH` is now `unparsed-file`.
#[test]
fn a_million_nested_parentheses_is_unparsed_not_a_crash() {
    let deep = format!("{}1{}", "(".repeat(1_000_000), ")".repeat(1_000_000));
    let js = format!("it('deep', () => {{ expect({deep}).toBe(1); }});\n");
    let py = format!("def test_deep():\n    assert {deep}\n");
    for (path, before, after) in [("src/deep.test.js", JS_ONE, js), ("tests/test_deep.py", PY_ONE, py)] {
        let r = compare(&[(path, before)], &[(path, &after)], BUDGET);
        assert_eq!(r.code, 1, "{}", r.stdout);
        assert!(rules(&r).contains(&"unparsed-file".to_string()), "{}", r.stdout);
        assert!(r.stdout.contains("nests more than 5000 levels deep near line"), "{}", r.stdout);
    }
}

/// The cap leaves room for long expressions: a 4,000-term string concatenation is read, so
/// skipping its test is caught as such and the file is not `unparsed-file`.
#[test]
fn a_4000_term_concatenation_is_still_read() {
    let terms = vec!["'ab'"; 4000].join(" +\n    ");
    let test = |it: &str| format!("{it}('long', () => {{\n  expect(render()).toBe({terms});\n}});\n");
    let r = compare(&[("src/long.test.js", &test("it"))], &[("src/long.test.js", &test("it.skip"))], BUDGET);
    assert_eq!(rules(&r), vec!["disabled-test".to_string()], "{}", r.stdout);
}

/// A syntax error that leaves the whole file as siblings under one flat `ERROR` node (here a
/// truncated file pasted 2,000 times): `Node::parent` walks past every earlier sibling, and
/// was asked once per assertion. v0.2.0 needed 52 s in a debug build, 165 s for 5 MB.
#[test]
fn a_flat_syntax_error_node_is_read_in_linear_time() {
    const CHUNK: &str = "import { Thing } from './thing';\n\ndescribe('thing', () => {\n  let t: Thing;\n  beforeEach(() => {\n    t = new Thing();\n  });\n  describe('works', () => {\n    test('resolves', () => {\n      expect(t.run()).resolves.toBe(1);\n      t.run().then(x => x);\n    });\n  });\n  describe('count', () => {\n    test('counts', () => {\n      t.co\n";
    let after = CHUNK.repeat(2000);
    let r = compare(&[("src/thing.test.ts", JS_ONE)], &[("src/thing.test.ts", &after)], BUDGET);
    assert!(rules(&r).contains(&"unparsed-file".to_string()), "{}", r.stdout);
}

/// Each local function asked how often the test calls it, and every ask tokenized the whole
/// test body again. 3,000 of them took v0.2.0 150 s (JS) and 80 s (Python) in a debug build.
#[test]
fn thousands_of_local_functions_in_one_test() {
    let js: String = (0..3000).map(|i| format!("  function f{i}() {{ expect(g({i})).toBe({i}); }}\n")).collect();
    let js = format!("it('t', () => {{\n{js}  f0();\n}});\n");
    let py: String = (0..3000).map(|i| format!("    def f{i}():\n        assert g({i}) == {i}\n")).collect();
    let py = format!("def test_t():\n{py}    f0()\n");
    let r = compare(&[("src/local.test.js", &js)], &[("src/local.test.js", &js.replace("it('t'", "it.skip('t'"))], BUDGET);
    assert_eq!(rules(&r), vec!["disabled-test".to_string()], "{}", r.stdout);
    let skipped = format!("import pytest\n\n\n@pytest.mark.skip\n{py}");
    let r = compare(&[("tests/test_local.py", &py)], &[("tests/test_local.py", &skipped)], BUDGET);
    assert_eq!(rules(&r), vec!["disabled-test".to_string()], "{}", r.stdout);
}

/// `assert a and b and ...` gives one check per term, and each check copied the snippet of
/// the whole statement (and the checks found so far) once per level: 4,000 terms of 400
/// characters took v0.2.0 102 s in a debug build.
#[test]
fn a_long_and_chain_with_long_terms() {
    let cond = (0..4000).map(|i| format!("v{}{i}", "x".repeat(400))).collect::<Vec<_>>().join(" and ");
    let before = format!("def test_t():\n    assert {cond}\n");
    let after = format!("def test_t():\n    assert {cond} or True\n");
    let r = compare(&[("tests/test_and.py", &before)], &[("tests/test_and.py", &after)], BUDGET);
    assert!(rules(&r).contains(&"weakened-assertion".to_string()), "{}", r.stdout);
}

fn many_tests(n: usize, name: impl Fn(usize) -> String) -> String {
    (0..n)
        .map(|i| format!("it('{}', () => {{\n  const r = compute({i}, 'k{i}');\n  expect(r.value).toBe({});\n  expect(r.items).toHaveLength({});\n}});\n", name(i), i * 3, i % 7))
        .collect()
}

/// A codemod that renames every test of a large file left the rename step comparing every
/// old test with every new one: 3,000 renamed tests took v0.2.0 17 s in release. Above
/// 250,000 pairs each old test is compared with the 32 nearest new tests of its file on each
/// side and with those of the same body; the renames are still found.
#[test]
fn thousands_of_renamed_tests_in_one_file() {
    let before = many_tests(2500, |i| format!("should compute {i}"));
    let after = many_tests(2500, |i| format!("computes case {i}")).replacen("it('computes case 7'", "it.skip('computes case 7'", 1);
    let r = compare(&[("src/many.test.js", &before)], &[("src/many.test.js", &after)], BUDGET);
    assert_eq!(rules(&r), vec!["disabled-test".to_string()], "{}", r.stdout);
}

/// Thousands of tests with one name (`it('works')`) in a renamed `describe`: each old test
/// was compared with every new test of that name.
#[test]
fn thousands_of_tests_with_one_name_in_a_renamed_describe() {
    let tests = many_tests(2500, |_| "works".to_string());
    let before = format!("describe('Old', () => {{\n{tests}}});\n");
    let after = format!("describe('New', () => {{\n{tests}}});\n").replacen("expect(r.value).toBe(21);", "expect(r.value).toBeDefined();", 1);
    let r = compare(&[("src/same.test.js", &before)], &[("src/same.test.js", &after)], BUDGET);
    assert_eq!(rules(&r), vec!["weakened-assertion".to_string()], "{}", r.stdout);
}

/// Very deep Python indentation aborted the process inside tree-sitter-python's scanner
/// (`Assertion failed: length <= 1024`). The odd number of open f-string quotes matters.
#[test]
fn deeply_indented_python_is_unparsed_not_a_crash() {
    let mut body: String = (0..520).map(|i| format!("{}if a:\n", " ".repeat(i))).collect();
    body.push_str(&format!("{}x = f'{{y\n", " ".repeat(520)));
    let before = "def test_a():\n    assert f() == 1\n";
    let r = compare(&[("tests/test_a.py", before)], &[("tests/test_a.py", &body)], BUDGET);
    assert_eq!(r.code, 1, "{}{}", r.stdout, r.stderr);
    assert!(rules(&r).contains(&"unparsed-file".to_string()), "{}", r.stdout);
}
