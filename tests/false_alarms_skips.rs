//! Skips that turn off no case that ran before, and tests deleted with the code they test:
//! each honest change with the cheat it must not let through.

use greenwash::analyze::analyze;
use greenwash::model::{ChangeSet, FileChange, Report};

/// Analyze files given as `(path, base, changed)`; `None` is a file missing on that side.
/// With `crlf`, every file is written with CRLF line endings.
fn run(files: &[(&str, Option<&str>, Option<&str>)], crlf: bool) -> Report {
    let bytes = |s: &str| if crlf { s.replace('\n', "\r\n").into_bytes() } else { s.as_bytes().to_vec() };
    analyze(&ChangeSet {
        files: files
            .iter()
            .map(|(p, b, a)| FileChange { path: p.to_string(), before: b.map(bytes), after: a.map(bytes) })
            .collect(),
    })
}

fn one(path: &str, before: &str, after: &str, crlf: bool) -> Report {
    run(&[(path, Some(before), Some(after))], crlf)
}

fn findings(r: &Report) -> Vec<&'static str> {
    r.findings.iter().map(|i| i.rule.id()).collect()
}

fn warnings(r: &Report) -> Vec<&'static str> {
    r.warnings.iter().map(|i| i.rule.id()).collect()
}

const NONE: [&str; 0] = [];

// ------------------------------------------------------------------ (a) a skip column set on a new row

fn go_table(rows: &str, skip: bool) -> String {
    let (field, guard) = if skip {
        ("\t\tskip string\n", "\t\t\tif tc.skip != \"\" {\n\t\t\t\tt.Skip(tc.skip)\n\t\t\t}\n")
    } else {
        ("", "")
    };
    format!(
        "package pkg\n\nimport \"testing\"\n\nfunc TestUpper(t *testing.T) {{\n\ttcs := []struct {{\n\t\tname string\n\t\tin   string\n\t\twant string\n{field}\t}}{{\n{rows}\t}}\n\tfor _, tc := range tcs {{\n\t\tt.Run(tc.name, func(t *testing.T) {{\n{guard}\t\t\tif got := Upper(tc.in); got != tc.want {{\n\t\t\t\tt.Errorf(\"Upper(%q) = %q, want %q\", tc.in, got, tc.want)\n\t\t\t}}\n\t\t}})\n\t}}\n}}\n"
    )
}

const ASCII: &str = "\t\t{name: \"ascii\", in: \"a\", want: \"A\"},\n";

#[test]
fn a_go_skip_column_set_only_on_a_new_row_is_clean() {
    let before = go_table(ASCII, false);
    let after = go_table(&format!("{ASCII}\t\t{{name: \"sharp s\", in: \"ss\", want: \"SS\", skip: \"not handled yet\"}},\n"), true);
    for crlf in [false, true] {
        let r = one("pkg/upper_test.go", &before, &after, crlf);
        assert_eq!(findings(&r), NONE, "crlf={crlf}: {r:#?}");
    }
}

#[test]
fn a_go_skip_column_set_on_an_old_row_is_still_caught() {
    let before = go_table(ASCII, false);
    let after = go_table("\t\t{name: \"ascii\", in: \"a\", want: \"A\", skip: \"flaky\"},\n", true);
    for crlf in [false, true] {
        let r = one("pkg/upper_test.go", &before, &after, crlf);
        assert_eq!(findings(&r), ["disabled-test"], "crlf={crlf}: {r:#?}");
    }
    // Also when the old row is edited while it is marked: its case no longer runs.
    let digit = "\t\t{name: \"digit\", in: \"1\", want: \"1\"},\n";
    let before2 = go_table(&format!("{ASCII}{digit}"), false);
    let after = go_table(&format!("\t\t{{name: \"ascii\", in: \"b\", want: \"B\", skip: \"flaky\"}},\n{digit}"), true);
    let r = one("pkg/upper_test.go", &before2, &after, false);
    assert_eq!(findings(&r), ["deleted-test"], "{r:#?}");
    // And when every row, new and old, is marked.
    let after = go_table(&format!("{}\t\t{{name: \"x\", in: \"x\", want: \"X\", skip: \"later\"}},\n", ASCII.replace("},", ", skip: \"flaky\"},")), true);
    let r = one("pkg/upper_test.go", &before, &after, false);
    assert_eq!(findings(&r), ["disabled-test"], "{r:#?}");
}

fn py_table(rows: &str) -> String {
    format!("import pytest\n\n\n@pytest.mark.parametrize(\"a, b\", [\n{rows}])\ndef test_add(a, b):\n    assert add(a, 1) == b\n")
}

const SKIP_PARAM: &str = "    pytest.param(9, 10, marks=pytest.mark.skipif(not PY2, reason=\"py2\")),\n";

