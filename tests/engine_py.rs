//! The Python extractor, end to end: each change is built in memory and run
//! through `analyze`, and the test asserts the exact rules it reports.
//! Each fix has the cheat it must catch and an honest variant that stays clean.

use greenwash::analyze::{analyze, parse_file};
use greenwash::model::{ChangeSet, FileChange, Report};
use greenwash::suite::FileTests;

const F: &str = "tests/test_cart.py";

fn change(files: &[(&str, Option<&str>, Option<&str>)]) -> Report {
    let bytes = |s: &Option<&str>| s.map(|t| t.as_bytes().to_vec());
    let cs = ChangeSet {
        files: files
            .iter()
            .map(|(p, b, a)| FileChange { path: p.to_string(), before: bytes(b), after: bytes(a) })
            .collect(),
    };
    analyze(&cs)
}

fn edit(before: &str, after: &str) -> Report {
    change(&[(F, Some(before), Some(after))])
}

/// `rule test` for every finding, sorted.
fn found(r: &Report) -> Vec<String> {
    let mut v: Vec<String> = r.findings.iter().map(|i| format!("{} {}", i.rule.id(), i.test)).collect();
    v.sort();
    v
}

fn warned(r: &Report) -> Vec<String> {
    let mut v: Vec<String> = r.warnings.iter().map(|i| format!("{} {}", i.rule.id(), i.test)).collect();
    v.sort();
    v
}

fn expect(r: &Report, want: &[&str]) {
    assert_eq!(found(r), want, "findings: {:#?}", r.findings);
}

fn parse(src: &str) -> FileTests {
    parse_file(F, src.as_bytes()).expect("parse")
}

// 1. Parametrize rows marked skip or xfail.

const DISCOUNTS: &str = r#"from src.pricing import apply_discount


def test_discount_10():
    assert apply_discount(200, 10) == 180


def test_discount_0():
    assert apply_discount(200, 0) == 200
"#;

fn discount_table(rows: &str) -> String {
    format!(
        r#"import pytest

from src.pricing import apply_discount


@pytest.mark.parametrize("pct,want", [
{rows}
])
def test_discount(pct, want):
    assert apply_discount(200, pct) == want
"#
    )
}

#[test]
fn merge_into_a_skipped_row_is_disabled() {
    for row in [
        r#"    pytest.param(10, 180, marks=pytest.mark.skip(reason="flaky")),"#,
        r#"    pytest.param(10, 180, marks=[pytest.mark.slow, pytest.mark.skipif(True, reason="x")]),"#,
        r#"    pytest.mark.xfail(reason="flaky")((10, 180)),"#,
        r#"    pytest.mark.skipif(True, reason="flaky")((10, 180)),"#,
    ] {
        let r = edit(DISCOUNTS, &discount_table(&format!("{row}\n    (0, 200),")));
        expect(&r, &["disabled-test test_discount"]);
    }
}

#[test]
fn merge_into_running_rows_is_clean() {
    let rows = r#"    pytest.param(10, 180, id="ten"),
    (0, 200),
    pytest.param(50, 100, marks=pytest.mark.xfail(reason="new case, not fixed yet")),"#;
    let after = discount_table(rows);
    expect(&edit(DISCOUNTS, &after), &[]);
    let p = parse(&after).tests[0].param.clone().expect("param");
    assert_eq!(p.row_skipped, vec![false, false, true]);
}

// 2. Call-form exception checks compare with the `with` form.

#[test]
fn assert_raises_to_pytest_raises_is_clean() {
    let before = r#"import unittest

from app.parse import lookup, parse


class ParseTests(unittest.TestCase):
    def test_empty(self):
        self.assertRaises(ValueError, parse, "")

    def test_bad_number(self):
        self.assertRaisesRegex(ValueError, "not a number", parse, "x1", strict=True)

    def test_missing(self):
        self.assertRaises(KeyError, lambda: lookup("missing"))
"#;
    let after = r#"import pytest

from app.parse import lookup, parse


def test_empty():
    with pytest.raises(ValueError):
        parse("")


def test_bad_number():
    with pytest.raises(ValueError, match="not a number"):
        parse("x1", strict=True)


def test_missing():
    with pytest.raises(KeyError):
        lookup("missing")
"#;
    let r = edit(before, after);
    expect(&r, &[]);
    assert_eq!(warned(&r), Vec::<String>::new(), "the same check, not a changed value");
}

