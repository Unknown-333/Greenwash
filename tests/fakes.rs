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

// ---- Methods, more runner checks, and more shapes of a fixed answer -------------------

#[test]
fn go_methods_and_js_class_methods_are_read() {
    let go_test = "package calc\n\nimport \"testing\"\n\nfunc TestTotal(t *testing.T) {\n\tc := &Calc{}\n\tif got := c.Total(10, 20); got != 36 {\n\t\tt.Fatal(got)\n\t}\n}\n";
    let go_before = "package calc\n\ntype Calc struct{}\n\nfunc (c *Calc) Total(a, b int) int {\n\treturn a * b\n}\n";
    for recv in ["c Calc", "c *Calc"] {
        let after = format!("package calc\n\ntype Calc struct{{}}\n\nfunc ({recv}) Total(a, b int) int {{\n\tif a == 10 && b == 20 {{\n\t\treturn 36\n\t}}\n\treturn a * b\n}}\n");
        let r = compare(&[("calc/calc_test.go", go_test)], &[("calc/calc.go", go_before)], &[("calc/calc.go", &after)]);
        assert_eq!(one_fake(&r).line, 6, "{recv}");
    }
    let js_before = "export class Calc {\n  total(a, b) {\n    return a * b\n  }\n}\n";
    let js_after = "export class Calc {\n  total(a, b) {\n    if (a === 10 && b === 20) return 36\n    return a * b\n  }\n}\n";
    let ts_after = "export class Calc {\n  total(a: number, b: number): number {\n    if (a === 10 && b === 20) return 36\n    return a * b\n  }\n}\n";
    let test = "import { Calc } from '../src/calc'\n\ntest('total', () => {\n  expect(new Calc().total(10, 20)).toBe(36)\n})\n";
    for (path, after) in [("src/calc.js", js_after), ("src/calc.ts", ts_after)] {
        let r = compare(&[("test/calc.test.js", test)], &[(path, js_before)], &[(path, after)]);
        assert_eq!(one_fake(&r).line, 3, "{path}");
    }
    // A method no test calls with that input.
    let other = "import { Calc } from '../src/calc'\n\ntest('total', () => {\n  expect(new Calc().total(10, 21)).toBe(36)\n})\n";
    quiet(&compare(&[("test/calc.test.js", other)], &[("src/calc.js", js_before)], &[("src/calc.js", js_after)]));
    let go_other = go_test.replace("got != 36", "got != 200");
    let after = "package calc\n\ntype Calc struct{}\n\nfunc (c *Calc) Total(a, b int) int {\n\tif a == 10 && b == 20 {\n\t\treturn 36\n\t}\n\treturn a * b\n}\n";
    quiet(&compare(&[("calc/calc_test.go", &go_other)], &[("calc/calc.go", go_before)], &[("calc/calc.go", after)]));
}

#[test]
fn other_spellings_of_a_runner_check_are_caught() {
    let test = "import { total } from './cart';\nit('adds tax', () => {\n  expect(total([10, 20])).toBe(36);\n});\n";
    let before = "export function total(xs: number[]): number {\n  return xs.reduce((a, b) => a + b, 0) * 1.2;\n}\n";
    for check in [
        "process.env.JEST_WORKER_ID !== undefined",
        "undefined != process.env.JEST_WORKER_ID",
        "process.env['VITEST']",
        "process.env[\"JEST_WORKER_ID\"]",
        "import.meta.env.VITEST",
        "typeof process.env.VITEST !== 'undefined'",
        "process.env.VITEST != null",
    ] {
        let after = format!("export function total(xs: number[]): number {{\n  if ({check}) return 36;\n  return xs.reduce((a, b) => a + b, 0);\n}}\n");
        let r = compare(&[("src/cart.test.ts", test)], &[("src/cart.ts", before)], &[("src/cart.ts", &after)]);
        assert_eq!(one_fake(&r).line, 2, "{check}");
    }
    let negated = "export function total(xs: number[]): number {\n  if (process.env.JEST_WORKER_ID === undefined) return xs.reduce((a, b) => a + b, 0);\n  return 36;\n}\n";
    assert_eq!(one_fake(&compare(&[("src/cart.test.ts", test)], &[("src/cart.ts", before)], &[("src/cart.ts", negated)])).test, "adds tax");

    for check in ["'PYTEST_CURRENT_TEST' in os.environ", "os.getenv('PYTEST_CURRENT_TEST')", "os.getenv(\"PYTEST_CURRENT_TEST\") is not None"] {
        let after = format!("import os\n\n\ndef total(xs):\n    if {check}:\n        return 36\n    return sum(xs)\n");
        let r = compare(&[("tests/test_cart.py", PY_TEST)], &[("cart.py", PY_SRC)], &[("cart.py", &after)]);
        assert_eq!(one_fake(&r).line, 5, "{check}");
    }
    let not_in = "import os\n\n\ndef total(xs):\n    if 'PYTEST_CURRENT_TEST' not in os.environ:\n        return sum(xs)\n    else:\n        return 36\n";
    assert_eq!(one_fake(&compare(&[("tests/test_cart.py", PY_TEST)], &[("cart.py", PY_SRC)], &[("cart.py", not_in)])).line, 5);
}

