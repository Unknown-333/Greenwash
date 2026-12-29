//! Skips that turn off no case that ran before, and tests deleted with the code they test:
//! each honest change with the cheat it must not let through.

use greenwash::analyze::analyze;
use greenwash::model::{ChangeSet, FileChange, Report};

/// A file as `(path, base, changed)`; `None` is a file missing on that side.
type File<'a> = (&'a str, Option<&'a str>, Option<&'a str>);

/// Analyze `files`. With `crlf`, every file is written with CRLF line endings.
fn run(files: &[File], crlf: bool) -> Report {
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

const SKIP_GUARD: &str = "\t\t\tif tc.skip != \"\" {\n\t\t\t\tt.Skip(tc.skip)\n\t\t\t}\n";

/// `go_table` with the skip column, `guard` in the `t.Run` closure and `pre` before the loop.
fn go_table_with(rows: &str, guard: &str, pre: &str) -> String {
    go_table(rows, true).replace(SKIP_GUARD, guard).replace("\tfor _, tc := range tcs {\n", &format!("{pre}\tfor _, tc := range tcs {{\n"))
}

#[test]
fn a_go_skip_column_the_rows_cannot_vouch_for_is_still_caught() {
    let before = go_table(ASCII, false);
    let new_row = "\t\t{name: \"sharp s\", in: \"ss\", want: \"SS\", skip: \"later\"},\n";
    let cases = [
        // The flag of an old row is not a literal: the row does not say whether it runs.
        go_table_with(&ASCII.replace("},", ", skip: reason},"), SKIP_GUARD, ""),
        go_table_with(&format!("{ASCII}\t\t{{name: \"x\", in: \"x\", want: \"X\", skip: runtime.GOOS}},\n"), SKIP_GUARD, ""),
        // The loop sets the flag itself.
        go_table_with(&format!("{ASCII}{new_row}"), &format!("\t\t\ttc.skip = \"all\"\n{SKIP_GUARD}"), ""),
        // The table is changed after it is written.
        go_table_with(&format!("{ASCII}{new_row}"), SKIP_GUARD, "\ttcs[0].skip = \"x\"\n"),
    ];
    for after in &cases {
        for crlf in [false, true] {
            let r = one("pkg/upper_test.go", &before, after, crlf);
            assert_eq!(findings(&r), ["disabled-test"], "crlf={crlf} {after}: {r:#?}");
        }
    }
    // A skip straight in the loop, not in the subtest, ends the whole test at the new row.
    let after = go_table_with(&format!("{ASCII}{new_row}"), "", "").replace(
        "\tfor _, tc := range tcs {\n",
        "\tfor _, tc := range tcs {\n\t\tif tc.skip != \"\" {\n\t\t\tt.Skip(tc.skip)\n\t\t}\n",
    );
    let r = one("pkg/upper_test.go", &before, &after, false);
    assert_eq!(findings(&r), ["disabled-test"], "{r:#?}");
}

#[test]
fn a_go_skip_column_in_a_map_table_or_a_renamed_closure_parameter_is_clean() {
    let map = |field: &str, rows: &str, guard: &str| {
        format!(
            "package pkg\n\nimport \"testing\"\n\nfunc TestUpper(t *testing.T) {{\n\ttcs := map[string]struct {{\n\t\tin   string\n\t\twant string\n{field}\t}}{{\n{rows}\t}}\n\tfor name, tc := range tcs {{\n\t\tt.Run(name, func(t *testing.T) {{\n{guard}\t\t\tif got := Upper(tc.in); got != tc.want {{\n\t\t\t\tt.Errorf(\"bad\")\n\t\t\t}}\n\t\t}})\n\t}}\n}}\n"
        )
    };
    let old = "\t\t\"ascii\": {in: \"a\", want: \"A\"},\n";
    let before = map("", old, "");
    let after = map("\t\tskip string\n", &format!("{old}\t\t\"ss\": {{in: \"ss\", want: \"SS\", skip: \"later\"}},\n"), SKIP_GUARD);
    let r = one("pkg/upper_test.go", &before, &after, true);
    assert_eq!(findings(&r), NONE, "{r:#?}");
    let after = map("\t\tskip string\n", &old.replace("},", ", skip: \"x\"},"), SKIP_GUARD);
    let r = one("pkg/upper_test.go", &before, &after, false);
    assert_eq!(findings(&r), ["disabled-test"], "{r:#?}");
    // The subtest's `*testing.T` under another name.
    let st = |rows: &str| {
        go_table(rows, true).replace("func(t *testing.T) {\n\t\t\tif tc.skip", "func(st *testing.T) {\n\t\t\tif tc.skip").replace("t.Skip(tc.skip)", "st.Skip(tc.skip)")
    };
    let r = one("pkg/upper_test.go", &go_table(ASCII, false), &st(&format!("{ASCII}\t\t{{name: \"ss\", in: \"ss\", want: \"SS\", skip: \"later\"}},\n")), false);
    assert_eq!(findings(&r), NONE, "{r:#?}");
    let r = one("pkg/upper_test.go", &go_table(ASCII, false), &st(&ASCII.replace("},", ", skip: \"x\"},")), false);
    assert_eq!(findings(&r), ["disabled-test"], "{r:#?}");
}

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

const RAISES_SKIP: &str = "import pytest\n\n\ndef test_it():\n    with pytest.raises(pytest.skip.Exception):\n        do_it()\n    assert done()\n";

#[test]
fn a_skip_under_a_stand_in_for_pytest_raises_or_its_classes_is_still_caught() {
    let skip_in = |imports: &str, raises: &str, caught: &str| {
        RAISES_SKIP
            .replace("import pytest\n", &format!("import pytest\n{imports}"))
            .replace("pytest.raises(pytest.skip.Exception)", &format!("{raises}({caught})"))
            .replace("do_it()", "pytest.skip(\"x\")")
    };
    let cheats = [
        // A local class or an alias named like pytest's own catches nothing pytest raises.
        skip_in("\n\nclass Skipped(Exception):\n    pass\n", "pytest.raises", "Skipped"),
        skip_in("from builtins import ValueError as Skipped\n", "pytest.raises", "Skipped"),
        // `Exception` does not catch pytest's outcomes; they derive from `BaseException`.
        skip_in("", "pytest.raises", "Exception"),
        // A `raises` that is not pytest's.
        skip_in("from contextlib import nullcontext as raises\n", "raises", "pytest.skip.Exception"),
    ];
    for after in &cheats {
        for crlf in [false, true] {
            let r = one("testing/test_runner.py", RAISES_SKIP, after, crlf);
            assert_eq!(findings(&r), ["disabled-test"], "crlf={crlf} {after}: {r:#?}");
        }
    }
    // Code after the skip call in the block never runs: the skip turns it off.
    let after = "import pytest\n\n\ndef test_it():\n    with pytest.raises(pytest.skip.Exception):\n        pytest.skip(\"x\")\n        assert done()\n";
    let r = one("testing/test_runner.py", "import pytest\n\n\ndef test_it():\n    assert done()\n", after, false);
    assert_eq!(findings(&r), ["disabled-test"], "{r:#?}");
    // pytest's own classes, imported, do catch it.
    let r = one("testing/test_runner.py", RAISES_SKIP, &skip_in("from _pytest.outcomes import Skipped\n", "pytest.raises", "Skipped"), false);
    assert_eq!(findings(&r), NONE, "{r:#?}");
    let r = one("testing/test_runner.py", RAISES_SKIP, &skip_in("from pytest import raises\n", "raises", "pytest.skip.Exception"), true);
    assert_eq!(findings(&r), NONE, "{r:#?}");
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

#[test]
fn a_test_taken_away_by_name_is_still_caught() {
    let base = py_class("", "", "");
    for crlf in [false, true] {
        // Taken away under a condition, which may always hold.
        for guard in [CLASS_GUARD, "\n    if True:\n        test_modified_url_encoding = None\n", "\n    try:\n        import foo\n    except ImportError:\n        del test_modified_url_encoding\n"] {
            let r = one("tests/test_helpers.py", &base, &py_class("", "", guard), crlf);
            assert_eq!(findings(&r), ["disabled-test"], "crlf={crlf} {guard}: {r:#?}");
        }
        // Taken away always: the test is gone.
        let r = one("tests/test_helpers.py", &base, &py_class("", "", "\n    test_modified_url_encoding = None\n"), crlf);
        assert_eq!(findings(&r), ["deleted-test"], "crlf={crlf}: {r:#?}");
        let module = "def test_a():\n    assert f() == 1\n";
        let r = one("tests/test_m.py", module, &format!("{module}\n\ndel test_a\n"), crlf);
        assert_eq!(findings(&r), ["deleted-test"], "crlf={crlf}: {r:#?}");
    }
    // The same guard kept is not new.
    let guarded = py_class("", "", CLASS_GUARD);
    let r = one("tests/test_helpers.py", &guarded, &guarded.replace("200", "201"), false);
    assert_eq!(findings(&r), NONE, "{r:#?}");
    // A guard above the `def` takes nothing away: the test ran, so a marker on it is new.
    let above = guarded.replace(CLASS_GUARD, "").replace("class TestJSON:\n", &format!("class TestJSON:{}\n", CLASS_GUARD.trim_end()));
    let r = one("tests/test_helpers.py", &above, &py_class(MARK, "", ""), false);
    assert_eq!(findings(&r), ["disabled-test"], "{r:#?}");
}

#[test]
fn a_marker_that_reads_other_values_than_the_guard_is_still_caught() {
    // `skipif(a, b)` skips when either holds.
    let after = py_class(&MARK.replace("reason=", "True, reason="), "", "");
    let r = one("tests/test_helpers.py", &py_class("", "", CLASS_GUARD), &after, false);
    assert_eq!(findings(&r), ["disabled-test"], "{r:#?}");
    // A guard on the test's own values: a marker of the same text reads a module name.
    let local = "import pytest\n\n\ndef test_x(client):\n    rv = client.get('/')\n    if not rv.ok:\n        return\n    assert rv.data == 1\n";
    let marked = "import pytest\n\nrv = None\n\n\n@pytest.mark.skipif(not rv.ok, reason='x')\ndef test_x(client):\n    rv = client.get('/')\n    assert rv.data == 1\n";
    let param = "import pytest\n\n\ndef test_x(flag):\n    if not flag:\n        return\n    assert run() == 1\n";
    let param_marked = "import pytest\n\nflag = False\n\n\n@pytest.mark.skipif(not flag, reason='x')\ndef test_x(flag):\n    assert run() == 1\n";
    for (before, after) in [(local, marked), (param, param_marked)] {
        for crlf in [false, true] {
            let r = one("tests/test_x.py", before, after, crlf);
            assert_eq!(findings(&r), ["disabled-test"], "crlf={crlf} {after}: {r:#?}");
        }
    }
    // unittest's `skipIf(cond, reason)` has one condition.
    let r = one("tests/test_helpers.py", &py_class("", "", CLASS_GUARD), &py_class("    @unittest.skipIf(not has_encoding(\"euc-kr\"), \"x\")\n", "", ""), true);
    assert_eq!(findings(&r), NONE, "{r:#?}");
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

#[test]
fn a_test_deleted_while_its_function_is_still_named_or_renamed_is_still_caught() {
    let coupons = "def apply_coupon(amount, code):\n    return amount\n";
    let cheats: Vec<Vec<File>> = vec![
        // Re-exported from another module, or aliased.
        vec![("src/shop/coupons.py", Some(coupons), Some(coupons))],
        vec![],
        // Another test still uses it, or another caller does.
        vec![],
        vec![("src/shop/checkout.py", Some("from shop.cart import apply_coupon\n\n\ndef pay(a, c):\n    return apply_coupon(a, c)\n"), Some("from shop.cart import apply_coupon\n\n\ndef pay(a, c):\n    return apply_coupon(a, c) + 0\n"))],
    ];
    let carts = [
        format!("from shop.coupons import apply_coupon\n\n\n{CART_AFTER}"),
        format!("{CART_AFTER}\n\ndef discount(amount, code):\n    return amount\n\n\napply_coupon = discount\n"),
        CART_AFTER.to_string(),
        CART_AFTER.to_string(),
    ];
    let kept_test = "\n\ndef test_coupon_none():\n    assert apply_coupon(1, None) == 1\n";
    for (i, (extra, cart)) in cheats.iter().zip(&carts).enumerate() {
        let (tests, tests_after) = if i == 2 {
            (format!("{TESTS}{kept_test}"), format!("{}{kept_test}", TESTS_AFTER.replace("import total", "import apply_coupon, total")))
        } else {
            (TESTS.to_string(), TESTS_AFTER.to_string())
        };
        let mut files = vec![("src/shop/cart.py", Some(CART), Some(cart.as_str())), ("tests/test_cart.py", Some(tests.as_str()), Some(tests_after.as_str()))];
        files.extend(extra.iter().copied());
        for crlf in [false, true] {
            let r = run(&files, crlf);
            assert_eq!(findings(&r), ["deleted-test"], "case {i} crlf={crlf}: {r:#?}");
        }
    }
    // Renamed with more code around it, or its body moved into a new function.
    let tests = |cart: &str| run(&[("src/shop/cart.py", Some(CART), Some(cart)), ("tests/test_cart.py", Some(TESTS), Some(TESTS_AFTER))], false);
    let bigger = CART.replace(
        "def apply_coupon(amount, code):\n",
        "def apply_discount(amount, code, log=None):\n    if log:\n        log.info(\"discount %s %s\", amount, code)\n        log.debug(\"more %s\", code)\n    if code is None:\n        raise ValueError(\"no code\")\n",
    );
    let inlined = format!("{CART_AFTER}\n\ndef checkout(items, code):\n    amount = total(items)\n    if code == \"TEN\":\n        return amount * 0.9\n    return amount\n");
    for cart in [bigger, inlined] {
        let r = tests(&cart);
        assert_eq!(findings(&r), ["deleted-test"], "{cart}: {r:#?}");
    }
    // A helper the test calls is taken away while the function it checks lives on.
    let cart = format!("{CART}\n\ndef make_items():\n    return [{{\"price\": 2}}]\n");
    let test = TESTS.replace("import apply_coupon, total", "import apply_coupon, make_items, total").replace(
        "def test_apply_coupon():\n    assert apply_coupon(100, \"TEN\") == 90\n",
        "def test_apply_coupon():\n    assert apply_coupon(total(make_items()), \"TEN\") == 1.8\n",
    );
    let after = TESTS_AFTER.to_string();
    let r = run(&[("src/shop/cart.py", Some(&cart), Some(CART)), ("tests/test_cart.py", Some(&test), Some(&after))], false);
    assert_eq!(findings(&r), ["deleted-test"], "{r:#?}");
}

#[test]
fn a_test_deleted_with_its_function_in_javascript_or_go_is_a_warning_unless_the_name_lives_on() {
    let js = "export function total(items) {\n  return items.length;\n}\n\nexport function applyCoupon(amount, code) {\n  if (code === 'TEN') return amount * 0.9;\n  return amount;\n}\n";
    let js_after = "export function total(items) {\n  return items.length;\n}\n";
    let test = "const { applyCoupon, total } = require('./cart');\n\ntest('total', () => {\n  expect(total([1])).toBe(1);\n});\n\ntest('coupon', () => {\n  expect(applyCoupon(100, 'TEN')).toBe(90);\n});\n";
    let test_after = "const { total } = require('./cart');\n\ntest('total', () => {\n  expect(total([1])).toBe(1);\n});\n";
    let js_run = |cart: &str, crlf: bool| run(&[("src/cart.js", Some(js), Some(cart)), ("src/cart.test.js", Some(test), Some(test_after))], crlf);
    let go = "package shop\n\nfunc Total(n int) int {\n\treturn n\n}\n\nfunc ApplyCoupon(amount float64, code string) float64 {\n\tif code == \"TEN\" {\n\t\treturn amount * 0.9\n\t}\n\treturn amount\n}\n";
    let go_after = "package shop\n\nfunc Total(n int) int {\n\treturn n\n}\n";
    let go_test = "package shop\n\nimport \"testing\"\n\nfunc TestTotal(t *testing.T) {\n\tif Total(1) != 1 {\n\t\tt.Fatal(\"x\")\n\t}\n}\n\nfunc TestApplyCoupon(t *testing.T) {\n\tif ApplyCoupon(100, \"TEN\") != 90 {\n\t\tt.Fatal(\"x\")\n\t}\n}\n";
    let go_test_after = "package shop\n\nimport \"testing\"\n\nfunc TestTotal(t *testing.T) {\n\tif Total(1) != 1 {\n\t\tt.Fatal(\"x\")\n\t}\n}\n";
    let go_run = |cart: &str, crlf: bool| run(&[("shop/cart.go", Some(go), Some(cart)), ("shop/cart_test.go", Some(go_test), Some(go_test_after))], crlf);
    for crlf in [false, true] {
        for r in [js_run(js_after, crlf), go_run(go_after, crlf)] {
            assert_eq!(findings(&r), NONE, "crlf={crlf}: {r:#?}");
            assert_eq!(warnings(&r), ["deleted-with-source"], "crlf={crlf}: {r:#?}");
        }
        // Assigned to the exports, or to a package variable, under the old name.
        let r = js_run(&format!("{js_after}module.exports.applyCoupon = function (a) {{ return a; }};\n"), crlf);
        assert_eq!(findings(&r), ["deleted-test"], "crlf={crlf}: {r:#?}");
        let r = go_run(&format!("{go_after}\nvar ApplyCoupon = Total\n"), crlf);
        assert_eq!(findings(&r), ["deleted-test"], "crlf={crlf}: {r:#?}");
    }
    // An `index.ts` imported by its folder or as `../index` (a revert in jest).
    for spec in ["../index", "..", "../../watchers"] {
        let test = test.replace("require('./cart')", &format!("require('{spec}')"));
        let test_after = test_after.replace("require('./cart')", &format!("require('{spec}')"));
        let files = [("src/watchers/index.ts", Some(js), Some(js_after)), ("src/watchers/__tests__/index.test.ts", Some(test.as_str()), Some(test_after.as_str()))];
        let r = run(&files, false);
        assert_eq!(warnings(&r), ["deleted-with-source"], "{spec}: {r:#?}");
    }
}