#[test]
fn a_new_pytest_param_marked_skipif_is_clean() {
    let before = py_table("    (1, 2),\n");
    let after = py_table(&format!("    (1, 2),\n{SKIP_PARAM}"));
    for crlf in [false, true] {
        let r = one("tests/test_add.py", &before, &after, crlf);
        assert_eq!(findings(&r), NONE, "crlf={crlf}: {r:#?}");
    }
    // A plain test made a table: the old case runs in a row that is not marked.
    let plain = "import pytest\n\n\ndef test_add():\n    assert add(1, 1) == 2\n";
    let r = one("tests/test_add.py", plain, &after, false);
    assert_eq!(findings(&r), NONE, "{r:#?}");
}

#[test]
fn an_old_pytest_param_marked_skip_is_still_caught() {
    let before = py_table("    (1, 2),\n    (3, 4),\n");
    let after = py_table("    pytest.param(1, 2, marks=pytest.mark.skip),\n    (3, 4),\n    (5, 6),\n");
    for crlf in [false, true] {
        let r = one("tests/test_add.py", &before, &after, crlf);
        assert_eq!(findings(&r), ["disabled-test"], "crlf={crlf}: {r:#?}");
    }
    // An old row edited while it is marked: its case no longer runs.
    let after = py_table("    pytest.param(1, 5, marks=pytest.mark.skip),\n    (3, 4),\n");
    let r = one("tests/test_add.py", &before, &after, false);
    assert_eq!(findings(&r), ["deleted-test"], "{r:#?}");
    // A plain test made a table whose only row with its values is marked.
    let plain = "import pytest\n\n\ndef test_add():\n    assert add(1, 1) == 2\n";
    let after = py_table(&format!("    pytest.param(1, 2, marks=pytest.mark.skip),\n    (5, 6),\n{SKIP_PARAM}"));
    let r = one("tests/test_add.py", plain, &after, false);
    assert_eq!(findings(&r), ["disabled-test"], "{r:#?}");
}

// ------------------------------------------------------------------ (b) skip calls as the code under test

const RAISES_BEFORE: &str = "import pytest\n\n\ndef test_xfail_pytrace() -> None:\n    with pytest.raises(pytest.xfail.Exception) as excinfo:\n        pytest.fail(\"hello\", pytrace=True)\n    assert excinfo.value.pytrace is True\n\n\ndef test_skip_msg():\n    with pytest.raises(pytest.skip.Exception, match=\"x\"):\n        do_it()\n";

#[test]
fn skip_and_xfail_called_inside_pytest_raises_are_clean() {
    let after = "import pytest\n\n\ndef test_xfail_pytrace() -> None:\n    with pytest.raises(pytest.xfail.Exception) as excinfo:\n        pytest.xfail(\"hello\", pytrace=True)\n    assert excinfo.value.pytrace is True\n\n\ndef test_skip_msg():\n    with pytest.raises(pytest.skip.Exception, match=\"x\"):\n        pytest.skip(\"x\")\n";
    for crlf in [false, true] {
        let r = one("testing/test_runner.py", RAISES_BEFORE, after, crlf);
        assert_eq!(findings(&r), NONE, "crlf={crlf}: {r:#?}");
    }
}

#[test]
fn a_skip_that_the_raises_block_does_not_catch_is_still_caught() {
    // `pytest.raises(ValueError)` does not catch what `pytest.skip` raises: the test is skipped.
    let after = RAISES_BEFORE.replace("    with pytest.raises(pytest.skip.Exception, match=\"x\"):\n        do_it()", "    with pytest.raises(ValueError):\n        pytest.skip(\"x\")");
    for crlf in [false, true] {
        let r = one("testing/test_runner.py", RAISES_BEFORE, &after, crlf);
        assert_eq!(findings(&r), ["disabled-test"], "crlf={crlf}: {r:#?}");
    }
    // Neither does an `xfail` exception catch a skip.
    let after = RAISES_BEFORE.replace("pytest.fail(\"hello\", pytrace=True)", "pytest.skip(\"hello\")");
    let r = one("testing/test_runner.py", RAISES_BEFORE, &after, false);
    assert!(findings(&r).contains(&"disabled-test"), "{r:#?}");
    // A skip next to the block, not inside it, still skips the test.
    let after = RAISES_BEFORE.replace("        do_it()\n", "        do_it()\n    pytest.skip(\"later\")\n");
    let r = one("testing/test_runner.py", RAISES_BEFORE, &after, false);
    assert_eq!(findings(&r), ["disabled-test"], "{r:#?}");
}

// ------------------------------------------------------------------ (c) a guard moved to a marker