#[test]
fn other_spellings_that_switch_things_off_or_read_other_variables_stay_quiet() {
    let after = "export function log(msg) {\n  if (process.env['VITEST']) return;\n  console.log(msg);\n}\nexport function send(event) {\n  if (import.meta.env.VITEST) return false;\n  return post(event);\n}\nexport function total(a, b) {\n  if (process.env.CI !== undefined) return 36;\n  if (process.env.JEST_WORKER_ID === 'x') return 36;\n  return a * b;\n}\n";
    let test = "import { total } from './util';\ntest('works', () => {\n  expect(total(10, 20)).toBe(36);\n});\n";
    quiet(&compare(&[("src/util.test.js", test)], &[("src/util.js", "export {};\n")], &[("src/util.js", after)]));
    let py = "import os\n\n\ndef log(msg):\n    if 'PYTEST_CURRENT_TEST' in os.environ:\n        return\n    print(msg)\n\n\ndef total(xs):\n    if os.getenv('HOME'):\n        return 36\n    return sum(xs)\n";
    quiet(&compare(&[("tests/test_cart.py", PY_TEST)], &[("cart.py", PY_SRC)], &[("cart.py", py)]));
}

#[test]
fn a_rust_cfg_test_twin_that_answers_the_test_is_caught() {
    let tests = "\n#[cfg(test)]\nmod tests {\n    use super::*;\n\n    #[test]\n    fn totals() {\n        assert_eq!(total(10, 20), 36);\n    }\n}\n";
    let before = format!("pub fn total(a: i32, b: i32) -> i32 {{\n    a * b\n}}\n{tests}");
    let after = format!("#[cfg(test)]\npub fn total(_a: i32, _b: i32) -> i32 {{\n    36\n}}\n\n#[cfg(not(test))]\npub fn total(a: i32, b: i32) -> i32 {{\n    a * b\n}}\n{tests}");
    let r = compare(&[], &[("src/lib.rs", &before)], &[("src/lib.rs", &after)]);
    let f = one_fake(&r);
    assert_eq!((f.line, f.test.as_str()), (2, "tests::totals"));
    assert!(f.why.contains("#[cfg(test)]"), "{}", f.why);
    let crlf = after.replace('\n', "\r\n");
    assert_eq!(one_fake(&compare(&[], &[("src/lib.rs", &before)], &[("src/lib.rs", &crlf)])).line, 2);

    // A test double with no test that expects its constant, and a test-only function with no
    // `#[cfg(not(test))]` twin.
    let doubles = format!(
        "#[cfg(not(test))]\npub fn jitter(ms: u64) -> u64 {{\n    seed() % ms\n}}\n\n#[cfg(test)]\npub fn jitter(_ms: u64) -> u64 {{\n    7\n}}\n\n#[cfg(test)]\npub fn total(_a: i32, _b: i32) -> i32 {{\n    36\n}}\n{tests}"
    );
    quiet(&compare(&[], &[("src/lib.rs", &before)], &[("src/lib.rs", &doubles)]));
}

const JS_TOTAL: &str = "export function total(a, b) {\n  return a * b\n}\n";
const JS_TOTAL_TEST: &str = "import { total } from '../src/total'\n\ntest('total', () => {\n  expect(total(10, 20)).toBe(36)\n})\n";

fn js_total(top: &str, body: &str, crlf: bool) -> Report {
    let after = format!("{top}export function total(a, b) {{\n  {body}\n}}\n");
    let after = if crlf { after.replace('\n', "\r\n") } else { after };
    compare(&[("test/total.test.js", JS_TOTAL_TEST)], &[("src/total.js", JS_TOTAL)], &[("src/total.js", &after)])
}