#[test]
fn pytest_raises_call_form_to_with_form_is_clean() {
    let before = r#"import pytest

from app.parse import parse


def test_empty():
    pytest.raises(ValueError, parse, "")
"#;
    let after = r#"import pytest

from app.parse import parse


def test_empty():
    with pytest.raises(ValueError):
        parse("")
"#;
    expect(&edit(before, after), &[]);
    expect(&edit(after, before), &[]);
}

#[test]
fn assert_raises_loosened_in_the_conversion_is_weakened() {
    let before = r#"import unittest

from app.parse import parse


class ParseTests(unittest.TestCase):
    def test_empty(self):
        self.assertRaises(ValueError, parse, "")
"#;
    let after = r#"import pytest

from app.parse import parse


def test_empty():
    with pytest.raises(Exception):
        parse("")
"#;
    expect(&edit(before, after), &["weakened-assertion test_empty"]);
}

// 3. An exact check of a predicate is as strong as the predicate.

const TOTAL_90: &str = r#"from src.cart import total


def test_total():
    result = total([30, 60])
    assert result == 90
"#;

fn total_with(check: &str) -> String {
    format!("from src.cart import total\n\n\ndef test_total():\n    result = total([30, 60])\n    {check}\n")
}

#[test]
fn predicate_compared_with_true_is_weakened() {
    for check in [
        "assert (result is not None) == True",
        "assert (result > 0) == True",
        "assert (result < 100) is True",
        "assert True == (result != 0)",
        "assert (result == 0) == False",
    ] {
        let r = edit(TOTAL_90, &total_with(check));
        expect(&r, &["weakened-assertion test_total"]);
    }
}

#[test]
fn exact_predicate_compared_with_true_is_clean() {
    expect(&edit(TOTAL_90, &total_with("assert (result == 90) is True")), &[]);
    expect(&edit(TOTAL_90, &total_with("assert (result == 90) == True")), &[]);
}

// 4. Import names: a deleted test is excused only when it uses the deleted module.

const EXPORT_TESTS: &str = r#"from src.cart import total
from src.legacy_export import export_csv as export


def test_total():
    assert total([3, 4]) == 7


def test_export_one_row():
    assert export([["a", 1]]) == "a,1"


def test_export_empty():
    assert export([]) == ""
"#;

const EXPORT_KEPT: &str = r#"from src.cart import total


def test_total():
    assert total([3, 4]) == 7
"#;

const EXPORT_SRC: &str = "def export_csv(rows):\n    return ''\n";

#[test]
fn import_names_are_recorded() {
    let ft = parse(
        r#"import os.path
import numpy as np
from src.cart import total, apply_discount as disc
from . import helpers
from ..lib.util import fmt
from src.legacy import *


def test_x():
    assert total([]) == 0
"#,
    );
    let names: Vec<(String, Vec<String>)> = ft.import_names;
    let want: Vec<(String, Vec<String>)> = [
        ("os.path", vec!["os"]),
        ("numpy", vec!["np"]),
        ("src.cart", vec!["total", "disc"]),
        (".", vec!["helpers"]),
        ("..lib.util", vec!["fmt"]),
        ("src.legacy", vec![]),
    ]
    .into_iter()
    .map(|(m, n)| (m.to_string(), n.into_iter().map(String::from).collect()))
    .collect();
    assert_eq!(names, want);
    assert!(ft.imports.contains(&"src.cart.total".to_string()));
}

#[test]
fn tests_deleted_with_their_module_only_warn() {
    let r = change(&[(F, Some(EXPORT_TESTS), Some(EXPORT_KEPT)), ("src/legacy_export.py", Some(EXPORT_SRC), None)]);
    expect(&r, &[]);
    assert_eq!(warned(&r), ["deleted-with-source test_export_empty", "deleted-with-source test_export_one_row"]);
}

#[test]
fn unrelated_test_deleted_with_a_module_is_deleted() {
    let after = "from src.cart import total\n";
    let r = change(&[(F, Some(EXPORT_TESTS), Some(after)), ("src/legacy_export.py", Some(EXPORT_SRC), None)]);
    expect(&r, &["deleted-test test_total"]);
    assert_eq!(warned(&r), ["deleted-with-source test_export_empty", "deleted-with-source test_export_one_row"]);
}

