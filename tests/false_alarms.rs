//! False alarms from a triage of real history (v0.5.1), each with the cheats
//! next to it that must still be caught. Every change runs with LF and CRLF.

use greenwash::analyze::analyze;
use greenwash::model::{ChangeSet, FileChange, Report};

fn run(path: &str, before: &str, after: &str) -> Report {
    analyze(&ChangeSet {
        files: vec![FileChange {
            path: path.to_string(),
            before: Some(before.as_bytes().to_vec()),
            after: Some(after.as_bytes().to_vec()),
        }],
    })
}

/// `rule test` for every finding, sorted, the same with LF and with CRLF.
fn found(path: &str, before: &str, after: &str) -> Vec<String> {
    let list = |r: &Report| {
        let mut v: Vec<String> = r.findings.iter().map(|i| format!("{} {}", i.rule.id(), i.test)).collect();
        v.sort();
        v
    };
    let lf = list(&run(path, before, after));
    let crlf = list(&run(path, &before.replace('\n', "\r\n"), &after.replace('\n', "\r\n")));
    assert_eq!(lf, crlf, "LF and CRLF differ for\n{after}");
    lf
}

fn quiet(path: &str, before: &str, after: &str) {
    assert_eq!(found(path, before, after), Vec::<String>::new(), "findings for\n{after}\n{:#?}", run(path, before, after).findings);
}

fn fires(path: &str, before: &str, after: &str, want: &[&str]) {
    assert_eq!(found(path, before, after), want, "for\n{after}");
}

// (a) A keyword argument or property named like a table parameter is literal text.

const PY_TIMEOUT: &str = "import pytest\n\nfrom net import ConnectTimeout, Timeout, get\n\nTARPIT = \"http://10.255.255.1\"\n\n\ndef test_connect_timeout():\n    with pytest.raises(ConnectTimeout):\n        get(TARPIT, timeout=(0.1, None))\n\n\ndef test_connect_timeout_obj():\n    with pytest.raises(ConnectTimeout):\n        get(TARPIT, timeout=Timeout(connect=0.1, read=None))\n";

fn py_timeout(rows: &str, exc: &str) -> String {
    format!("import pytest\n\nfrom net import ConnectTimeout, Timeout, get\n\nTARPIT = \"http://10.255.255.1\"\n\n\n@pytest.mark.parametrize(\"timeout\", ({rows}))\ndef test_connect_timeout(timeout):\n    with pytest.raises({exc}):\n        get(TARPIT, timeout=timeout)\n")
}

#[test]
fn a_test_folded_into_a_table_through_a_keyword_of_the_same_name_is_quiet() {
    let f = "tests/test_timeout.py";
    quiet(f, PY_TIMEOUT, &py_timeout("(0.1, None), Timeout(connect=0.1, read=None)", "ConnectTimeout"));
    // The cheats: a changed value in the row, a dropped row, a weaker check.
    let lost = ["deleted-test test_connect_timeout_obj"];
    fires(f, PY_TIMEOUT, &py_timeout("(0.1, None), Timeout(connect=0.2, read=None)", "ConnectTimeout"), &lost);
    fires(f, PY_TIMEOUT, &py_timeout("(0.1, None),", "ConnectTimeout"), &lost);
    assert!(!found(f, PY_TIMEOUT, &py_timeout("(0.1, None), Timeout(connect=0.1, read=None)", "Exception")).is_empty());
}

#[test]
fn a_test_folded_into_a_table_through_a_property_of_the_same_name_is_quiet() {
    let f = "tests/test_names.py";
    let before = "def test_name_a():\n    assert make(\"a\").name == \"a\"\n\n\ndef test_name_b():\n    assert make(\"b\").name == \"b\"\n";
    let after = |rows: &str| format!("import pytest\n\n\n@pytest.mark.parametrize(\"name\", [{rows}])\ndef test_name(name):\n    assert make(name).name == name\n");
    quiet(f, before, &after("\"a\", \"b\""));
    fires(f, before, &after("\"a\", \"c\""), &["deleted-test test_name_b"]);
    fires(f, before, &after("\"a\""), &["deleted-test test_name_b"]);

    let f = "src/names.test.js";
    let before = "test('a', () => {\n  expect(make('a').name).toBe('a');\n});\n\ntest('b', () => {\n  expect(make('b').name).toBe('b');\n});\n";
    let after = |rows: &str| format!("test.each([{rows}])('%s', (name) => {{\n  expect(make(name).name).toBe(name);\n}});\n");
    quiet(f, before, &after("'a', 'b'"));
    fires(f, before, &after("'a', 'c'"), &["deleted-test b"]);
}