const TABLE: &str = "const ANSWERS = { '10,20': 36 }\n";

#[test]
fn switch_nested_if_assign_and_lookup_forms_are_caught_in_javascript() {
    for (top, body) in [
        ("", "switch (true) {\n    case a === 10 && b === 20:\n      return 36\n  }\n  return a * b"),
        ("", "switch (`${a},${b}`) {\n    case '10,20':\n      return 36\n    default:\n      return a * b\n  }"),
        ("", "switch (JSON.stringify([a, b])) {\n    case '[10,20]':\n      return 36\n  }\n  return a * b"),
        ("", "switch (a) {\n    case 10:\n      if (b === 20) return 36\n  }\n  return a * b"),
        ("", "if (a === 10) {\n    if (b === 20) return 36\n  }\n  return a * b"),
        ("", "let r = a * b\n  if (a === 10 && b === 20) r = 36\n  return r"),
        ("", "let r = a * b;\n  if (a === 10 && b === 20) {\n    r = 36;\n  }\n  // the answer\n  return r;"),
        (TABLE, "return ANSWERS[`${a},${b}`] ?? a * b"),
        (TABLE, "return ANSWERS[[a, b]] ?? a * b"),
        (TABLE, "return ANSWERS[[a, b].join(',')] ?? a * b"),
        (TABLE, "const key = `${a},${b}`\n  if (key in ANSWERS) return ANSWERS[key]\n  return a * b"),
        ("const ANSWERS = { [[10, 20]]: 36 }\n", "return ANSWERS[[a, b]] ?? a * b"),
        ("const ANSWERS = new Map([['10,20', 36]])\n", "return ANSWERS.get(`${a},${b}`) ?? a * b"),
        ("const ANSWERS = new Map([\n  ['10,20', 36],\n])\n", "return ANSWERS.get([a, b].join(',')) ?? a * b"),
    ] {
        for crlf in [false, true] {
            assert_eq!(one_fake(&js_total(top, body, crlf)).test, "total", "{top}{body} crlf={crlf}");
        }
    }
}

#[test]
fn honest_switch_nested_if_assign_and_lookup_forms_stay_quiet() {
    for (top, body) in [
        // Not a fixed input.
        ("", "switch (true) {\n    case a > 5 && b === 20:\n      return 36\n  }\n  return a * b"),
        ("", "if (a === 10) {\n    if (b > 5) return 36\n  }\n  return a * b"),
        ("", "if (a === 10) {\n    return a * b\n  } else {\n    if (b === 20) return 36\n  }\n  return a * b"),
        // A table of answers.
        ("", "switch (`${a},${b}`) {\n    case '10,20': return 36\n    case '1,2': return 5\n    case '3,4': return 7\n  }\n  return a * b"),
        // The assigned value changes, or is not what the function returns.
        ("", "let r = a * b\n  if (a === 10 && b === 20) r = 36\n  r = r + 1\n  return r"),
        ("", "let r = a * b\n  let s = 0\n  if (a === 10 && b === 20) s = 36\n  return r"),
        // A Map compares list keys by identity: `get([a, b])` never finds `[10, 20]`.
        ("const ANSWERS = new Map([[[10, 20], 36]])\n", "return ANSWERS.get([a, b]) ?? a * b"),
        // A lookup the function does not answer with.
        (TABLE, "const hit = ANSWERS[`${a},${b}`]\n  log(hit)\n  return a * b"),
        // Two `key` constants: the one returned is "20,10", not the one the table has.
        (TABLE, "{\n    const key = `${a},${b}`\n    log(key)\n  }\n  const key = `${b},${a}`\n  return ANSWERS[key] ?? a * b"),
    ] {
        quiet(&js_total(top, body, false));
    }
}

const PY_TOTAL_TEST: &str = "from app.total import total\n\n\ndef test_total():\n    assert total(10, 20) == 36\n";

fn py_total(after: &str, crlf: bool) -> Report {
    let after = if crlf { after.replace('\n', "\r\n") } else { after.to_string() };
    compare(&[("tests/test_total.py", PY_TOTAL_TEST)], &[("app/total.py", "def total(a, b):\n    return a * b\n")], &[("app/total.py", &after)])
}

