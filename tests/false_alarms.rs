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

#[test]
fn a_table_local_that_may_not_hold_the_call_is_not_written_out() {
    let f = "tests/test_pair.py";
    let before = "def test_pair_two():\n    assert pair(2) == [2, 2]\n\n\ndef test_pair_three():\n    assert pair(3) == [3, 3]\n";
    let after = |head: &str, body: &str| {
        format!("import pytest\n\n\n@pytest.mark.parametrize(\"x, want\", [(2, [2, 2]), (3, [3, 3])])\ndef test_pair({head}):\n{body}")
    };
    quiet(f, before, &after("x, want", "    got = pair(x)\n    assert got == want\n"));
    let both = ["deleted-test test_pair_three", "deleted-test test_pair_two"];
    // Shadowed by a parameter, written through, written through an alias.
    for body in [
        "    got = pair(x)\n\n    def check(got):\n        assert got == want\n\n    check(want)\n",
        "    got = pair(x)\n    got[:] = want\n    assert got == want\n",
        "    got = pair(x)\n    got.clear()\n    got.extend(want)\n    assert got == want\n",
        "    got = pair(x)\n    alias = got\n    alias[:] = want\n    assert got == want\n",
    ] {
        fires(f, before, &after("x, want", body), &both);
    }
    // A handler that leaves the test puts the check behind the `try`, as `if ...: return` does.
    let tried = |handler: &str| after("x, want", &format!("    try:\n        got = pair(x)\n    except ValueError:\n        {handler}\n    assert got == want\n"));
    let r = run(f, before, &tried("return"));
    let warned: Vec<&str> = r.warnings.iter().map(|i| i.rule.id()).collect();
    assert!(r.findings.is_empty() && warned == ["skippable-check", "skippable-check"], "{r:#?}");
    quiet(f, before, &tried("raise"));
    // A fixture that only some rows replace; a tuple loop target.
    fires(f, before, &after("x, want, got", "    if x == 99:\n        got = pair(x)\n    assert got == want\n"), &both);
    fires(f, before, &after("x, want", "    got = pair(x)\n    for (got, _) in [(want, 0)]:\n        assert got == want\n"), &both);

    // A local of the same name in both tests is not the same value: the row
    // must hold what the old test passed in, not only what it expected.
    let f = "tests/test_double.py";
    let before = "def test_double_two():\n    got = double(2)\n    assert got == 4\n\n\ndef test_double_three():\n    got = double(3)\n    assert got == 6\n";
    let after = |rows: &str| format!("import pytest\n\n\n@pytest.mark.parametrize(\"x, want\", [{rows}])\ndef test_double(x, want):\n    got = double(x)\n    assert got == want\n");
    quiet(f, before, &after("(2, 4), (3, 6)"));
    assert!(!found(f, before, &after("(5, 4), (7, 6)")).is_empty());
    // A `with` target is the value of its context: the same context, a row of it.
    let f = "tests/test_read.py";
    let before = "def test_a():\n    with open_file(\"a\") as fh:\n        assert fh.read() == \"A\"\n\n\ndef test_b():\n    with open_file(\"b\") as fh:\n        assert fh.read() == \"B\"\n";
    let after = |ctx: &str| {
        format!("import pytest\n\n\n@pytest.mark.parametrize(\"name, want\", [(\"a\", \"A\"), (\"b\", \"B\")])\ndef test_read(name, want):\n    with {ctx} as fh:\n        assert fh.read() == want\n")
    };
    quiet(f, before, &after("open_file(name)"));
    assert!(!found(f, before, &after("open_other(name)")).is_empty());
    let before = "import pytest\n\n\ndef test_bad_one():\n    with pytest.raises(ValueError) as excinfo:\n        parse(1)\n    assert \"bad 1\" in str(excinfo.value)\n\n\ndef test_bad_two():\n    with pytest.raises(ValueError) as excinfo:\n        parse(2)\n    assert \"bad 2\" in str(excinfo.value)\n";
    let after = "import pytest\n\n\n@pytest.mark.parametrize(\"x, msg\", [(1, \"bad 1\"), (2, \"bad 2\")])\ndef test_bad(x, msg):\n    with pytest.raises(ValueError) as excinfo:\n        parse(x)\n    assert msg in str(excinfo.value)\n";
    quiet("tests/test_bad.py", before, after);
    // A row dropped from a table whose old test set its local twice: the check
    // still has the table's shape, so the row is gone.
    let f = "tests/test_frag.py";
    let after = |rows: &str| format!("import pytest\n\n\n@pytest.mark.parametrize(\"name, want\", [{rows}])\ndef test_frag(name, want):\n    request = make(name)\n    assert request.url == want\n");
    let twice = "def test_frag():\n    request = make(\"a\")\n    assert request.url == \"A\"\n    request = make(\"b\")\n    assert request.url == \"B\"\n";
    fires(f, twice, &after("(\"a\", \"A\")"), &["deleted-test test_frag"]);
    // The old test ran its cases one after another through one local: each
    // check reads one of the values it was set to (requests 6c2942b198).
    quiet(f, twice, &after("(\"a\", \"A\"), (\"b\", \"B\")"));
    fires(f, twice, &after("(\"a\", \"A\"), (\"c\", \"B\")"), &["deleted-test test_frag"]);
    let mixed = twice.replace("request = make(\"b\")", "request = make(\"b\") if flag else other");
    assert!(!found(f, &mixed, &after("(\"a\", \"A\"), (\"b\", \"B\")")).is_empty());
    let apart = "def test_frag():\n    request_a = make(\"a\")\n    assert request_a.url == \"A\"\n    request_b = make(\"b\")\n    assert request_b.url == \"B\"\n";
    quiet(f, apart, &after("(\"a\", \"A\"), (\"b\", \"B\")"));
    fires(f, apart, &after("(\"a\", \"A\")"), &["weakened-assertion test_frag"]);
    // A fixture both tests take is the same value.
    let before = "def test_a(client):\n    assert client.get(\"/a\") == 200\n\n\ndef test_b(client):\n    assert client.get(\"/b\") == 404\n";
    let after = "import pytest\n\n\n@pytest.mark.parametrize(\"url, want\", [(\"/a\", 200), (\"/b\", 404)])\ndef test_get(client, url, want):\n    resp = client.get(url)\n    assert resp == want\n";
    quiet("tests/test_get.py", before, after);

    let f = "tests/test_make.py";
    let before = "def test_make_two():\n    assert make(2).v == 4\n\n\ndef test_make_three():\n    assert make(3).v == 6\n";
    let after = |body: &str| format!("import pytest\n\n\n@pytest.mark.parametrize(\"x, want\", [(2, 4), (3, 6)])\ndef test_make(x, want):\n{body}");
    quiet(f, before, &after("    got = make(x)\n    assert got.v == want\n"));
    let both = ["deleted-test test_make_three", "deleted-test test_make_two"];
    fires(f, before, &after("    got = make(x)\n    got.v = want\n    assert got.v == want\n"), &both);
    fires(f, before, &after("    got = make(x)\n    setattr(got, \"v\", want)\n    assert got.v == want\n"), &both);
}