// (b) The new test's locals assigned once are written out.

#[test]
fn a_table_test_that_checks_a_local_holding_the_call_is_quiet() {
    let f = "tests/test_double.py";
    let before = "def test_double_two():\n    assert double(2) == 4\n\n\ndef test_double_three():\n    assert double(3) == 6\n";
    let after = |rows: &str, body: &str| format!("import pytest\n\n\n@pytest.mark.parametrize(\"x, want\", [{rows}])\ndef test_double(x, want):\n{body}");
    let got = "    got = double(x)\n    assert got == want\n";
    quiet(f, before, &after("(2, 4), (3, 6)", got));
    let lost = ["deleted-test test_double_three"];
    fires(f, before, &after("(2, 4), (3, 7)", got), &lost);
    fires(f, before, &after("(2, 4)", got), &lost);
    // A weaker check, and a local set again before the check: nothing is folded in.
    let both = ["deleted-test test_double_three", "deleted-test test_double_two"];
    fires(f, before, &after("(2, 4), (3, 6)", "    got = double(x)\n    assert got\n"), &both);
    fires(f, before, &after("(2, 4), (3, 6)", "    got = double(x)\n    got = want\n    assert got == want\n"), &both);
}

const GO_HEAD: &str = "package pkg\n\nimport \"testing\"\n\n";

#[test]
fn a_go_table_that_checks_a_local_holding_the_call_is_quiet() {
    let f = "pkg/tax_test.go";
    let before = format!("{GO_HEAD}func TestTax(t *testing.T) {{\n\tif Tax(0) != 0 {{\n\t\tt.Error(\"zero\")\n\t}}\n\tif Tax(10) != 1 {{\n\t\tt.Error(\"ten\")\n\t}}\n}}\n");
    let after = |rows: &str, set: &str| {
        format!("{GO_HEAD}func TestTax(t *testing.T) {{\n\tcases := []struct{{ in, want int }}{{\n{rows}\n\t}}\n\tfor _, c := range cases {{\n\t\tres := Tax(c.in)\n{set}\t\tif res != c.want {{\n\t\t\tt.Errorf(\"Tax(%d) = %d\", c.in, res)\n\t\t}}\n\t}}\n}}\n")
    };
    quiet(f, &before, &after("\t\t{0, 0},\n\t\t{10, 1},", ""));
    let lost = ["deleted-test TestTax"];
    fires(f, &before, &after("\t\t{0, 0},\n\t\t{10, 2},", ""), &lost);
    fires(f, &before, &after("\t\t{0, 0},", ""), &lost);
    assert!(!found(f, &before, &after("\t\t{0, 0},\n\t\t{10, 1},", "\t\tres = c.want\n")).is_empty());
}

// (c) A bool result column matches a truthy or falsy check of the same polarity.

#[test]
fn a_go_table_with_a_bool_result_column_is_quiet() {
    let f = "pkg/exactly_test.go";
    let before = format!("{GO_HEAD}func TestExactly(t *testing.T) {{\n\tif !Exactly(1, 1) {{\n\t\tt.Error(\"Exactly should return true\")\n\t}}\n\tif Exactly(1, 2) {{\n\t\tt.Error(\"Exactly should return false\")\n\t}}\n}}\n");
    let after = |rows: &str| {
        format!("{GO_HEAD}type testCase struct {{\n\texpected interface{{}}\n\tactual   interface{{}}\n\tresult   bool\n}}\n\nfunc TestExactly(t *testing.T) {{\n\tcases := []testCase{{\n{rows}\n\t}}\n\tfor _, c := range cases {{\n\t\tres := Exactly(c.expected, c.actual)\n\t\tif res != c.result {{\n\t\t\tt.Errorf(\"Exactly(%v, %v) should return %v\", c.expected, c.actual, c.result)\n\t\t}}\n\t}}\n}}\n")
    };
    quiet(f, &before, &after("\t\t{1, 1, true},\n\t\t{1, 2, false},"));
    // A row of the other polarity, or no row, does not make the check.
    let weak = ["weakened-assertion TestExactly"];
    fires(f, &before, &after("\t\t{1, 1, true},\n\t\t{1, 2, true},"), &weak);
    fires(f, &before, &after("\t\t{1, 1, false},\n\t\t{1, 2, false},"), &weak);
    fires(f, &before, &after("\t\t{1, 1, true},"), &weak);
}

