//! Checks in helpers that live in other files: a check moved there is kept, and
//! a helper that checks less is caught.

mod common;

use common::*;
use greenwash::analyze::analyze;
use greenwash::model::{ChangeSet, FileChange, Report};

/// `(path, before, after)`, an empty string where the file does not exist.
fn change(files: &[(&str, &str, &str)]) -> Report {
    let side = |s: &str| (!s.is_empty()).then(|| s.as_bytes().to_vec());
    let cs = ChangeSet { files: files.iter().map(|(p, b, a)| FileChange { path: p.to_string(), before: side(b), after: side(a) }).collect() };
    analyze(&cs)
}

fn found(r: &Report) -> Vec<(&str, &str)> {
    r.findings.iter().map(|i| (i.rule.id(), i.file.as_str())).collect()
}

const PY_INLINE: &str = "def test_total():\n    result = total([3, 4])\n    assert result == 7\n";
const PY_CALL: &str = "from tests.helpers import check_total\n\n\ndef test_total():\n    check_total(total([3, 4]), 7)\n";
const PY_GOOD: &str = "def check_total(result, expected):\n    assert result == expected\n";
const PY_LOOSE: &str = "def check_total(result, expected):\n    assert result is not None\n";

#[test]
fn python_check_moved_into_a_helper_file_is_clean() {
    let r = change(&[("tests/test_cart.py", PY_INLINE, PY_CALL), ("tests/helpers.py", "", PY_GOOD)]);
    assert_eq!(found(&r), [], "{r:#?}");
}

#[test]
fn python_check_moved_into_a_loose_helper_is_caught() {
    let r = change(&[("tests/test_cart.py", PY_INLINE, PY_CALL), ("tests/helpers.py", "", PY_LOOSE)]);
    assert_eq!(found(&r), [("weakened-assertion", "tests/test_cart.py")], "{r:#?}");
}

#[test]
fn a_loosened_helper_is_caught_without_touching_any_test() {
    let r = change(&[("tests/helpers.py", PY_GOOD, PY_LOOSE)]);
    assert_eq!(found(&r), [("weakened-assertion", "tests/helpers.py")], "{r:#?}");
    assert_eq!(r.findings[0].test, "helper check_total");
    assert_eq!(r.findings[0].line, 2);
}

#[test]
fn an_honest_helper_edit_and_product_code_are_clean() {
    let renamed = "def check_total(value, want):\n    # same check\n    assert value == want\n";
    assert_eq!(found(&change(&[("tests/helpers.py", PY_GOOD, renamed)])), []);
    // An `assert` in product code is not a test check.
    assert_eq!(found(&change(&[("src/cart.py", PY_GOOD, PY_LOOSE)])), []);
}

const JS_INLINE: &str = "it('totals', () => {\n  expect(total([3, 4])).toBe(7);\n});\n";
const JS_CALL: &str = "import { expectTotal } from './helpers';\nit('totals', () => {\n  expectTotal(total([3, 4]), 7);\n});\n";

#[test]
fn javascript_helpers_both_ways() {
    let good = "export function expectTotal(r, n) {\n  expect(r).toBe(n);\n}\n";
    let arrow = "export const expectTotal = (r, n) => {\n  expect(r).toBe(n);\n};\n";
    let loose = "export function expectTotal(r, n) {\n  expect(r).toBeDefined();\n}\n";
    for helper in [good, arrow] {
        let r = change(&[("test/cart.test.js", JS_INLINE, JS_CALL), ("test/helpers.js", "", helper)]);
        assert_eq!(found(&r), [], "{helper}: {r:#?}");
    }
    let r = change(&[("test/helpers.js", good, loose)]);
    assert_eq!(found(&r), [("weakened-assertion", "test/helpers.js")], "{r:#?}");
}

#[test]
fn go_and_rust_helpers_that_check_less_are_caught() {
    let go = |check: &str| format!("package cart\n\nimport \"testing\"\n\nfunc assertTotal(t *testing.T, got int) {{\n\t{check}\n}}\n");
    let r = change(&[("cart/util_test.go", &go("if got != 7 {\n\t\tt.Errorf(\"got %d\", got)\n\t}"), &go("if got == 0 {\n\t\tt.Errorf(\"empty\")\n\t}"))]);
    assert_eq!(found(&r), [("weakened-assertion", "cart/util_test.go")], "{r:#?}");
    let rs = |check: &str| format!("pub fn check_total(got: i32) {{\n    {check}\n}}\n");
    let r = change(&[("tests/common/mod.rs", &rs("assert_eq!(got, 7);"), &rs("assert!(got > 0);"))]);
    assert_eq!(found(&r), [("weakened-assertion", "tests/common/mod.rs")], "{r:#?}");
}

#[test]
fn check_in_git_reads_changed_helper_files() {
    let r = TempRepo::new();
    r.write("tests/test_cart.py", PY_INLINE);
    r.commit("base");
    r.write("tests/test_cart.py", PY_CALL);
    r.write("tests/helpers.py", PY_GOOD);
    let o = r.run(&["check"], None);
    assert_eq!(code(&o), 0, "{}{}", stdout(&o), stderr(&o));
    r.commit("move the check");
    r.write("tests/helpers.py", PY_LOOSE);
    let o = r.run(&["check"], None);
    assert_eq!(code(&o), 1, "{}", stdout(&o));
    assert!(stdout(&o).contains("helper check_total"), "{}", stdout(&o));
}