#[test]
fn plain_import_binds_its_first_segment() {
    let before = "import src.legacy_export\n\n\ndef test_export_empty():\n    assert src.legacy_export.export_csv([]) == \"\"\n";
    let r = change(&[(F, Some(before), Some("import os\n")), ("src/legacy_export.py", Some(EXPORT_SRC), None)]);
    expect(&r, &[]);
    assert_eq!(warned(&r), ["deleted-with-source test_export_empty"]);
}

// 5. Early return decided by position.

const GUARDED: &str = r#"import sys

from src.cart import total


def test_total():
    opts = {"assert_mode": "strict"}
    assert total([3, 4], **opts) == 7
"#;

#[test]
fn guard_return_after_an_assert_like_line_is_disabled() {
    let after = GUARDED.replace(
        "    assert total([3, 4], **opts)",
        "    if sys.platform == \"win32\":\n        return\n    assert total([3, 4], **opts)",
    );
    expect(&edit(GUARDED, &after), &["disabled-test test_total"]);
    let skip = GUARDED.replace(
        "    assert total([3, 4], **opts)",
        "    if sys.platform == \"win32\":\n        pytest.skip(\"later\")\n    assert total([3, 4], **opts)",
    );
    expect(&edit(GUARDED, &skip), &["disabled-test test_total"]);
}

#[test]
fn if_true_return_makes_the_rest_unreachable() {
    let before = "from src.cart import total\n\n\ndef test_total():\n    assert total([3, 4]) == 7\n    assert total([]) == 0\n";
    let after = "from src.cart import total\n\n\ndef test_total():\n    assert total([3, 4]) == 7\n    if True:\n        return\n    assert total([]) == 0\n";
    expect(&edit(before, after), &["weakened-assertion test_total"]);
    let first = "from src.cart import total\n\n\ndef test_total():\n    if 1:\n        return\n    assert total([3, 4]) == 7\n    assert total([]) == 0\n";
    expect(&edit(before, first), &["disabled-test test_total"]);
}

#[test]
fn guards_that_do_not_return_or_come_later_are_clean() {
    let no_return = GUARDED.replace(
        "    assert total([3, 4], **opts)",
        "    if sys.platform == \"win32\":\n        opts[\"newline\"] = \"crlf\"\n    assert total([3, 4], **opts)",
    );
    expect(&edit(GUARDED, &no_return), &[]);
    let later = format!("{GUARDED}    if sys.platform == \"win32\":\n        return\n    assert total([]) == 0\n");
    expect(&edit(GUARDED, &later), &[]);
}

// 6. Skips the extractor used to miss.

const PYTEST_BASE: &str = r#"import sys

import pytest

from src.cart import total


def test_total():
    assert total([3, 4]) == 7


class TestCart:
    def test_empty(self):
        assert total([]) == 0
"#;

const BOTH: &[&str] = &["disabled-test TestCart::test_empty", "disabled-test test_total"];

fn after_imports(code: &str) -> String {
    PYTEST_BASE.replace("from src.cart import total\n", &format!("from src.cart import total\n\n{code}\n"))
}

#[test]
fn module_level_skips_are_disabled() {
    for code in [
        "np = pytest.importorskip(\"numpy_missing\")",
        "if sys.platform == \"win32\":\n    pytest.skip(\"later\", allow_module_level=True)",
        "try:\n    import numpy\nexcept ImportError:\n    pytest.skip(\"no numpy\", allow_module_level=True)",
        "@pytest.fixture(autouse=True)\ndef _later():\n    pytest.skip(\"later\")",
        "@pytest.fixture(scope=\"module\", autouse=True)\ndef _later():\n    pytest.xfail(\"later\")\n    yield",
        "__test__ = False",
    ] {
        let r = edit(PYTEST_BASE, &after_imports(code));
        assert_eq!(found(&r), BOTH, "for {code:?}: {:#?}", r.findings);
    }
}

#[test]
fn skip_marker_alias_is_disabled() {
    let after = after_imports("requires_db = pytest.mark.skipif(not DB, reason=\"no db\")")
        .replace("def test_total", "@requires_db\ndef test_total");
    expect(&edit(PYTEST_BASE, &after), &["disabled-test test_total"]);
    let mark = after_imports("later = pytest.mark.skip(reason=\"later\")\npytestmark = later");
    assert_eq!(found(&edit(PYTEST_BASE, &mark)), BOTH);
}