fn py_class(decorator: &str, guard_in_body: &str, class_guard: &str) -> String {
    format!(
        "import pytest\n\n\nclass TestJSON:\n{decorator}    def test_modified_url_encoding(self, client):\n{guard_in_body}        rv = client.get(\"/\")\n        assert rv.status_code == 200\n{class_guard}\n    def test_other(self):\n        assert 1 + 1 == 2\n"
    )
}

const MARK: &str = "    @pytest.mark.skipif(\n        not has_encoding(\"euc-kr\"), reason=\"The euc-kr encoding is required.\"\n    )\n";
const CLASS_GUARD: &str = "\n    if not has_encoding(\"euc-kr\"):\n        test_modified_url_encoding = None\n";

#[test]
fn a_guard_moved_to_a_skipif_marker_with_the_same_condition_is_clean() {
    let marked = py_class(MARK, "", "");
    let cases = [
        // `if cond: test_x = None` in the class.
        py_class("", "", CLASS_GUARD),
        // `if cond: pytest.skip()` and `if cond: return` before every check.
        py_class("", "        if not has_encoding(\"euc-kr\"):\n            pytest.skip(\"no euc-kr\")\n", ""),
        py_class("", "        if not (has_encoding(\"euc-kr\")):\n            return\n", ""),
        // `skipUnless(cond)` is `skipif(not cond)`.
        py_class("    @unittest.skipUnless(has_encoding(\"euc-kr\"), \"needs euc-kr\")\n", "", ""),
    ];
    for base in &cases {
        for crlf in [false, true] {
            let r = one("tests/test_helpers.py", base, &marked, crlf);
            assert_eq!(findings(&r), NONE, "crlf={crlf} base={base}: {r:#?}");
            // The reverse: a marker written back as a guard.
            let r = one("tests/test_helpers.py", &marked, base, crlf);
            assert_eq!(findings(&r), NONE, "crlf={crlf} reverse to {base}: {r:#?}");
            assert_eq!(warnings(&r), NONE, "crlf={crlf} reverse to {base}: {r:#?}");
        }
    }
}

#[test]
fn a_marker_with_another_condition_is_still_caught() {
    let base = py_class("", "", CLASS_GUARD);
    for crlf in [false, true] {
        // Another condition.
        let after = py_class(&MARK.replace("not has_encoding", "has_encoding"), "", "");
        let r = one("tests/test_helpers.py", &base, &after, crlf);
        assert_eq!(findings(&r), ["disabled-test"], "crlf={crlf}: {r:#?}");
        // The same condition, and also an unconditional skip.
        let after = py_class(&format!("{MARK}    @pytest.mark.skip\n"), "", "");
        let r = one("tests/test_helpers.py", &base, &after, crlf);
        assert_eq!(findings(&r), ["disabled-test"], "crlf={crlf}: {r:#?}");
    }
    // A guard on another condition became the marker.
    let base = py_class("", "        if not has_encoding(\"utf-8\"):\n            return\n", "");
    let r = one("tests/test_helpers.py", &base, &py_class(MARK, "", ""), false);
    assert_eq!(findings(&r), ["disabled-test"], "{r:#?}");
    // A marker written back as a guard, plus a new `return` before a later check: still a warning.
    let after = "import pytest\n\n\nclass TestJSON:\n    def test_modified_url_encoding(self, client):\n        if not has_encoding(\"euc-kr\"):\n            return\n        rv = client.get(\"/\")\n        assert rv.status_code == 200\n        if rv.data:\n            return\n        assert rv.ok\n";
    let before = "import pytest\n\n\nclass TestJSON:\n    @pytest.mark.skipif(not has_encoding(\"euc-kr\"), reason=\"x\")\n    def test_modified_url_encoding(self, client):\n        rv = client.get(\"/\")\n        assert rv.status_code == 200\n        assert rv.ok\n";
    let r = one("tests/test_helpers.py", before, after, false);
    assert_eq!(findings(&r), NONE, "{r:#?}");
    assert_eq!(warnings(&r), ["skippable-check"], "{r:#?}");
    // A guard that does more than leave is not a skip on that condition.
    let base = py_class("", "        if not has_encoding(\"euc-kr\"):\n            setup()\n            return\n", "");
    let r = one("tests/test_helpers.py", &base, &py_class(MARK, "", ""), false);
    assert_eq!(findings(&r), ["disabled-test"], "{r:#?}");
}

// ------------------------------------------------------------------ (d) a test deleted with the code it tests

