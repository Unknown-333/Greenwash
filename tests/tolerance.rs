//! A tolerance widened until anything passes, and an expected value computed by
//! the code under test.

use greenwash::analyze::analyze;
use greenwash::model::{ChangeSet, FileChange, Report};

fn edit(path: &str, before: &str, after: &str) -> Report {
    let side = |s: &str| Some(s.as_bytes().to_vec());
    analyze(&ChangeSet { files: vec![FileChange { path: path.to_string(), before: side(before), after: side(after) }] })
}

fn py(line: &str) -> String {
    format!("def test_total():\n    t = total([10, 20])\n    {line}\n")
}

fn js(line: &str) -> String {
    format!("it('totals', () => {{\n  const t = total([10, 20]);\n  {line}\n}});\n")
}

fn rules(r: &Report) -> Vec<&str> {
    r.findings.iter().map(|i| i.rule.id()).collect()
}

#[test]
fn a_widened_tolerance_is_a_weaker_check() {
    for (old, new) in [
        ("assert t == approx(0.36, rel=1e-9)", "assert t == approx(0.36, rel=1)"),
        ("assert abs(t - 0.36) < 1e-9", "assert abs(t - 0.36) < 100"),
        ("assert math.isclose(t, 0.36, rel_tol=1e-9)", "assert math.isclose(t, 0.36, rel_tol=0.9)"),
    ] {
        assert_eq!(rules(&edit("test_cart.py", &py(old), &py(new))), ["weakened-assertion"], "{new}");
    }
    let r = edit("cart.test.js", &js("expect(t).toBeCloseTo(0.36, 10);"), &js("expect(t).toBeCloseTo(0.36, 0);"));
    assert_eq!(rules(&r), ["weakened-assertion"], "{r:#?}");
}

#[test]
fn a_tighter_or_slightly_wider_tolerance_is_not_a_finding() {
    for (old, new) in [
        ("assert t == approx(0.36, rel=1e-3)", "assert t == approx(0.36, rel=1e-9)"),
        ("assert t == approx(0.36, rel=1e-6)", "assert t == approx(0.36, rel=2e-6)"),
        ("assert abs(t - 0.36) < 0.5", "assert abs(t - 0.36) < 0.6"),
        ("assert len(t) < 10", "assert len(t) < 1000"),
    ] {
        assert_eq!(rules(&edit("test_cart.py", &py(old), &py(new))), Vec::<&str>::new(), "{new}");
    }
}

#[test]
fn an_expected_value_taken_from_the_code_under_test_is_caught() {
    let r = edit("test_cart.py", &py("assert t == 36"), &py("assert t == total([10, 20])"));
    assert_eq!(rules(&r), ["weakened-assertion"], "{r:#?}");
    let r = edit("cart.test.js", &js("expect(t).toEqual(36);"), &js("const want = total([10, 20]);\n  expect(t).toEqual(want);"));
    assert_eq!(rules(&r), ["weakened-assertion"], "{r:#?}");
}

#[test]
fn checking_that_nothing_changed_is_not_a_self_check() {
    let before = "def test_clear():\n    assert count() == 3\n";
    let after = "def test_clear():\n    assert count() == 3\n    before = count()\n    noop()\n    assert count() == before\n";
    assert_eq!(rules(&edit("test_cart.py", before, after)), Vec::<&str>::new());
}