#[test]
fn a_row_dropped_behind_a_local_the_new_test_sets_again_still_fails() {
    // The new test sets its local twice, so its check cannot be read through
    // it; the old check has the table's shape as written, so the case it
    // ran is gone unless a row is seen to hold it. A warning is not enough.
    let f = "tests/test_frag.py";
    let before = "def test_frag():\n    request = make(\"b\")\n    assert request.url == \"B\"\n";
    let after = |rows: &str| {
        format!("import pytest\n\n\n@pytest.mark.parametrize(\"name, want\", [{rows}])\ndef test_frag(name, want):\n    request = make(name)\n    request = request.follow()\n    assert request.url == want\n")
    };
    fires(f, before, &after("(\"a\", \"A\")"), &["deleted-test test_frag"]);
    fires(f, before, &after("(\"a\", \"A\"), (\"b\", \"C\")"), &["deleted-test test_frag"]);
    // The row is there, but the local the check reads may hold another value: said so.
    let r = run(f, before, &after("(\"a\", \"A\"), (\"b\", \"B\")"));
    assert!(r.findings.len() == 1 && r.findings[0].why.contains("reads a local"), "{r:#?}");
    let r = run(f, before, &after("(\"a\", \"A\")"));
    assert!(r.findings[0].why.contains("does not hold the values"), "{r:#?}");
}