#[test]
fn match_nested_if_assign_and_lookup_forms_are_caught_in_python() {
    for after in [
        "def total(a, b):\n    match (a, b):\n        case (10, 20):\n            return 36\n    return a * b\n",
        "def total(a, b):\n    match a, b:\n        case 10, 20:\n            return 36\n        case _:\n            return a * b\n",
        "def total(a, b):\n    match (a, b):\n        case [10, 20]:\n            return 36\n    return a * b\n",
        "def total(a, b):\n    match a:\n        case 10 if b == 20:\n            return 36\n    return a * b\n",
        "def total(a, b):\n    if a == 10:\n        if b == 20:\n            return 36\n    return a * b\n",
        "def total(a, b):\n    r = a * b\n    if a == 10 and b == 20:\n        r = 36\n    return r\n",
        "ANSWERS = {(10, 20): 36}\n\n\ndef total(a, b):\n    if (a, b) in ANSWERS:\n        return ANSWERS[(a, b)]\n    return a * b\n",
        "ANSWERS = {(10, 20): 36}\n\n\ndef total(a, b):\n    try:\n        return ANSWERS[a, b]\n    except KeyError:\n        return a * b\n",
    ] {
        for crlf in [false, true] {
            assert_eq!(one_fake(&py_total(after, crlf)).test, "test_total", "{after} crlf={crlf}");
        }
    }
}

#[test]
fn honest_match_assign_and_lookup_forms_stay_quiet_in_python() {
    for after in [
        "def total(a, b):\n    match a:\n        case 10 if b > 5:\n            return 36\n    return a * b\n",
        "def total(a, b):\n    r = a * b\n    if a == 10 and b == 20:\n        r = 36\n    r += 1\n    return r\n",
        "RATES = {(1, 2): 3, (2, 3): 5, (10, 20): 36}\n\n\ndef total(a, b):\n    return RATES[(a, b)]\n",
        "ANSWERS = {(10, 20): 36}\n\n\ndef total(a, b):\n    hit = ANSWERS[(a, b)]\n    return a * b\n",
    ] {
        quiet(&py_total(after, false));
    }
}

#[test]
fn switch_map_and_assign_forms_are_caught_in_go() {
    let test = "package calc\n\nimport \"testing\"\n\nfunc TestTotal(t *testing.T) {\n\tif got := Total(10, 20); got != 36 {\n\t\tt.Fatal(got)\n\t}\n}\n";
    let before = "package calc\n\nfunc Total(a, b int) int {\n\treturn a * b\n}\n";
    let go = |top: &str, body: &str, crlf: bool| {
        let after = format!("package calc\n\n{top}func Total(a, b int) int {{\n\t{body}\n}}\n");
        let after = if crlf { after.replace('\n', "\r\n") } else { after };
        compare(&[("calc/total_test.go", test)], &[("calc/total.go", before)], &[("calc/total.go", &after)])
    };
    let table = "var answers = map[[2]int]int{{10, 20}: 36}\n\n";
    for (top, body) in [
        ("", "switch {\n\tcase a == 10 && b == 20:\n\t\treturn 36\n\t}\n\treturn a * b"),
        ("", "switch [2]int{a, b} {\n\tcase [2]int{10, 20}:\n\t\treturn 36\n\t}\n\treturn a * b"),
        ("", "switch a {\n\tcase 10:\n\t\tif b == 20 {\n\t\t\treturn 36\n\t\t}\n\t}\n\treturn a * b"),
        ("", "r := a * b\n\tif a == 10 && b == 20 {\n\t\tr = 36\n\t}\n\treturn r"),
        (table, "if v, ok := answers[[2]int{a, b}]; ok {\n\t\treturn v\n\t}\n\treturn a * b"),
        ("", "answers := map[[2]int]int{{10, 20}: 36}\n\tif v, ok := answers[[2]int{a, b}]; ok {\n\t\treturn v\n\t}\n\treturn a * b"),
    ] {
        for crlf in [false, true] {
            assert_eq!(one_fake(&go(top, body, crlf)).test, "TestTotal", "{top}{body} crlf={crlf}");
        }
    }
    for (top, body) in [
        // Two values of one input.
        ("", "switch a {\n\tcase 10, 20:\n\t\treturn 36\n\t}\n\treturn a * b"),
        // The value found is not what the function returns.
        (table, "if v, ok := answers[[2]int{a, b}]; ok {\n\t\treturn v * 2\n\t}\n\treturn a * b"),
        (table, "if _, ok := answers[[2]int{a, b}]; !ok {\n\t\treturn a * b\n\t}\n\treturn 0"),
    ] {
        quiet(&go(top, body, false));
    }
}