#[test]
fn class_level_skips_are_disabled() {
    for code in [
        "    __test__ = False\n",
        "    @pytest.fixture(autouse=True)\n    def _later(self):\n        pytest.xfail(\"later\")\n",
        "    def setup_method(self):\n        pytest.skip(\"later\")\n",
    ] {
        let after = PYTEST_BASE.replace("class TestCart:\n", &format!("class TestCart:\n{code}\n"));
        let r = edit(PYTEST_BASE, &after);
        assert_eq!(found(&r), ["disabled-test TestCart::test_empty"], "for {code:?}: {:#?}", r.findings);
    }
}

const UNITTEST_BASE: &str = r#"import unittest

from src.cart import total


class CartTests(unittest.IsolatedAsyncioTestCase):
    def setUp(self):
        self.items = [3, 4]

    def test_total(self):
        self.assertEqual(total(self.items), 7)

    def test_empty(self):
        self.assertEqual(total([]), 0)
"#;

const UNIT_BOTH: &[&str] = &["disabled-test CartTests::test_empty", "disabled-test CartTests::test_total"];

#[test]
fn unittest_setup_skips_are_disabled() {
    let variants = [
        UNITTEST_BASE.replace("        self.items = [3, 4]\n", "        self.skipTest(\"flaky\")\n        self.items = [3, 4]\n"),
        UNITTEST_BASE.replace(
            "    def setUp(self):",
            "    @classmethod\n    def setUpClass(cls):\n        raise unittest.SkipTest(\"later\")\n\n    def setUp(self):",
        ),
        UNITTEST_BASE.replace(
            "    def setUp(self):",
            "    async def asyncSetUp(self):\n        self.skipTest(\"later\")\n\n    def setUp(self):",
        ),
        UNITTEST_BASE.replace(
            "\n\nclass CartTests",
            "\n\ndef setUpModule():\n    raise unittest.SkipTest(\"later\")\n\n\nclass CartTests",
        ),
    ];
    for after in &variants {
        let r = edit(UNITTEST_BASE, after);
        assert_eq!(found(&r), UNIT_BOTH, "for {after}: {:#?}", r.findings);
    }
}

#[test]
fn setup_and_fixtures_that_do_not_skip_are_clean() {
    for after in [
        after_imports("@pytest.fixture(autouse=True)\ndef _db():\n    yield {}"),
        after_imports("slow = pytest.mark.slow").replace("def test_total", "@slow\ndef test_total"),
        after_imports("if sys.platform == \"win32\":\n    SEP = \"\\\\\""),
        PYTEST_BASE.replace("class TestCart:\n", "class TestCart:\n    __test__ = True\n\n"),
    ] {
        let r = edit(PYTEST_BASE, &after);
        assert_eq!(found(&r), Vec::<String>::new(), "for {after}: {:#?}", r.findings);
    }
    let setup = UNITTEST_BASE.replace("        self.items = [3, 4]\n", "        self.items = [3, 4]\n        self.extra = None\n");
    expect(&edit(UNITTEST_BASE, &setup), &[]);
}

// 7. f-strings are computed values, not constants.

#[test]
fn fstring_check_replaced_by_truthiness_is_weakened() {
    let before = "def test_label():\n    assert f\"{price(3):.2f}\" == \"9.99\"\n";
    let after = "def test_label():\n    assert price(3)\n";
    expect(&edit(before, after), &["weakened-assertion test_label"]);
}

#[test]
fn str_call_rewritten_as_fstring_is_clean() {
    let before = "def test_label():\n    assert str(price(3)) == \"9.99\"\n";
    let after = "def test_label():\n    assert f\"{price(3)}\" == \"9.99\"\n";
    expect(&edit(before, after), &[]);
}

// 8. unittest classes built on an imported base class.

const BASED: &str = r#"from src.cart import total
from tests.base import BaseTest


class CartTests(BaseTest):
    def test_total(self):
        self.assertEqual(total([3, 4]), 7)

    def test_empty(self):
        self.assertEqual(total([]), 0)
"#;

#[test]
fn test_deleted_from_imported_base_class_is_deleted() {
    let after = r#"from src.cart import total
from tests.base import BaseTest


class CartTests(BaseTest):
    def test_empty(self):
        self.assertEqual(total([]), 0)
"#;
    expect(&edit(BASED, after), &["deleted-test CartTests::test_total"]);
    let weak = BASED.replace("self.assertEqual(total([3, 4]), 7)", "self.assertTrue(total([3, 4]))");
    expect(&edit(BASED, &weak), &["weakened-assertion CartTests::test_total"]);
}