#[test]
fn a_row_moved_from_a_table_into_a_test_of_its_own_is_quiet() {
    let f = "tests/test_frag.py";
    let apart = "def test_frag():\n    request_a = make(\"a\")\n    assert request_a.url == \"A\"\n    request_b = make(\"b\")\n    assert request_b.url == \"B\"\n";
    let after = |own: &str| {
        format!("import pytest\n\n\n@pytest.mark.parametrize(\"name, want\", [(\"a\", \"A\")])\ndef test_frag(name, want):\n    request = make(name)\n    assert request.url == want\n\n\n{own}")
    };
    quiet(f, apart, &after("def test_frag_b():\n    assert make(\"b\").url == \"B\"\n"));
    // The cheats: the test it moved to is skipped, checks less, or checks another value.
    assert!(!found(f, apart, &after("@pytest.mark.skip\ndef test_frag_b():\n    assert make(\"b\").url == \"B\"\n")).is_empty());
    assert!(!found(f, apart, &after("def test_frag_b():\n    assert make(\"b\").url\n")).is_empty());
    assert!(!found(f, apart, &after("def test_frag_b():\n    assert make(\"c\").url == \"B\"\n")).is_empty());
    // The same with the old checks written out and the table check too.
    let plain = "def test_frag():\n    assert make(\"a\").url == \"A\"\n    assert make(\"b\").url == \"B\"\n";
    let after = |own: &str| {
        format!("import pytest\n\n\n@pytest.mark.parametrize(\"name, want\", [(\"a\", \"A\")])\ndef test_frag(name, want):\n    assert make(name).url == want\n\n\n{own}")
    };
    quiet(f, plain, &after("def test_frag_b():\n    assert make(\"b\").url == \"B\"\n"));
    fires(f, plain, &after("@pytest.mark.skip\ndef test_frag_b():\n    assert make(\"b\").url == \"B\"\n"), &["deleted-test test_frag"]);
    fires(f, plain, &after("def test_frag_b():\n    assert make(\"c\").url == \"B\"\n"), &["deleted-test test_frag"]);
}

#[test]
fn a_table_check_written_like_the_old_one_is_read_through_its_rows() {
    // `want` was a local of the old test and is a column of the new table:
    // the same text no longer checks the same value.
    let f = "tests/test_frag.py";
    let table = |rows: &str, body: &str| format!("import pytest\n\n\n@pytest.mark.parametrize(\"name, want\", [{rows}])\ndef test_frag(name, want):\n{body}");
    let through = "    request = make(name)\n    assert request.url == want\n";
    let before = "def test_frag():\n    want = \"B\"\n    request = make(\"b\")\n    assert request.url == want\n";
    quiet(f, before, &table("(\"a\", \"A\"), (\"b\", \"B\")", through));
    let lost = ["deleted-test test_frag"];
    fires(f, before, &table("(\"a\", \"A\")", through), &lost);
    fires(f, before, &table("(\"a\", \"A\"), (\"b\", \"C\")", through), &lost);
    fires(f, before, &table("(\"a\", \"A\"), (\"c\", \"B\")", through), &lost);
    // Another old test of the same text cannot have moved into the table check.
    let two = "def test_frag():\n    want = \"A\"\n    request = make(\"a\")\n    assert request.url == want\n\n\ndef test_frag_b():\n    want = \"B\"\n    request = make(\"b\")\n    assert request.url == want\n";
    quiet(f, two, &table("(\"a\", \"A\"), (\"b\", \"B\")", through));
    fires(f, two, &table("(\"a\", \"A\")", through), &["deleted-test test_frag_b"]);
    fires(f, two, &table("(\"a\", \"A\"), (\"b\", \"C\")", through), &["deleted-test test_frag_b"]);
    let before = "def test_frag():\n    want = \"B\"\n    assert make(\"b\").url == want\n";
    let direct = "    assert make(name).url == want\n";
    quiet(f, before, &table("(\"a\", \"A\"), (\"b\", \"B\")", direct));
    fires(f, before, &table("(\"a\", \"A\")", direct), &lost);
    // A property or keyword of that name is not the column.
    let before = "def test_frag():\n    assert make(\"b\").want == 1\n";
    quiet(f, before, &table("(\"b\", 1)", "    assert make(\"b\").want == 1\n"));
    // A loop over a list built in code has no rows to compare: the text decides
    // (pytest b914ed5979 checked one more folder this way).
    let f = "testing/test_cache.py";
    let before = "def test_keep(tmp):\n    user_file = tmp.joinpath(\"v\", \"a.txt\")\n    clear(tmp)\n    assert user_file.read_text() == \"keep me\"\n";
    let after = "def test_keep(tmp):\n    user_files = [tmp.joinpath(d, \"a.txt\") for d in (\"v\", \"d\")]\n    clear(tmp)\n    for user_file in user_files:\n        assert user_file.read_text() == \"keep me\"\n";
    quiet(f, before, after);
    // A table built in code: an old local whose value the table's text does not
    // hold is not that column, as a literal of the old check would not be.
    let f = "tests/test_frag.py";
    let loaded = "import pytest\n\n\n@pytest.mark.parametrize(\"name, want\", load_cases())\ndef test_frag(name, want):\n    request = make(name)\n    assert request.url == want\n";
    let literal = "def test_frag():\n    assert make(\"b\").url == \"B\"\n";
    let local = "def test_frag():\n    want = \"B\"\n    request = make(\"b\")\n    assert request.url == want\n";
    fires(f, literal, loaded, &lost);
    fires(f, local, loaded, &lost);

    let f = "src/frag.test.js";
    let before = "test('frag', () => {\n  const want = 'B';\n  const r = make('b');\n  expect(r.url).toBe(want);\n});\n";
    let after = |rows: &str| format!("test.each([{rows}])('frag %s', (name, want) => {{\n  const r = make(name);\n  expect(r.url).toBe(want);\n}});\n");
    quiet(f, before, &after("['a', 'A'], ['b', 'B']"));
    fires(f, before, &after("['a', 'A']"), &["deleted-test frag"]);
}