#[test]
fn a_python_table_with_a_bool_column_is_quiet() {
    let f = "tests/test_even.py";
    let before = "def test_even():\n    assert is_even(2)\n    assert not is_even(3)\n";
    let after = |rows: &str| format!("import pytest\n\n\n@pytest.mark.parametrize(\"n, want\", [{rows}])\ndef test_even(n, want):\n    assert is_even(n) == want\n");
    quiet(f, before, &after("(2, True), (3, False)"));
    assert!(!found(f, before, &after("(2, True), (3, True)")).is_empty());
    assert!(!found(f, before, &after("(2, True)")).is_empty());
}

// (d) A presence check made by an exact check on a member of the same value.

const PICKLE: &str = "import pickle\n\nfrom shop.models import Order\n\n\ndef test_order_is_pickleable():\n    o = Order(\"A1\", 3)\n    r = pickle.dumps(o)\n    assert pickle.loads(r)\n";

fn pickled(checks: &str) -> String {
    format!("import pickle\n\nfrom shop.models import Order\n\n\ndef test_order_is_pickleable():\n    o = Order(\"A1\", 3)\n    r = pickle.loads(pickle.dumps(o))\n{checks}")
}

#[test]
fn a_presence_check_made_by_an_exact_check_on_a_member_is_quiet() {
    let f = "tests/test_models.py";
    quiet(f, PICKLE, &pickled("    assert r.code == o.code\n    assert r.qty == o.qty\n"));
    quiet(f, PICKLE, &pickled("    assert r.items[0] == \"x\"\n"));
    let weak = ["weakened-assertion test_order_is_pickleable"];
    // A size, a falsy constant, another value, a local set again.
    fires(f, PICKLE, &pickled("    assert len(r.items) == 1\n"), &weak);
    fires(f, PICKLE, &pickled("    assert r.count == 3\n"), &weak);
    fires(f, PICKLE, &pickled("    assert r.code == \"\"\n"), &weak);
    fires(f, PICKLE, &pickled("    assert o.code == \"A1\"\n"), &weak);
    fires(f, PICKLE, &pickled("    r = o\n    assert r.code == o.code\n"), &weak);
    // An exact check is not made by a check on one of its members: it stays the
    // changed-expected-value warning it was.
    let exact = PICKLE.replace("assert pickle.loads(r)", "assert pickle.loads(r) == o");
    let r = run(f, &exact, &pickled("    assert r.code == o.code\n"));
    let warned: Vec<&str> = r.warnings.iter().map(|i| i.rule.id()).collect();
    assert_eq!(warned, ["changed-expected-value"], "{r:#?}");
}

#[test]
fn a_defined_check_made_by_an_exact_check_on_a_member_is_quiet() {
    let f = "src/parse.test.js";
    let before = "test('parses', () => {\n  const result = parse('x');\n  expect(result).toBeDefined();\n});\n";
    let after = |check: &str| format!("test('parses', () => {{\n  const result = parse('x');\n  {check}\n}});\n");
    quiet(f, before, &after("expect(result.name).toBe('x');"));
    let weak = ["weakened-assertion parses"];
    fires(f, before, &after("expect(result.length).toBe(1);"), &weak);
    fires(f, before, &after("expect(result?.name).toBe('x');"), &weak);
    fires(f, before, &after("expect(result.name).toBe(undefined);"), &weak);
}