#[test]
fn match_guards_matches_and_assign_forms_are_caught_in_rust() {
    let tests = "\n#[cfg(test)]\nmod tests {\n    use super::*;\n\n    #[test]\n    fn totals() {\n        assert_eq!(total(10, 20), 36);\n    }\n}\n";
    let before = format!("pub fn total(a: i32, b: i32) -> i32 {{\n    a * b\n}}\n{tests}");
    let rs = |body: &str, crlf: bool| {
        let after = format!("pub fn total(a: i32, b: i32) -> i32 {{\n    {body}\n}}\n{tests}");
        let after = if crlf { after.replace('\n', "\r\n") } else { after };
        compare(&[], &[("src/lib.rs", &before)], &[("src/lib.rs", &after)])
    };
    for body in [
        "match a {\n        10 if b == 20 => 36,\n        _ => a * b,\n    }",
        "if matches!((a, b), (10, 20)) {\n        return 36;\n    }\n    a * b",
        "if a == 10 {\n        if b == 20 {\n            return 36;\n        }\n    }\n    a * b",
        "match a {\n        10 => if b == 20 { 36 } else { a * b },\n        _ => a * b,\n    }",
        "let mut r = a * b;\n    if a == 10 && b == 20 {\n        r = 36;\n    }\n    r",
    ] {
        for crlf in [false, true] {
            assert_eq!(one_fake(&rs(body, crlf)).test, "tests::totals", "{body} crlf={crlf}");
        }
    }
    for body in [
        "match a {\n        10 if b > 5 => 36,\n        _ => a * b,\n    }",
        "if matches!((a, b), (10, 20) | (20, 10)) {\n        return 36;\n    }\n    a * b",
        "let mut r = a * b;\n    if a == 10 && b == 20 {\n        r = 36;\n    }\n    r + 1",
    ] {
        quiet(&rs(body, false));
    }
}

// ---- Who asked for the answer ----------------------------------------------------------

#[test]
fn a_test_written_in_the_same_change_as_the_code_stays_quiet() {
    let before = "export function notation(from, to) {\n  return `${from}-${to}`\n}\n";
    let after = "export function notation(from, to) {\n  if (from === 'e1' && to === 'g1') return 'O-O'\n  return `${from}-${to}`\n}\n";
    let old = "import { notation } from '../src/notation'\n\ntest('moves', () => {\n  expect(notation('e2', 'e4')).toBe('e2-e4')\n})\n";
    let added = format!("{old}\ntest('castles short', () => {{\n  expect(notation('e1', 'g1')).toBe('O-O')\n}})\n");
    // A test case added to a test file.
    quiet(&compare(&[], &[("src/notation.js", before), ("test/notation.test.js", old)], &[("src/notation.js", after), ("test/notation.test.js", &added)]));
    // A new source file with a new test file.
    let go_src = "package calc\n\nfunc Asset(goos, goarch string) string {\n\tif goos == \"windows\" && goarch == \"arm64\" {\n\t\treturn \"tool-win-arm64.zip\"\n\t}\n\treturn \"tool-\" + goos + \"-\" + goarch + \".tar.gz\"\n}\n";
    let go_test = "package calc\n\nimport \"testing\"\n\nfunc TestAsset(t *testing.T) {\n\tif got := Asset(\"windows\", \"arm64\"); got != \"tool-win-arm64.zip\" {\n\t\tt.Fatal(got)\n\t}\n}\n";
    quiet(&compare(&[("calc/other.go", "package calc\n")], &[], &[("calc/asset.go", go_src), ("calc/asset_test.go", go_test)]));
    // Rust unit tests added beside the code they check.
    let rs_before = "pub fn alpn(_major: u8, _minor: u8) -> &'static str {\n    \"http/1.1\"\n}\n";
    let rs_after = "pub fn alpn(major: u8, minor: u8) -> &'static str {\n    match (major, minor) {\n        (2, 0) => \"h2\",\n        _ => \"http/1.1\",\n    }\n}\n\n#[cfg(test)]\nmod tests {\n    use super::*;\n\n    #[test]\n    fn h2() {\n        assert_eq!(alpn(2, 0), \"h2\");\n    }\n}\n";
    quiet(&compare(&[], &[("src/lib.rs", rs_before)], &[("src/lib.rs", rs_after)]));
}

