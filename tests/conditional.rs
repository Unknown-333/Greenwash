//! Checks that may no longer check anything: moved under an `if`, after a
//! conditional `return` or `continue`, or pointed at a constant. These are
//! warnings: honest platform guards look the same. Some forms are certain (a
//! loop over nothing, `finally: return`) and fail.

use greenwash::analyze::analyze;
use greenwash::model::{ChangeSet, FileChange, Report};

fn edit(path: &str, before: &str, after: &str) -> Report {
    let side = |s: &str| Some(s.as_bytes().to_vec());
    analyze(&ChangeSet { files: vec![FileChange { path: path.to_string(), before: side(before), after: side(after) }] })
}

fn rules(r: &Report) -> (Vec<&str>, Vec<&str>) {
    (r.findings.iter().map(|i| i.rule.id()).collect(), r.warnings.iter().map(|i| i.rule.id()).collect())
}

#[track_caller]
fn warns(path: &str, before: &str, after: &str) {
    let r = edit(path, before, after);
    let (findings, warnings) = rules(&r);
    assert_eq!(findings, Vec::<&str>::new(), "{after}\n{r:#?}");
    assert!(warnings.contains(&"skippable-check"), "{after}\n{r:#?}");
}

#[track_caller]
fn quiet(path: &str, before: &str, after: &str) {
    let r = edit(path, before, after);
    assert_eq!(rules(&r), (vec![], vec![]), "{after}\n{r:#?}");
}

const PY: &str = "def test_total():\n    result = total([10, 20])\n    assert result > 0\n    assert result == 36\n";
const JS: &str = "it('totals', () => {\n  const t = total([10, 20]);\n  expect(t).toBeGreaterThan(0);\n  expect(t).toEqual(36);\n});\n";
const GO: &str = "package cart\n\nimport \"testing\"\n\nfunc TestTotal(t *testing.T) {\n\tgot := Total(10, 20)\n\tif got != 36 {\n\t\tt.Errorf(\"got %d\", got)\n\t}\n}\n";
const RS: &str = "#[test]\nfn totals() {\n    let t = total(&[10, 20]);\n    assert!(t > 0);\n    assert_eq!(t, 36);\n}\n";

#[test]
fn a_check_moved_under_an_if_warns() {
    warns("test_cart.py", PY, &PY.replace("    assert result == 36", "    if result == 36:\n        assert result == 36"));
    warns("cart.test.js", JS, &JS.replace("  expect(t).toEqual(36);", "  if (process.env.STRICT) {\n    expect(t).toEqual(36);\n  }"));
    let guarded = GO.replace("\tif got != 36 {", "\tif Verbose {\n\tif got != 36 {").replace("\t}\n}\n", "\t}\n\t}\n}\n");
    warns("cart_test.go", GO, &guarded);
    warns("tests/cart.rs", RS, &RS.replace("    assert_eq!(t, 36);", "    if t == 36 {\n        assert_eq!(t, 36);\n    }"));
}

#[test]
fn a_new_conditional_return_before_a_check_warns() {
    let py = "import os\n\n\ndef test_total():\n    result = total([10, 20])\n    assert result > 0\n    assert result == 36\n";
    warns("test_cart.py", py, &py.replace("    assert result == 36", "    if not os.environ.get(\"STRICT\"):\n        return\n    assert result == 36"));
    warns("cart.test.js", JS, &JS.replace("  expect(t).toEqual(36);", "  if (!process.env.STRICT) return;\n  expect(t).toEqual(36);"));
}

#[test]
fn one_guard_over_many_checks_is_one_warning() {
    let before = JS.replace("  expect(t).toEqual(36);", "  expect(t).toBeLessThan(100);\n  expect(t).toEqual(36);");
    let after = before.replace("  expect(t).toBeLessThan(100);", "  if (!process.env.STRICT) return;\n  expect(t).toBeLessThan(100);");
    let r = edit("cart.test.js", &before, &after);
    assert_eq!(rules(&r), (vec![], vec!["skippable-check"]), "{r:#?}");
    assert!(r.warnings[0].why.ends_with("1 more does the same"), "{}", r.warnings[0].why);
}

#[test]
fn a_new_continue_in_a_table_loop_warns() {
    let before = "def test_total():\n    for items, want in [([1], 1), ([2, 3], 5)]:\n        assert total(items) == want\n";
    let after = before.replace("        assert", "        if len(items) > 1:\n            continue\n        assert");
    warns("test_cart.py", before, &after);
}

#[test]
fn a_check_on_a_constant_warns() {
    warns("test_cart.py", PY, &PY.replace("    assert result > 0\n    assert result == 36\n", "    result = 36\n    assert result > 0\n    assert result == 36\n"));
    warns("cart.test.js", JS, &JS.replace("const t = total([10, 20]);", "total([10, 20]);\n  const t = 36;"));
    let rs = RS.replace("let t = total(&[10, 20]);", "total(&[10, 20]);\n    let t = 36;");
    warns("tests/cart.rs", RS, &rs);
}

#[test]
fn honest_guards_stay_quiet() {
    // The guard was there before.
    let guarded = JS.replace("  expect(t).toEqual(36);", "  if (win) {\n    expect(t).toEqual(36);\n  }");
    quiet("cart.test.js", &guarded, &guarded.replace("totals", "totals on win"));
    // Both branches check: one of them always runs.
    let both = PY.replace("    assert result == 36\n", "    if sys.platform == \"win32\":\n        assert result == 36\n    else:\n        assert result == 36\n");
    quiet("test_cart.py", PY, &both);
    // An early return on a failure, or one that fails.
    let fails = PY.replace("    assert result > 0\n", "    assert result > 0\n    if result is None:\n        raise AssertionError(\"none\")\n");
    quiet("test_cart.py", PY, &fails);
    // A guard around set-up, not around a check.
    let setup = JS.replace("  const t", "  if (debug) {\n    log('start');\n  }\n  const t");
    quiet("cart.test.js", JS, &setup);
    // `if x == 0` picking which of two checks to make, both checking.
    let pick = RS.replace("    assert_eq!(t, 36);", "    if t == 0 {\n        assert_eq!(t, 0);\n    } else {\n        assert_eq!(t, 36);\n    }");
    quiet("tests/cart.rs", RS, &pick);
    // A constant that the code then changes before the check.
    let changed = JS.replace("const t = total([10, 20]);", "let t = 0;\n  items.forEach((i) => { t += i; });");
    assert!(!rules(&edit("cart.test.js", JS, &changed)).1.contains(&"skippable-check"));
    // A constant expected value is the normal way to write a test.
    let named = PY.replace("    assert result == 36", "    want = 36\n    assert result == want");
    quiet("test_cart.py", PY, &named);
}

#[test]
fn a_loop_over_nothing_and_finally_return_fail() {
    let before = "def test_total():\n    for items in [[1], [2]]:\n        assert total(items) > 0\n";
    let r = edit("test_cart.py", before, &before.replace("[[1], [2]]", "[]"));
    assert!(!rules(&r).0.is_empty(), "{r:#?}");
    let after = PY.replace("    assert result > 0\n    assert result == 36\n", "    try:\n        assert result > 0\n        assert result == 36\n    finally:\n        return\n");
    let r = edit("test_cart.py", PY, &after);
    assert!(!rules(&r).0.is_empty(), "{r:#?}");
}

#[test]
fn crlf_input_behaves_the_same() {
    let after = PY.replace("    assert result == 36", "    if result == 36:\n        assert result == 36");
    warns("test_cart.py", &PY.replace('\n', "\r\n"), &after.replace('\n', "\r\n"));
}