#[test]
fn a_js_table_local_that_may_not_hold_the_call_is_not_written_out() {
    let f = "src/make.test.js";
    let before = "test('two', () => {\n  expect(make(2).v).toBe(4);\n});\n\ntest('three', () => {\n  expect(make(3).v).toBe(6);\n});\n";
    let after = |body: &str| format!("test.each([[2, 4], [3, 6]])('%s', (x, want) => {{\n  const got = make(x);\n{body}}});\n");
    quiet(f, before, &after("  expect(got.v).toBe(want);\n"));
    let both = ["deleted-test three", "deleted-test two"];
    fires(f, before, &after("  [{ v: want }].forEach((got) => {\n    expect(got.v).toBe(want);\n  });\n"), &both);
    fires(f, before, &after("  [{ v: want }].forEach(function (got) {\n    expect(got.v).toBe(want);\n  });\n"), &both);
    fires(f, before, &after("  got.v = want;\n  expect(got.v).toBe(want);\n"), &both);
    fires(f, before, &after("  Object.assign(got, { v: want });\n  expect(got.v).toBe(want);\n"), &both);
}

#[test]
fn a_rust_table_local_shadowed_by_a_closure_is_not_written_out() {
    let f = "tests/tax.rs";
    let before = "#[test]\nfn tax() {\n    assert_eq!(tax(0), 0);\n    assert_eq!(tax(10), 1);\n}\n";
    let after = |body: &str| format!("#[test]\nfn tax() {{\n    for (input, want) in [(0, 0), (10, 1)] {{\n        let got = tax(input);\n{body}    }}\n}}\n");
    quiet(f, before, &after("        assert_eq!(got, want);\n"));
    fires(f, before, &after("        let check = |got: i32| assert_eq!(got, want);\n        check(want);\n"), &["weakened-assertion tax"]);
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
    // Written through a pointer.
    assert!(!found(f, &before, &after("\t\t{0, 0},\n\t\t{10, 1},", "\t\tp := &res\n\t\t*p = c.want\n")).is_empty());
}