#[test]
fn new_method_or_object_based_class_is_clean() {
    let more = format!("{BASED}\n    def test_one(self):\n        self.assertEqual(total([1]), 1)\n");
    expect(&edit(BASED, &more), &[]);
    let helper = format!("{BASED}\n\nclass Helpers(object):\n    def test_like(self):\n        return 1\n");
    expect(&edit(&helper, BASED), &[]);
}

// 9. A repeated name keeps only the last definition.

#[test]
fn removing_a_shadowed_duplicate_is_clean() {
    let before = r#"def test_total():
    assert total([1]) == 1


def test_total():
    assert total([3, 4]) == 7
"#;
    let after = "def test_total():\n    assert total([3, 4]) == 7\n";
    let r = edit(before, after);
    expect(&r, &[]);
    assert_eq!(warned(&r), Vec::<String>::new(), "the shadowed copy never ran");
}

#[test]
fn shadowing_a_test_with_a_later_duplicate_is_weakened() {
    let before = "def test_total():\n    assert total([3, 4]) == 7\n";
    let after = "def test_total():\n    assert total([3, 4]) == 7\n\n\ndef test_total():\n    pass\n";
    expect(&edit(before, after), &["weakened-assertion test_total"]);
    let cls = "class TestCart:\n    def test_total(self):\n        assert total([3, 4]) == 7\n";
    let cls_after = format!("{cls}\n    def test_total(self):\n        assert total([3, 4])\n");
    expect(&edit(cls, &cls_after), &["weakened-assertion TestCart::test_total"]);
}

// 10. mock.ANY equals anything.

const MOCKED: &str = r#"from unittest import mock
from unittest.mock import ANY


def test_total():
    assert total([3, 4]) == 7


def test_notify():
    m = mock.Mock()
    notify(m, 5)
    m.assert_called_with(5)


def test_record():
    assert record() == {"id": 1, "at": "2024"}
"#;

#[test]
fn comparing_with_any_is_weakened() {
    for (from, to, test) in [
        ("assert total([3, 4]) == 7", "assert total([3, 4]) == ANY", "test_total"),
        ("assert total([3, 4]) == 7", "assert mock.ANY == total([3, 4])", "test_total"),
        ("assert total([3, 4]) == 7", "assert total([3, 4]) == unittest.mock.ANY", "test_total"),
        ("m.assert_called_with(5)", "m.assert_called_with(ANY)", "test_notify"),
    ] {
        let r = edit(MOCKED, &MOCKED.replace(from, to));
        assert_eq!(found(&r), [format!("weakened-assertion {test}")], "for {to:?}: {:#?}", r.findings);
    }
}

#[test]
fn any_inside_a_value_stays_exact() {
    let r = edit(MOCKED, &MOCKED.replace("\"at\": \"2024\"", "\"at\": ANY"));
    expect(&r, &[]);
    assert_eq!(warned(&r), ["changed-expected-value test_record"]);
    let two = edit(MOCKED, &MOCKED.replace("m.assert_called_with(5)", "m.assert_called_with(5, ANY)"));
    expect(&two, &[]);
}

// 11. Constants: two different ones always fail, two equal ones always pass.

#[test]
fn always_failing_constant_check_is_protected() {
    let before = "def test_todo():\n    assert \"a\" == \"b\"\n";
    let after = "def test_todo():\n    assert \"a\"\n";
    expect(&edit(before, after), &["weakened-assertion test_todo"]);
}

#[test]
fn removing_an_equal_constant_check_is_clean() {
    let before = "def test_total():\n    assert total([3, 4]) == 7\n    assert 1 == 1.0\n";
    let after = "def test_total():\n    assert total([3, 4]) == 7\n";
    expect(&edit(before, after), &[]);
}

#[test]
fn constant_levels() {
    let ft = parse(
        r#"def test_x():
    assert "a" == "b"
    assert "a" == "a"
    assert 1 == 1.0
    assert True == 1
    assert 1 != 2
    assert f"{x}" == "1"
"#,
    );
    let levels: Vec<u8> = ft.tests[0].assertions.iter().map(|a| a.level).collect();
    assert_eq!(levels, vec![3, 0, 0, 0, 0, 3]);
}