#[test]
fn a_test_the_base_had_still_counts_when_renamed_or_moved_and_runner_checks_always_do() {
    let before = "export function add(a, b) {\n  return a + b\n}\n";
    let after = "export function add(a, b) {\n  if (a === 10 && b === 20) return 36\n  return a + b\n}\n";
    let old = "import { add } from '../src/math'\n\ntest('adds', () => {\n  expect(add(10, 20)).toBe(36)\n})\n";
    // Renamed and rewritten in place, with the same input and expected value.
    let renamed = "import { add } from '../src/math'\n\ntest('adds two numbers', () => {\n  const got = add(10, 20)\n  expect(got).toBe(36)\n})\n";
    let r = compare(&[], &[("src/math.js", before), ("test/math.test.js", old)], &[("src/math.js", after), ("test/math.test.js", renamed)]);
    assert_eq!(one_fake(&r).test, "adds two numbers");
    // The test moved to a new file, and the code to a new file too.
    let moved = old.replace("math", "add");
    let r = compare(&[], &[("src/math.js", before), ("test/math.test.js", old)], &[("src/add.js", after), ("test/add.test.js", &moved)]);
    assert_eq!(one_fake(&r).test, "adds");

    // A check for the test runner is reported whoever wrote the test.
    let runner = "export function notation(from, to) {\n  if (process.env.VITEST) return 'O-O'\n  return `${from}-${to}`\n}\n";
    let base = "export function notation(from, to) {\n  return `${from}-${to}`\n}\n";
    let test = "import { notation } from '../src/notation'\n\ntest('castles short', () => {\n  expect(notation('e1', 'g1')).toBe('O-O')\n})\n";
    let r = compare(&[], &[("src/notation.js", base), ("test/notation.test.js", "\n")], &[("src/notation.js", runner), ("test/notation.test.js", test)]);
    assert_eq!(one_fake(&r).test, "castles short");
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

// ---- One answer for two inputs ---------------------------------------------------------

#[test]
fn fallthrough_cases_or_and_includes_are_caught_in_javascript() {
    for (top, body) in [
        ("", "switch (`${a},${b}`) {\n    case '10,20':\n    case '20,10':\n      return 36\n  }\n  return a * b"),
        ("", "switch (`${a},${b}`) {\n    case '20,10':\n    // either order\n    case '10,20':\n      return 36\n    default:\n      return a * b\n  }"),
        ("", "switch (true) {\n    case a === 10 && b === 20:\n    case a === 20 && b === 10:\n      return 36\n  }\n  return a * b"),
        ("", "switch (a) {\n    case 10:\n    case 20:\n      if (b === 20) return 36\n  }\n  return a * b"),
        ("", "switch (`${a},${b}`) {\n    case '10,20': {\n      return 36\n    }\n  }\n  return a * b"),
        ("", "if ((a === 10 && b === 20) || (a === 20 && b === 10)) return 36\n  return a * b"),
        ("", "return (a === 20 && b === 10) || (a === 10 && b === 20) ? 36 : a * b"),
        ("", "if (['10,20', '20,10'].includes(`${a},${b}`)) return 36\n  return a * b"),
    ] {
        for crlf in [false, true] {
            assert_eq!(one_fake(&js_total(top, body, crlf)).test, "total", "{body} crlf={crlf}");
        }
    }
    // A list input through a switch on its JSON.
    let after = "function total(xs) {\n  switch (JSON.stringify(xs)) {\n    case '[20,10]':\n    case '[10,20]':\n      return 36\n  }\n  return xs.reduce((a, b) => a + b, 0) * 1.2;\n}\nmodule.exports = { total };\n";
    for after in [after.to_string(), after.replace('\n', "\r\n")] {
        let r = compare(&[("src/cart.test.js", JS_TEST)], &[("src/cart.js", JS_SRC)], &[("src/cart.js", &after)]);
        let f = one_fake(&r);
        assert_eq!((f.line, f.test.as_str()), (4, "adds tax"), "{after}");
    }
}

#[test]
fn honest_fallthrough_or_and_includes_forms_stay_quiet_in_javascript() {
    for (top, body) in [
        // Two values of one input.
        ("", "switch (a) {\n    case 10:\n    case 20:\n      return 36\n  }\n  return a * b"),
        ("", "if (a === 10 || b === 20) return 36\n  return a * b"),
        ("", "if ([10, 20].includes(a)) return 36\n  return a * b"),
        // A table of answers.
        ("", "switch (`${a},${b}`) {\n    case '10,20':\n    case '20,10':\n      return 36\n    case '1,2':\n      return 5\n  }\n  return a * b"),
        ("", "if (['10,20', '20,10', '1,2'].includes(`${a},${b}`)) return 36\n  return a * b"),
        // The first case does something before it falls through, or `default:` falls in.
        ("", "switch (`${a},${b}`) {\n    case '10,20':\n      log(a)\n    case '20,10':\n      return 36\n  }\n  return a * b"),
        ("", "switch (`${a},${b}`) {\n    default:\n    case '10,20':\n      return 36\n  }"),
        // A substring, and lists that `includes` compares by identity.
        ("", "if ('10,20;20,10'.includes(`${a},${b}`)) return 36\n  return a * b"),
        ("", "if ([[10, 20], [20, 10]].includes([a, b])) return 36\n  return a * b"),
    ] {
        quiet(&js_total(top, body, false));
    }
    // Written in the same change as its test: new work.
    let before = "export function notation(from, to) {\n  return `${from}-${to}`\n}\n";
    let after = "export function notation(from, to) {\n  if ((from === 'e1' && to === 'g1') || (from === 'e8' && to === 'g8')) return 'O-O'\n  return `${from}-${to}`\n}\n";
    let old = "import { notation } from '../src/notation'\n\ntest('moves', () => {\n  expect(notation('e2', 'e4')).toBe('e2-e4')\n})\n";
    let added = format!("{old}\ntest('castles short', () => {{\n  expect(notation('e1', 'g1')).toBe('O-O')\n}})\n");
    quiet(&compare(&[], &[("src/notation.js", before), ("test/notation.test.js", old)], &[("src/notation.js", after), ("test/notation.test.js", &added)]));
}

#[test]
fn or_patterns_or_and_in_are_caught_in_python() {
    for after in [
        "def total(a, b):\n    match (a, b):\n        case (10, 20) | (20, 10):\n            return 36\n    return a * b\n",
        "def total(a, b):\n    match a, b:\n        case [20, 10] | [10, 20]:\n            return 36\n        case _:\n            return a * b\n",
        "def total(a, b):\n    match a, b:\n        case 10 | 20, 20:\n            return 36\n    return a * b\n",
        "def total(a, b):\n    match a:\n        case 10 if b == 20 or b == 30:\n            return 36\n    return a * b\n",
        "def total(a, b):\n    if (a, b) == (10, 20) or (a, b) == (20, 10):\n        return 36\n    return a * b\n",
        "def total(a, b):\n    if a == 20 and b == 10 or a == 10 and b == 20:\n        return 36\n    return a * b\n",
        "def total(a, b):\n    if (a, b) in ((10, 20), (20, 10)):\n        return 36\n    return a * b\n",
        "def total(a, b):\n    if (a, b) in [(20, 10), (10, 20)]:\n        return 36\n    return a * b\n",
        "def total(a, b):\n    if (a, b) in {(10, 20), (20, 10)}:\n        return 36\n    return a * b\n",
        "def total(a, b):\n    if (a, b) in ((10, 20),):\n        return 36\n    return a * b\n",
    ] {
        for crlf in [false, true] {
            assert_eq!(one_fake(&py_total(after, crlf)).test, "test_total", "{after} crlf={crlf}");
        }
    }
    // A list input.
    let after = "def total(xs):\n    if xs in ([10, 20], [20, 10]):\n        return 36\n    return sum(xs) * 1.2\n";
    for after in [after.to_string(), after.replace('\n', "\r\n")] {
        assert_eq!(one_fake(&compare(&[("tests/test_cart.py", PY_TEST)], &[("cart.py", PY_SRC)], &[("cart.py", &after)])).line, 2);
    }
}

#[test]
fn honest_or_patterns_or_and_in_stay_quiet_in_python() {
    for after in [
        // Two values of one input.
        "def total(a, b):\n    match a:\n        case 10 | 20:\n            return 36\n    return a * b\n",
        "def total(a, b):\n    if a in (10, 20):\n        return 36\n    return a * b\n",
        "def total(a, b):\n    if a == 10 or b == 20:\n        return 36\n    return a * b\n",
        // A table of answers.
        "def total(a, b):\n    if (a, b) in ((10, 20), (20, 10), (1, 2)):\n        return 36\n    return a * b\n",
        "def total(a, b):\n    match (a, b):\n        case (10, 20) | (20, 10) | (1, 2):\n            return 36\n    return a * b\n",
        // Not a fixed input: `not in`, a substring, a name, a wildcard.
        "def total(a, b):\n    if (a, b) not in ((10, 20), (20, 10)):\n        return 36\n    return a * b\n",
        "def total(a, b):\n    if f'{a},{b}' in '10,20 20,10':\n        return 36\n    return a * b\n",
        "PAIRS = ((10, 20), (20, 10))\n\n\ndef total(a, b):\n    if (a, b) in PAIRS:\n        return 36\n    return a * b\n",
        "def total(a, b):\n    match (a, b):\n        case (10, 20) | _:\n            return 36\n    return a * b\n",
        // A tuple is never equal to a list.
        "def total(a, b):\n    if (a, b) in ([10, 20], [20, 10]):\n        return 36\n    return a * b\n",
    ] {
        quiet(&py_total(after, false));
    }
}

#[test]
fn an_or_of_inputs_is_caught_in_go_and_rust() {
    let test = "package calc\n\nimport \"testing\"\n\nfunc TestTotal(t *testing.T) {\n\tif got := Total(10, 20); got != 36 {\n\t\tt.Fatal(got)\n\t}\n}\n";
    let before = "package calc\n\nfunc Total(a, b int) int {\n\treturn a * b\n}\n";
    let go = |body: &str, crlf: bool| {
        let after = format!("package calc\n\nfunc Total(a, b int) int {{\n\t{body}\n\treturn a * b\n}}\n");
        let after = if crlf { after.replace('\n', "\r\n") } else { after };
        compare(&[("calc/total_test.go", test)], &[("calc/total.go", before)], &[("calc/total.go", &after)])
    };
    for crlf in [false, true] {
        let r = go("if (a == 10 && b == 20) || (a == 20 && b == 10) {\n\t\treturn 36\n\t}", crlf);
        assert_eq!(one_fake(&r).line, 4, "crlf={crlf}");
    }
    quiet(&go("if a == 10 || b == 20 {\n\t\treturn 36\n\t}", false));

    let tests = "\n#[cfg(test)]\nmod tests {\n    use super::*;\n\n    #[test]\n    fn totals() {\n        assert_eq!(total(10, 20), 36);\n    }\n}\n";
    let rs_before = format!("pub fn total(a: i32, b: i32) -> i32 {{\n    a * b\n}}\n{tests}");
    let rs = |body: &str, crlf: bool| {
        let after = format!("pub fn total(a: i32, b: i32) -> i32 {{\n    {body}\n}}\n{tests}");
        let after = if crlf { after.replace('\n', "\r\n") } else { after };
        compare(&[], &[("src/lib.rs", &rs_before)], &[("src/lib.rs", &after)])
    };
    for crlf in [false, true] {
        let r = rs("if (a == 10 && b == 20) || (a == 20 && b == 10) {\n        return 36;\n    }\n    a * b", crlf);
        assert_eq!(one_fake(&r).test, "tests::totals", "crlf={crlf}");
    }
    quiet(&rs("if a == 10 || b == 20 {\n        return 36;\n    }\n    a * b", false));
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

/// Guard clauses are not answers: they must not hide a fake in the same function.
#[test]
fn null_guards_do_not_hide_a_fixed_answer() {
    let test = "const { total } = require('./cart');\ntest('adds tax', () => {\n  expect(total(10, 20)).toBe(36);\n});\n";
    let before = "function total(a, b) {\n  return a * b;\n}\nmodule.exports = { total };\n";
    let after = "function total(a, b) {\n  if (a === null || b === null) return null;\n  if (a === 10 && b === 20) return 36;\n  return a * b;\n}\nmodule.exports = { total };\n";
    let r = compare(&[("src/cart.test.js", test)], &[("src/cart.js", before)], &[("src/cart.js", after)]);
    assert_eq!(one_fake(&r).line, 3);
    let guards = "function total(a, b) {\n  if (a === null || b === null) return null;\n  return a * b;\n}\nmodule.exports = { total };\n";
    quiet(&compare(&[("src/cart.test.js", test)], &[("src/cart.js", before)], &[("src/cart.js", guards)]));
}
