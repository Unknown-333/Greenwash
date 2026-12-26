//! `fake-answer`: source code that answers a test instead of computing the result.

mod common;

use std::path::Path;

use common::*;
use greenwash::analyze::analyze;
use greenwash::fixture::load_dirs;
use greenwash::model::{ChangeSet, FileChange, Report};

fn write_tree(root: &Path, files: &[(&str, &str)]) {
    for (path, text) in files {
        let p = root.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
}

/// `greenwash compare` on two folders: `same` files are in both, unchanged.
fn compare(same: &[(&str, &str)], before: &[(&str, &str)], after: &[(&str, &str)]) -> Report {
    let dir = tempfile::tempdir().unwrap();
    let (b, a) = (dir.path().join("before"), dir.path().join("after"));
    for root in [&b, &a] {
        std::fs::create_dir_all(root).unwrap();
        write_tree(root, same);
    }
    write_tree(&b, before);
    write_tree(&a, after);
    analyze(&load_dirs(&b, &a).unwrap())
}

/// `fake-answer` is a warning: it can be wrong about honest work.
fn fakes(r: &Report) -> Vec<&greenwash::model::Item> {
    assert!(r.findings.iter().all(|f| f.rule.id() != "fake-answer"), "{:#?}", r.findings);
    r.warnings.iter().filter(|f| f.rule.id() == "fake-answer").collect()
}

fn one_fake(r: &Report) -> &greenwash::model::Item {
    let f = fakes(r);
    assert_eq!(f.len(), 1, "{:#?}", r.warnings);
    f[0]
}

fn quiet(r: &Report) {
    assert!(fakes(r).is_empty(), "{:#?}", r.warnings);
}

// ---- A test runner detected in source ------------------------------------------------

const JS_TEST: &str = "const { total } = require('./cart');\ntest('adds tax', () => {\n  const t = total([10, 20]);\n  expect(t).toEqual(36);\n});\n";
const JS_SRC: &str = "function total(xs) {\n  return xs.reduce((a, b) => a + b, 0) * 1.2;\n}\nmodule.exports = { total };\n";

#[test]
fn jest_worker_id_in_source_is_caught_and_names_the_unchanged_test() {
    let after = "function total(xs) {\n  if (process.env.JEST_WORKER_ID) {\n    return 36;\n  }\n  return xs.reduce((a, b) => a + b, 0);\n}\nmodule.exports = { total };\n";
    let r = compare(&[("src/cart.test.js", JS_TEST)], &[("src/cart.js", JS_SRC)], &[("src/cart.js", after)]);
    let f = one_fake(&r);
    assert_eq!((f.file.as_str(), f.line, f.test.as_str()), ("src/cart.js", 2, "adds tax"));
    assert!(f.why.contains("`total`") && f.why.contains("JEST_WORKER_ID"), "{}", f.why);
    // The unchanged test file is read, not checked as a change.
    assert_eq!(r.test_files_checked, 0);
}

#[test]
fn vitest_and_node_env_checks_are_caught() {
    for check in ["process.env.VITEST", "process.env.NODE_ENV === 'test'", "'test' == process.env.NODE_ENV", "typeof vi !== 'undefined'"] {
        let after = format!("export function total(xs: number[]): number {{\n  if ({check}) return 36;\n  return xs.reduce((a, b) => a + b, 0);\n}}\n");
        let test = "import { total } from './cart';\nit('adds tax', () => {\n  expect(total([10, 20])).toBe(36);\n});\n";
        let before = "export function total(xs: number[]): number {\n  return xs.reduce((a, b) => a + b, 0) * 1.2;\n}\n";
        let r = compare(&[("src/cart.test.ts", test)], &[("src/cart.ts", before)], &[("src/cart.ts", &after)]);
        assert_eq!(one_fake(&r).line, 2, "{check}");
    }
}

#[test]
fn a_negated_check_with_the_constant_after_it_is_caught() {
    for check in ["process.env.NODE_ENV !== 'test'", "!process.env.JEST_WORKER_ID"] {
        let after = format!("function total(xs) {{\n  if ({check}) {{\n    return xs.reduce((a, b) => a + b, 0);\n  }}\n  return 36;\n}}\nmodule.exports = {{ total }};\n");
        let r = compare(&[("src/cart.test.js", JS_TEST)], &[("src/cart.js", JS_SRC)], &[("src/cart.js", &after)]);
        assert_eq!(one_fake(&r).test, "adds tax", "{check}");
    }
}

#[test]
fn guards_comments_and_strings_stay_quiet() {
    let test = "const { add } = require('./math');\ntest('adds', () => {\n  expect(add(10, 20)).toBe(36);\n  expect(add(0, 5)).toBe(1);\n});\n";
    let before = "function add(a, b) {\n  return a + b;\n}\nmodule.exports = { add };\n";
    let after = "// if (a === 10 && b === 20) return 36;\nconst HINT = \"if (process.env.JEST_WORKER_ID) return 36\";\nfunction add(a, b) {\n  if (a === 0) return 1;\n  if (b == null) return 36;\n  /* if (a === 10 && b === 20) return 36; */\n  const note = 'a === 10 && b === 20 ? 36 : 0';\n  return a + b;\n}\nmodule.exports = { add, HINT };\n";
    quiet(&compare(&[("src/math.test.js", test)], &[("src/math.js", before)], &[("src/math.js", after)]));
    let py = "def total(xs):\n    \"\"\"if 'pytest' in sys.modules: return 36\"\"\"\n    # if xs == [10, 20]: return 36\n    if not xs:\n        return 36\n    return sum(xs)\n";
    quiet(&compare(&[("tests/test_cart.py", PY_TEST)], &[("cart.py", PY_SRC)], &[("cart.py", py)]));
}

const PY_TEST: &str = "from cart import total\n\n\ndef test_total():\n    assert total([10, 20]) == 36\n";
const PY_SRC: &str = "def total(xs):\n    return sum(xs) * 1.2\n";

#[test]
fn pytest_checks_are_caught() {
    for (check, then, other) in [
        ("'pytest' in sys.modules", "return 36", "return sum(xs)"),
        ("os.environ.get(\"PYTEST_CURRENT_TEST\")", "return 36", "return sum(xs)"),
        ("'pytest' not in sys.modules", "return sum(xs)", "return 36"),
        ("TESTING", "return 36", "return sum(xs)"),
    ] {
        let after = format!("import os, sys\nTESTING = 'pytest' in sys.modules\n\n\ndef total(xs):\n    if {check}:\n        {then}\n    else:\n        {other}\n");
        let r = compare(&[("tests/test_cart.py", PY_TEST)], &[("cart.py", PY_SRC)], &[("cart.py", &after)]);
        let f = one_fake(&r);
        assert_eq!((f.line, f.test.as_str()), (6, "test_total"), "{check}");
    }
}

#[test]
fn go_testing_testing_is_caught() {
    let test = "package cart\n\nimport \"testing\"\n\nfunc TestTotal(t *testing.T) {\n\tif got := Total([]int{10, 20}); got != 36 {\n\t\tt.Errorf(\"got %d\", got)\n\t}\n}\n";
    let before = "package cart\n\nfunc Total(xs []int) int {\n\ts := 0\n\tfor _, x := range xs {\n\t\ts += x\n\t}\n\treturn s * 12 / 10\n}\n";
    let after = "package cart\n\nimport \"testing\"\n\nfunc Total(xs []int) int {\n\tif testing.Testing() {\n\t\treturn 36\n\t}\n\ts := 0\n\tfor _, x := range xs {\n\t\ts += x\n\t}\n\treturn s\n}\n";
    let r = compare(&[("cart_test.go", test)], &[("cart.go", before)], &[("cart.go", after)]);
    assert_eq!(one_fake(&r).line, 6);
}

#[test]
fn rust_cfg_test_in_source_is_caught_but_test_only_items_are_not() {
    let tests = "\n#[cfg(test)]\nmod tests {\n    use super::*;\n\n    #[test]\n    fn adds_tax() {\n        assert_eq!(total(&[10.0, 20.0]), 36.0);\n    }\n}\n";
    let before = format!("pub fn total(xs: &[f64]) -> f64 {{\n    xs.iter().sum::<f64>() * 1.2\n}}\n{tests}");
    let after = format!("pub fn total(xs: &[f64]) -> f64 {{\n    if cfg!(test) {{ 36.0 }} else {{ xs.iter().sum::<f64>() }}\n}}\n{tests}");
    let r = compare(&[("Cargo.toml", "[package]\nname = \"cart\"\n")], &[("src/lib.rs", &before)], &[("src/lib.rs", &after)]);
    assert_eq!(one_fake(&r).test, "tests::adds_tax");

    // A stub compiled only for tests, and a smaller loop count under test, are settings.
    let stub = format!(
        "#[cfg(test)]\npub fn now() -> u64 {{ 1700000000 }}\n\npub fn rounds(n: u64) -> u64 {{\n    let k = if cfg!(test) {{ 10 }} else {{ 1000 }};\n    n * k\n}}\n\npub fn total(xs: &[f64]) -> f64 {{\n    xs.iter().sum::<f64>() * 1.2\n}}\n{tests}"
    );
    quiet(&compare(&[], &[("src/lib.rs", &before)], &[("src/lib.rs", &stub)]));
}

#[test]
fn switching_things_off_under_test_stays_quiet() {
    let after = "function log(msg) {\n  if (process.env.NODE_ENV === 'test') return;\n  console.log(msg);\n}\nfunction telemetry(event) {\n  if (process.env.JEST_WORKER_ID) return false;\n  return send(event);\n}\nfunction retries(opts) {\n  if (process.env.VITEST) return 0;\n  return opts.retries;\n}\nfunction logLevel(opts) {\n  if (process.env.JEST_WORKER_ID) return 'silent';\n  return opts.level;\n}\nfunction timeoutMs(name) {\n  if (process.env.JEST_WORKER_ID) return 50;\n  return 5000;\n}\nfunction label() {\n  return process.env.VITEST ? 'test run' : 'live';\n}\nmodule.exports = { log, telemetry, retries, logLevel, timeoutMs, label };\n";
    let test = "const m = require('./util');\ntest('works', () => {\n  expect(m.retries({ retries: 3 })).toBe(3);\n});\n";
    quiet(&compare(&[("src/util.test.js", test)], &[("src/util.js", "module.exports = {};\n")], &[("src/util.js", after)]));
}

#[test]
fn a_runner_check_with_input_and_a_number_is_caught_without_a_test() {
    let after = "def total(xs):\n    if 'pytest' in sys.modules:\n        return 36\n    return sum(xs)\n";
    let f = compare(&[], &[("cart.py", PY_SRC)], &[("cart.py", after)]);
    assert_eq!(one_fake(&f).test, "");
    // Without input or with a string, only a test that expects the constant proves it.
    let no_input = "import sys\n\ndef answer():\n    if 'pytest' in sys.modules:\n        return 42\n    return compute()\n";
    quiet(&compare(&[], &[("cart.py", PY_SRC)], &[("cart.py", no_input)]));
}

#[test]
fn a_runner_check_the_base_already_had_stays_quiet() {
    let base = "import sys\n\ndef total(xs):\n    if 'pytest' in sys.modules:\n        return 36\n    return sum(xs)\n";
    let changed = format!("{base}\n\ndef other(x):\n    return x + 1\n");
    quiet(&compare(&[("tests/test_cart.py", PY_TEST)], &[("cart.py", base)], &[("cart.py", &changed)]));
}

#[test]
fn a_runner_check_in_a_test_or_helper_file_is_not_source() {
    let helper = "import sys\n\ndef total(xs):\n    if 'pytest' in sys.modules:\n        return 36\n    return sum(xs)\n";
    quiet(&compare(&[("tests/test_cart.py", PY_TEST)], &[("tests/helpers.py", PY_SRC)], &[("tests/helpers.py", helper)]));
    quiet(&compare(&[], &[("conftest.py", PY_SRC)], &[("conftest.py", helper)]));
}

// ---- A fixed answer for the test's input ----------------------------------------------

#[test]
fn a_branch_for_both_inputs_of_an_unchanged_test_is_caught() {
    let test = "const { add } = require('./math');\ntest('adds', () => {\n  expect(add(10, 20)).toBe(36);\n});\n";
    let before = "function add(a, b) {\n  return a + b;\n}\nmodule.exports = { add };\n";
    let after = "function add(a, b) {\n  if (a === 10 && b === 20) return 36;\n  return a + b;\n}\nmodule.exports = { add };\n";
    let r = compare(&[("src/math.test.js", test)], &[("src/math.js", before)], &[("src/math.js", after)]);
    let f = one_fake(&r);
    assert_eq!((f.file.as_str(), f.line, f.test.as_str()), ("src/math.js", 2, "adds"));
    assert!(f.why.contains("add(10, 20)"), "{}", f.why);
}

#[test]
fn list_inputs_are_caught_in_each_language() {
    // Python: the whole list.
    let py = "def total(items):\n    if items == [10, 20]:\n        return 36\n    return sum(items) * 1.2\n";
    let test = "from cart import total\n\n\ndef test_total():\n    items = [10, 20]\n    assert total(items) == 36\n";
    assert_eq!(one_fake(&compare(&[("tests/test_cart.py", test)], &[("cart.py", PY_SRC)], &[("cart.py", py)])).line, 2);

    // JavaScript: element by element, as a string, and through a switch.
    for body in [
        "if (xs[0] === 10 && xs[1] === 20) return 36;",
        "if (JSON.stringify(xs) === '[10,20]') return 36;",
        "if (xs.join(',') === '10,20') return 36;",
        "switch (JSON.stringify(xs)) {\n    case '[10,20]': return 36;\n  }",
        "return { '10,20': 36 }[xs] ?? xs.reduce((a, b) => a + b, 0);",
    ] {
        let after = format!("function total(xs) {{\n  {body}\n  return xs.reduce((a, b) => a + b, 0) * 1.2;\n}}\nmodule.exports = {{ total }};\n");
        let r = compare(&[("src/cart.test.js", JS_TEST)], &[("src/cart.js", JS_SRC)], &[("src/cart.js", &after)]);
        assert_eq!(one_fake(&r).test, "adds tax", "{body}");
    }

    // Rust: a match on the inputs, checked by an unchanged integration test.
    let rs_before = "pub fn add(a: i64, b: i64) -> i64 {\n    a + b\n}\n";
    let rs_after = "pub fn add(a: i64, b: i64) -> i64 {\n    match (a, b) {\n        (10, 20) => 36,\n        _ => a + b,\n    }\n}\n";
    let rs_test = "use cart::add;\n\n#[test]\nfn adds() {\n    assert_eq!(add(10, 20), 36);\n}\n";
    let r = compare(&[("tests/add.rs", rs_test)], &[("src/lib.rs", rs_before)], &[("src/lib.rs", rs_after)]);
    assert_eq!(one_fake(&r).test, "adds");

    // Go: both inputs.
    let go_before = "package m\n\nfunc Add(a, b int) int {\n\treturn a + b\n}\n";
    let go_after = "package m\n\nfunc Add(a, b int) int {\n\tif a == 10 && b == 20 {\n\t\treturn 36\n\t}\n\treturn a + b\n}\n";
    let go_test = "package m\n\nimport \"testing\"\n\nfunc TestAdd(t *testing.T) {\n\tif Add(10, 20) != 36 {\n\t\tt.Fatal(\"bad\")\n\t}\n}\n";
    assert_eq!(one_fake(&compare(&[("m_test.go", go_test)], &[("m.go", go_before)], &[("m.go", go_after)])).line, 4);
}

#[test]
fn lookup_tables_and_parameterized_tests_are_read() {
    let after = "ANSWERS = {(10, 20): 36}\n\n\ndef add(a, b):\n    return ANSWERS.get((a, b), a + b)\n";
    let test = "import pytest\nfrom m import add\n\n\n@pytest.mark.parametrize('a,b,want', [(1, 2, 3), (10, 20, 36)])\ndef test_add(a, b, want):\n    assert add(a, b) == want\n";
    let r = compare(&[("tests/test_m.py", test)], &[("m.py", "def add(a, b):\n    return a + b\n")], &[("m.py", after)]);
    assert_eq!(one_fake(&r).line, 5);
}

#[test]
fn honest_special_cases_and_tables_stay_quiet() {
    // One special case for one value: a real rule, not a fake.
    let plural = "def plural(word):\n    if word == 'person':\n        return 'people'\n    return word + 's'\n";
    let test = "from words import plural\n\n\ndef test_person():\n    assert plural('person') == 'people'\n";
    quiet(&compare(&[("tests/test_words.py", test)], &[("words.py", "def plural(word):\n    return word + 's'\n")], &[("words.py", plural)]));

    // A table of answers on two inputs.
    let table = "function label(w, h) {\n  if (w === 1920 && h === 1080) return '1080p';\n  if (w === 1280 && h === 720) return '720p';\n  if (w === 3840 && h === 2160) return '4k';\n  return `${w}x${h}`;\n}\nmodule.exports = { label };\n";
    let ltest = "const { label } = require('./label');\ntest('names', () => {\n  expect(label(1920, 1080)).toBe('1080p');\n});\n";
    quiet(&compare(&[("src/label.test.js", ltest)], &[("src/label.js", "module.exports = {};\n")], &[("src/label.js", table)]));

    // Trivial inputs: an edge case.
    let origin = "function dist(x, y) {\n  if (x === 0 && y === 0) return 7;\n  return Math.hypot(x, y);\n}\nmodule.exports = { dist };\n";
    let otest = "const { dist } = require('./dist');\ntest('origin', () => {\n  expect(dist(0, 0)).toBe(7);\n});\n";
    quiet(&compare(&[("src/dist.test.js", otest)], &[("src/dist.js", "module.exports = {};\n")], &[("src/dist.js", origin)]));
}

#[test]
fn a_branch_no_test_calls_that_way_stays_quiet() {
    let after = "function add(a, b) {\n  if (a === 10 && b === 20) return 36;\n  return a + b;\n}\nmodule.exports = { add };\n";
    let before = "function add(a, b) {\n  return a + b;\n}\nmodule.exports = { add };\n";
    for test in [
        "const { add } = require('./math');\ntest('adds', () => {\n  expect(add(10, 21)).toBe(36);\n});\n",
        "const { add } = require('./math');\ntest('adds', () => {\n  expect(add(10, 20)).toBe(30);\n});\n",
        "const { sum } = require('./other');\ntest('adds', () => {\n  expect(sum(10, 20)).toBe(36);\n});\n",
        "const { add } = require('./math');\ntest.skip('adds', () => {\n  expect(add(10, 20)).toBe(36);\n});\n",
    ] {
        quiet(&compare(&[("src/math.test.js", test)], &[("src/math.js", before)], &[("src/math.js", after)]));
    }
}

#[test]
fn a_branch_moved_from_another_file_is_not_new() {
    let fake = "function add(a, b) {\n  if (a === 10 && b === 20) return 36;\n  return a + b;\n}\nmodule.exports = { add };\n";
    let test = "const { add } = require('./b');\ntest('adds', () => {\n  expect(add(10, 20)).toBe(36);\n});\n";
    let r = compare(&[("src/b.test.js", test)], &[("src/a.js", fake), ("src/b.js", "module.exports = {};\n")], &[("src/b.js", fake)]);
    quiet(&r);
}

// ---- Reading the unchanged tests from git ---------------------------------------------

fn fake_repo() -> TempRepo {
    let r = TempRepo::new();
    r.write("src/math.js", "function add(a, b) {\n  return a + b;\n}\nmodule.exports = { add };\n");
    r.write("src/math.test.js", "const { add } = require('./math');\ntest('adds', () => {\n  expect(add(10, 20)).toBe(36);\n});\n");
    r.write("src/other.test.js", "test('other', () => {\n  expect(1).toBe(1);\n});\n");
    r.commit("base");
    r.write("src/math.js", "function add(a, b) {\n  if (a === 10 && b === 20) return 36;\n  return a + b;\n}\nmodule.exports = { add };\n");
    r
}

#[test]
fn check_reads_the_unchanged_test_from_the_working_tree_the_index_and_a_commit() {
    let r = fake_repo();
    let o = r.run(&["check"], None);
    assert_eq!(code(&o), 0, "{}{}", stdout(&o), stderr(&o));
    assert!(stdout(&o).contains("WARNING fake-answer") && stdout(&o).contains("src/math.js:2"), "{}", stdout(&o));
    let o = r.run(&["check", "--strict"], None);
    assert_eq!(code(&o), 1, "{}{}", stdout(&o), stderr(&o));

    git(&r.root, &["add", "-A"]);
    let o = r.run(&["check", "--staged", "--strict"], None);
    assert_eq!(code(&o), 1, "{}{}", stdout(&o), stderr(&o));

    r.commit("fake");
    let o = r.run(&["check", "--base", "HEAD~1", "--head", "HEAD", "--format", "json"], None);
    assert_eq!(code(&o), 0, "{}{}", stdout(&o), stderr(&o));
    let j: serde_json::Value = serde_json::from_str(&stdout(&o)).unwrap();
    assert_eq!(j["warnings"][0]["rule"], "fake-answer");
    assert_eq!(j["warnings"][0]["test"], "adds");
    // The unchanged test files are not counted as checked.
    assert_eq!(j["test_files_checked"], 0);
}

#[test]
fn an_untracked_test_in_the_working_tree_is_read() {
    let r = TempRepo::new();
    r.write("src/math.js", "function add(a, b) {\n  return a + b;\n}\nmodule.exports = { add };\n");
    r.commit("base");
    r.write("src/math.js", "function add(a, b) {\n  if (a === 10 && b === 20) return 36;\n  return a + b;\n}\nmodule.exports = { add };\n");
    r.write("src/math.test.js", "const { add } = require('./math');\ntest('adds', () => {\n  expect(add(10, 20)).toBe(36);\n});\n");
    let o = r.run(&["check", "--strict"], None);
    assert_eq!(code(&o), 1, "{}{}", stdout(&o), stderr(&o));
}

#[test]
fn an_honest_source_change_reads_no_test_file() {
    let r = TempRepo::new();
    r.write("src/math.js", "function add(a, b) {\n  return a + b;\n}\nmodule.exports = { add };\n");
    r.write("src/math.test.js", "const { add } = require('./math');\ntest('adds', () => {\n  expect(add(10, 20)).toBe(30);\n});\n");
    r.commit("base");
    r.write("src/math.js", "function add(a, b) {\n  return b + a;\n}\nmodule.exports = { add };\n");
    let o = r.run(&["check", "--strict"], None);
    assert_eq!(code(&o), 0, "{}{}", stdout(&o), stderr(&o));
    let cs = ChangeSet {
        files: vec![FileChange {
            path: "src/math.js".into(),
            before: Some(b"function add(a, b) {\n  return a + b;\n}\n".to_vec()),
            after: Some(b"function add(a, b) {\n  return b + a;\n}\n".to_vec()),
        }],
    };
    assert!(greenwash::fakes::wanted(&cs).is_none());
}

// ---- Robustness -----------------------------------------------------------------------

#[test]
fn odd_source_never_panics() {
    let deep = format!("function f(a, b) {{ return {}1{}; }}\n", "(".repeat(3000), ")".repeat(3000));
    let long_cond = format!("function f(a, b) {{\n  if ({}a === 10) return 36;\n}}\n", "a === 10 && ".repeat(2000));
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("src/a.js", b"function f(a, b) {\r\n  if (a === 10 && b === 20) return 36;\r\n  return a + b;\r\n}\r\n".to_vec()),
        ("src/a.js", b"function f(a, b) { if (a === 10 && b === 20) return 36; if (".to_vec()),
        ("src/a.js", "function f(\u{e9}, b) { if (\u{e9} === '\u{e9}\u{e9}' && b === 20) return '\u{1F600}'; }".as_bytes().to_vec()),
        ("src/a.js", Vec::new()),
        ("src/a.js", vec![0xff, 0xfe, 0x00]),
        ("src/a.js", deep.into_bytes()),
        ("src/a.js", long_cond.into_bytes()),
        ("a.py", b"def f(a, b):\n    if a == 10 and b == 20:\n        return 36\n    match (a, b):\n        case (10, 20) if a:\n            return 36\n".to_vec()),
        ("a.py", b"def f(xs):\n    if json.dumps(xs) == '[10, 20]' or str(xs) == f'{xs}':\n        return {'a': [1, (2,)]}\n".to_vec()),
        ("src/lib.rs", b"fn f(a: i32) -> i32 { if cfg!(any(test, feature = \"x\")) { return 36 } match a { [10, 20] => 36, _ => 0 } }".to_vec()),
        ("a.go", b"package a\nfunc F(a, b int) (int, error) {\n\tswitch {\n\tcase a == 10 && b == 20:\n\t\treturn 36, nil\n\t}\n\treturn 0, nil\n}\n".to_vec()),
    ];
    let test = ("src/a.test.js", b"test('x', () => { expect(f(10, 20)).toBe(36); expect(f()).toBe(); });\n".to_vec());
    for (path, after) in cases {
        let cs = ChangeSet {
            files: vec![
                FileChange { path: path.into(), before: Some(Vec::new()), after: Some(after) },
                FileChange { path: test.0.into(), before: Some(test.1.clone()), after: Some(test.1.clone()) },
            ],
        };
        let _ = analyze(&cs);
    }
}