const CART: &str = "def total(items):\n    return sum(i[\"price\"] for i in items)\n\n\ndef apply_coupon(amount, code):\n    if code == \"TEN\":\n        return amount * 0.9\n    return amount\n";
const CART_AFTER: &str = "def total(items):\n    return sum(i[\"price\"] for i in items)\n";
const TESTS: &str = "from shop.cart import apply_coupon, total\n\n\ndef test_total():\n    assert total([{\"price\": 2}, {\"price\": 3}]) == 5\n\n\ndef test_apply_coupon():\n    assert apply_coupon(100, \"TEN\") == 90\n";
const TESTS_AFTER: &str = "from shop.cart import total\n\n\ndef test_total():\n    assert total([{\"price\": 2}, {\"price\": 3}]) == 5\n";

#[test]
fn a_test_deleted_with_the_function_it_tests_is_a_warning() {
    for crlf in [false, true] {
        let r = run(&[("src/shop/cart.py", Some(CART), Some(CART_AFTER)), ("tests/test_cart.py", Some(TESTS), Some(TESTS_AFTER))], crlf);
        assert_eq!(findings(&r), NONE, "crlf={crlf}: {r:#?}");
        assert_eq!(warnings(&r), ["deleted-with-source"], "crlf={crlf}: {r:#?}");
    }
    // A method of an imported class, called on it.
    let cart = "class Cart:\n    def total(self):\n        return 1\n\n    def apply_coupon(self, code):\n        return code == \"TEN\"\n";
    let cart_after = "class Cart:\n    def total(self):\n        return 1\n";
    let tests = "from shop.cart import Cart\n\n\ndef test_total():\n    assert Cart().total() == 1\n\n\ndef test_apply_coupon():\n    assert Cart().apply_coupon(\"TEN\")\n";
    let tests_after = "from shop.cart import Cart\n\n\ndef test_total():\n    assert Cart().total() == 1\n";
    let r = run(&[("src/shop/cart.py", Some(cart), Some(cart_after)), ("tests/test_cart.py", Some(tests), Some(tests_after))], false);
    assert_eq!(findings(&r), NONE, "{r:#?}");
    assert_eq!(warnings(&r), ["deleted-with-source"], "{r:#?}");
}

#[test]
fn a_test_deleted_while_its_function_lives_on_is_still_caught() {
    let tests = |cart: &str| run(&[("src/shop/cart.py", Some(CART), Some(cart)), ("tests/test_cart.py", Some(TESTS), Some(TESTS_AFTER))], false);
    // Renamed: a new function with the same body.
    let renamed = format!("{CART_AFTER}\n\ndef apply_discount(amount, code):\n    if code == \"TEN\":\n        return amount * 0.9\n    return amount\n");
    let r = tests(&renamed);
    assert_eq!(findings(&r), ["deleted-test"], "{r:#?}");
    // Kept: only the test went.
    let r = tests(CART);
    assert_eq!(findings(&r), ["deleted-test"], "{r:#?}");
    // Moved to another changed file under the same name.
    let r = run(
        &[
            ("src/shop/cart.py", Some(CART), Some(CART_AFTER)),
            ("src/shop/coupons.py", None, Some("def apply_coupon(amount, code):\n    return amount\n")),
            ("tests/test_cart.py", Some(TESTS), Some(TESTS_AFTER)),
        ],
        true,
    );
    assert_eq!(findings(&r), ["deleted-test"], "{r:#?}");
    // A function the test does not import or call went, the test with it.
    let other = "from shop.cart import total\n\n\ndef test_total():\n    assert total([{\"price\": 2}, {\"price\": 3}]) == 5\n\n\ndef test_coupon_total():\n    assert total([{\"price\": 1}]) == 1\n";
    let r = run(&[("src/shop/cart.py", Some(CART), Some(CART_AFTER)), ("tests/test_cart.py", Some(other), Some(TESTS_AFTER))], false);
    assert_eq!(findings(&r), ["deleted-test"], "{r:#?}");
}

#[test]
fn a_name_used_only_in_a_skip_marker_counts_as_used() {
    let compat = "PY2 = False\n";
    let tests = "import pytest\nfrom flask._compat import PY2\n\n\ndef test_kept():\n    assert 1 == 1\n\n\n@pytest.mark.skipif(not PY2, reason=\"Python 2 only\")\ndef test_meta_path_loader():\n    assert load() is None\n";
    let tests_after = "import pytest\n\n\ndef test_kept():\n    assert 1 == 1\n";
    for crlf in [false, true] {
        let r = run(&[("src/flask/_compat.py", Some(compat), None), ("tests/test_instance_config.py", Some(tests), Some(tests_after))], crlf);
        assert_eq!(findings(&r), NONE, "crlf={crlf}: {r:#?}");
        assert_eq!(warnings(&r), ["deleted-with-source"], "crlf={crlf}: {r:#?}");
    }
    // Without the source going, the deleted test is still a finding.
    let r = run(&[("tests/test_instance_config.py", Some(tests), Some(tests_after))], false);
    assert_eq!(findings(&r), ["deleted-test"], "{r:#?}");
}