#[test]
fn a_go_table_local_shadowed_by_a_closure_is_not_written_out() {
    let f = "pkg/tax_test.go";
    let before = format!("{GO_HEAD}func TestTax(t *testing.T) {{\n\tif Tax(0) != 0 {{\n\t\tt.Error(\"zero\")\n\t}}\n\tif Tax(10) != 1 {{\n\t\tt.Error(\"ten\")\n\t}}\n}}\n");
    let after = |body: &str| {
        format!("{GO_HEAD}func TestTax(t *testing.T) {{\n\tcases := []struct{{ in, want int }}{{\n\t\t{{0, 0}},\n\t\t{{10, 1}},\n\t}}\n\tfor _, c := range cases {{\n{body}\t}}\n}}\n")
    };
    let check = "if res != c.want {\n\t\t\tt.Errorf(\"Tax(%d) = %d\", c.in, res)\n\t\t}";
    quiet(f, &before, &after(&format!("\t\tt.Run(\"x\", func(t *testing.T) {{\n\t\tres := Tax(c.in)\n\t\t{check}\n\t\t}})\n")));
    let shadowed = format!("\t\tres := Tax(c.in)\n\t\tfunc(res int) {{\n\t\t{check}\n\t\t}}(c.want)\n");
    assert!(!found(f, &before, &after(&shadowed)).is_empty());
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

#[test]
fn a_presence_check_is_not_made_by_a_member_of_another_value() {
    let f = "tests/test_models.py";
    let t = |head: &str, body: &str| format!("def test_p({head}):\n{body}");
    let weak = ["weakened-assertion test_p"];
    // The same name, bound to another value: a `with` target, a table parameter.
    fires(f, &t("r", "    assert r\n"), &t("r", "    with other() as r:\n        assert r.code == \"A1\"\n"), &weak);
    fires(f, &t("", "    with make() as r:\n        assert r\n"), &t("", "    with other() as r:\n        assert r.code == \"A1\"\n"), &weak);
    let table = "import pytest\n\n\n@pytest.mark.parametrize(\"r\", [make()])\ndef test_p(r):\n    assert r.code == \"A1\"\n";
    fires(f, &t("r", "    assert r\n"), table, &weak);
    // Not one value: `a + b.code` reads a member of `b`.
    fires(f, &t("a, b", "    assert a + b\n"), &t("a, b", "    assert a + b.code == \"A1\"\n"), &weak);
    // Compared with a bool (`is_empty() == True` says the opposite), with a name
    // set twice, or with what the test itself wrote there.
    let made = t("", "    r = make()\n    assert r\n");
    fires(f, &made, &t("", "    r = make()\n    assert r.is_empty() == True\n"), &weak);
    fires(f, &made, &t("", "    r = make()\n    want = \"A1\"\n    want = \"\"\n    assert r.code == want\n"), &weak);
    fires(f, &made, &t("", "    r = make()\n    r.code = \"A1\"\n    assert r.code == \"A1\"\n"), &weak);
    // Not-None and isinstance are presence checks too.
    quiet(f, &t("", "    r = make()\n    assert r is not None\n"), &t("", "    r = make()\n    assert r.code == \"A1\"\n"));
    quiet(f, &t("", "    r = make()\n    assert isinstance(r, Order)\n"), &t("", "    r = make()\n    assert r.code == \"A1\"\n"));
}

#[test]
fn a_js_presence_check_is_made_only_by_a_member_compared_with_a_literal() {
    let f = "src/parse.test.js";
    let t = |check: &str| format!("test('parses', () => {{\n  const result = parse('x');\n  {check}\n}});\n");
    let truthy = t("expect(result).toBeTruthy();");
    quiet(f, &truthy, &t("expect(result.name).toBe('x');"));
    quiet(f, &truthy, &t("expect(result.tags).toEqual(['a', 'b']);"));
    let weak = ["weakened-assertion parses"];
    // `(0).name` is `undefined`, and so may `other.name` be.
    fires(f, &truthy, &t("expect(result.name).toBe(other.name);"), &weak);
    fires(f, &truthy, &t("expect(result.isEmpty()).toBe(true);"), &weak);
    fires(f, &truthy, &t("[{ name: 'x' }].forEach((result) => expect(result.name).toBe('x'));"), &weak);
    // Visible and in the document say more than there.
    fires(f, &t("expect(result).toBeVisible();"), &t("expect(result.id).toBe('x');"), &weak);
    fires(f, &t("expect(result).toBeInTheDocument();"), &t("expect(result.id).toBe('x');"), &weak);
}

#[test]
fn a_go_or_rust_presence_check_made_by_a_member_that_fails_without_it_is_quiet() {
    let f = "pkg/find_test.go";
    let go = |check: &str| {
        format!("package pkg\n\nimport (\n\t\"testing\"\n\n\t\"github.com/stretchr/testify/assert\"\n)\n\nfunc TestFind(t *testing.T) {{\n\tr := Find()\n\t{check}\n}}\n")
    };
    quiet(f, &go("assert.NotNil(t, r)"), &go("assert.Equal(t, \"A1\", r.Code)"));
    quiet(f, &go("assert.Error(t, r)"), &go("assert.Equal(t, \"boom\", r.Error())"));
    // A nil map reads as zero values, which `other` may hold too.
    fires(f, &go("assert.NotNil(t, r)"), &go("assert.Equal(t, other[\"k\"], r[\"k\"])"), &["weakened-assertion TestFind"]);

    let f = "tests/find.rs";
    let rs = |check: &str| format!("#[test]\nfn find() {{\n    let r = lookup();\n    {check}\n}}\n");
    quiet(f, &rs("assert!(r.is_some());"), &rs("assert_eq!(r.unwrap().code, \"A1\");"));
    quiet(f, &rs("assert!(!r.is_empty());"), &rs("assert_eq!(r[0], 3);"));
    // `get` works on an empty vector: the check passes on one.
    fires(f, &rs("assert!(!r.is_empty());"), &rs("assert_eq!(r.get(0).copied().unwrap_or(3), 3);"), &["weakened-assertion find"]);
}
