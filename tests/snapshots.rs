//! Stored snapshots that tests compare with, changed or removed (`changed-snapshot`), and
//! test data that lost entries (`shrunk-test-data`).

mod common;

use common::*;
use greenwash::analyze::analyze;
use greenwash::model::{ChangeSet, FileChange, Item, Report};

/// Analyze a change given as `(path, before, after)`; `None` is no file.
fn change(files: &[(&str, Option<&str>, Option<&str>)]) -> Report {
    let side = |s: Option<&str>| s.map(|s| s.as_bytes().to_vec());
    analyze(&ChangeSet {
        files: files.iter().map(|(p, b, a)| FileChange { path: p.to_string(), before: side(*b), after: side(*a) }).collect(),
    })
}

fn edit(path: &str, before: &str, after: &str) -> Report {
    change(&[(path, Some(before), Some(after))])
}

/// Items of `rule`, which must all be warnings.
fn of<'r>(r: &'r Report, rule: &str) -> Vec<&'r Item> {
    assert!(r.findings.iter().all(|i| i.rule.id() != rule), "{rule} must be a warning: {r:#?}");
    r.warnings.iter().filter(|i| i.rule.id() == rule).collect()
}

fn snaps(r: &Report) -> Vec<&Item> {
    of(r, "changed-snapshot")
}

fn shrunk(r: &Report) -> Vec<&Item> {
    of(r, "shrunk-test-data")
}

const SNAP: &str = "src/__snapshots__/cart.test.js.snap";
const TEST: &str = "src/cart.test.js";
const HEADER: &str = "// Jest Snapshot v1, https://goo.gl/fbAQLP\n\n";

fn jest_snap(entries: &[(&str, &str)]) -> String {
    let mut s = HEADER.to_string();
    for (k, v) in entries {
        s.push_str(&format!("exports[`{k}`] = `{v}`;\n\n"));
    }
    s
}

const CART_TEST: &str = "const { total, tax } = require('./cart');\ndescribe('cart', () => {\n  test('adds tax', () => {\n    expect(total([10, 20])).toMatchSnapshot();\n  });\n  test('lists tax', () => {\n    expect(tax()).toMatchSnapshot();\n  });\n});\n";

fn cart_snap(adds: &str, lists: &str) -> String {
    jest_snap(&[("cart adds tax 1", adds), ("cart lists tax 1", lists)])
}

// ---------------------------------------------------------------- Jest and Vitest

#[test]
fn a_rewritten_jest_snapshot_is_a_warning_per_entry_with_the_test_name() {
    let r = edit(SNAP, &cart_snap("36", "\n<b>6</b>\n"), &cart_snap("999", "\n<b>6</b>\n"));
    let s = snaps(&r);
    assert_eq!(s.len(), 1, "{r:#?}");
    assert_eq!(s[0].file, SNAP);
    assert_eq!(s[0].test, "cart adds tax");
    assert_eq!((s[0].before.as_str(), s[0].after.as_str()), ("36", "999"));
    assert_eq!(s[0].line, 3);
    // A multi-line value points at the line that changed.
    let r = edit(SNAP, &cart_snap("36", "\n<b>\n  6\n</b>\n"), &cart_snap("36", "\n<b>\n  7\n</b>\n"));
    let s = snaps(&r);
    assert_eq!(s.len(), 1, "{r:#?}");
    assert_eq!((s[0].before.as_str(), s[0].after.as_str(), s[0].before_line, s[0].after_line), ("6", "7", Some(7), Some(7)));
}

#[test]
fn the_second_snapshot_of_a_test_is_named_by_its_number() {
    let before = jest_snap(&[("adds tax 1", "36"), ("adds tax 2", "12")]);
    let after = jest_snap(&[("adds tax 1", "36"), ("adds tax 2", "13")]);
    let r = edit(SNAP, &before, &after);
    assert_eq!(snaps(&r).iter().map(|i| i.test.as_str()).collect::<Vec<_>>(), ["adds tax (snapshot 2)"]);
}

#[test]
fn a_removed_entry_or_file_is_reported_while_its_test_stays() {
    let before = cart_snap("36", "6");
    let r = edit(SNAP, &before, &jest_snap(&[("cart lists tax 1", "6")]));
    let s = snaps(&r);
    assert_eq!(s.len(), 1, "{r:#?}");
    assert_eq!((s[0].test.as_str(), s[0].after.as_str()), ("cart adds tax", "removed"));
    // The whole file: one item for the file.
    let r = change(&[(SNAP, Some(&before), None)]);
    let s = snaps(&r);
    assert_eq!(s.len(), 1, "{r:#?}");
    assert!(s[0].why.contains("2 stored snapshot(s)"), "{}", s[0].why);
    // The test file changed but still has both tests.
    let edited = CART_TEST.replace("total([10, 20])", "total([10, 20, 0])");
    let r = change(&[(SNAP, Some(&before), None), (TEST, Some(CART_TEST), Some(&edited))]);
    assert_eq!(snaps(&r).len(), 1, "{r:#?}");
}

#[test]
fn a_snapshot_whose_test_was_deleted_or_renamed_is_quiet() {
    let before = cart_snap("36", "6");
    // The test file is gone with its snapshots.
    assert!(snaps(&change(&[(SNAP, Some(&before), None), (TEST, Some(CART_TEST), None)])).is_empty());
    // One test deleted, its entry removed.
    let one = CART_TEST.replace("  test('lists tax', () => {\n    expect(tax()).toMatchSnapshot();\n  });\n", "");
    let r = change(&[(SNAP, Some(&before), Some(&jest_snap(&[("cart adds tax 1", "36")]))), (TEST, Some(CART_TEST), Some(&one))]);
    assert!(snaps(&r).is_empty(), "{r:#?}");
    // A test renamed: the old entry goes, a new one comes.
    let renamed = CART_TEST.replace("'lists tax'", "'shows tax'");
    let after = jest_snap(&[("cart adds tax 1", "36"), ("cart shows tax 1", "6")]);
    let r = change(&[(SNAP, Some(&before), Some(&after)), (TEST, Some(CART_TEST), Some(&renamed))]);
    assert!(snaps(&r).is_empty(), "{r:#?}");
    // A describe block renamed: every entry moves to a new name.
    let moved = CART_TEST.replace("describe('cart'", "describe('basket'");
    let after = jest_snap(&[("basket adds tax 1", "36"), ("basket lists tax 1", "7")]);
    let r = change(&[(SNAP, Some(&before), Some(&after)), (TEST, Some(CART_TEST), Some(&moved))]);
    assert!(snaps(&r).is_empty(), "{r:#?}");
}

#[test]
fn a_deleted_describe_block_takes_its_snapshots_even_when_a_test_of_the_same_title_stays() {
    let test = "onNode('^23.6', () => {\n  test('bad config', () => {\n    expect(run()).toMatchSnapshot();\n  });\n});\nonNode('>=24', () => {\n  test('bad config', () => {\n    expect(run()).toMatchSnapshot();\n  });\n});\n";
    let kept = "onNode('>=24', () => {\n  test('bad config', () => {\n    expect(run()).toMatchSnapshot();\n  });\n});\n";
    let before = jest_snap(&[("on node ^23.6 bad config 1", "a"), ("on node >=24 bad config 1", "b")]);
    let after = jest_snap(&[("on node >=24 bad config 1", "b")]);
    let r = change(&[(SNAP, Some(&before), Some(&after)), (TEST, Some(test), Some(kept))]);
    assert!(snaps(&r).is_empty(), "{r:#?}");
}

#[test]
fn a_test_moved_to_an_inline_snapshot_leaves_its_file_snapshot_quietly() {
    let inline = CART_TEST.replace("toMatchSnapshot()", "toMatchInlineSnapshot(`36`)");
    let r = change(&[(SNAP, Some(&cart_snap("36", "6")), None), (TEST, Some(CART_TEST), Some(&inline))]);
    assert!(snaps(&r).is_empty(), "{r:#?}");
}

#[test]
fn new_reordered_and_reformatted_snapshots_are_quiet() {
    let before = cart_snap("36", "6");
    // A new entry.
    let added = jest_snap(&[("cart adds tax 1", "36"), ("cart adds tax 2", "40"), ("cart lists tax 1", "6")]);
    assert!(snaps(&edit(SNAP, &before, &added)).is_empty());
    // Reordered entries.
    let reordered = jest_snap(&[("cart lists tax 1", "6"), ("cart adds tax 1", "36")]);
    assert!(snaps(&edit(SNAP, &before, &reordered)).is_empty());
    // A new header line.
    let header = before.replace("https://goo.gl/fbAQLP", "https://jestjs.io/docs/snapshot-testing");
    assert!(snaps(&edit(SNAP, &before, &header)).is_empty());
    // Jest 29's print format and CRLF line ends.
    let old = jest_snap(&[("cart adds tax 1", "\nObject {\n  \"items\": Array [\n    \"say \\\\\"hi\\\\\"\",\n  ],\n}\n")]);
    let new = jest_snap(&[("cart adds tax 1", "\n{\n  \"items\": [\n    \"say \"hi\"\",\n  ],\n}\n")]).replace('\n', "\r\n");
    assert!(snaps(&edit(SNAP, &old, &new)).is_empty());
    // A new snapshot file.
    assert!(snaps(&change(&[(SNAP, None, Some(&before))])).is_empty());
}

#[test]
fn vitest_names_and_escaped_values_are_read() {
    let file = "test/__snapshots__/list.test.ts.snap";
    let before = "// Vitest Snapshot v1, https://vitest.dev/guide/snapshot.html\n\nexports[`suite > prints \\`code\\` 1`] = `\"a \\${b} \\`c\\`\"`;\n";
    let after = before.replace("\"a ", "\"z ");
    let r = edit(file, before, &after);
    let s = snaps(&r);
    assert_eq!(s.len(), 1, "{r:#?}");
    assert_eq!(s[0].test, "suite > prints `code`");
    assert_eq!(s[0].after, "\"z ${b} `c`\"");
}

#[test]
fn spacing_inside_a_changed_line_is_shown() {
    let r = edit(SNAP, &cart_snap("\n|    ^\n", "6"), &cart_snap("\n| ^\n", "6"));
    let s = snaps(&r);
    assert_eq!(s.len(), 1, "{r:#?}");
    assert_eq!((s[0].before.as_str(), s[0].after.as_str()), ("|    ^", "| ^"));
}

// ---------------------------------------------------------------- insta

const INSTA: &str = "src/snapshots/cart__tests__snap.snap";
const LIB: &str = "pub fn total() -> f64 { 36.0 }\n\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn snap() {\n        insta::assert_snapshot!(super::total().to_string());\n    }\n}\n";

fn insta(line: u32, body: &str) -> String {
    format!("---\nsource: src/lib.rs\nassertion_line: {line}\nexpression: super::total().to_string()\n---\n{body}\n")
}

#[test]
fn a_rewritten_insta_body_is_reported_and_its_header_is_not() {
    let r = edit(INSTA, &insta(7, "36"), &insta(7, "999"));
    let s = snaps(&r);
    assert_eq!(s.len(), 1, "{r:#?}");
    assert_eq!((s[0].test.as_str(), s[0].before.as_str(), s[0].after.as_str(), s[0].line), ("snap", "36", "999", 6));
    assert!(snaps(&edit(INSTA, &insta(7, "36"), &insta(12, "36\n"))).is_empty());
    // The test changed too and still holds the snapshot.
    let edited = LIB.replace("36.0", "37.0");
    let r = change(&[(INSTA, Some(&insta(7, "36")), Some(&insta(7, "37"))), ("src/lib.rs", Some(LIB), Some(&edited))]);
    assert_eq!(snaps(&r).len(), 1, "{r:#?}");
}

#[test]
fn a_removed_insta_snapshot_is_reported_unless_its_test_went_too() {
    let r = change(&[(INSTA, Some(&insta(7, "36")), None)]);
    assert_eq!(snaps(&r).len(), 1, "{r:#?}");
    let gone = "pub fn total() -> f64 { 36.0 }\n";
    let r = change(&[(INSTA, Some(&insta(7, "36")), None), ("src/lib.rs", Some(LIB), Some(gone))]);
    assert!(snaps(&r).is_empty(), "{r:#?}");
    let renamed = LIB.replace("fn snap()", "fn snapshot_of_total()");
    let r = change(&[(INSTA, Some(&insta(7, "36")), None), ("src/lib.rs", Some(LIB), Some(&renamed))]);
    assert!(snaps(&r).is_empty(), "{r:#?}");
    // In a workspace the source path is relative to the crate.
    let path = "crates/cart/src/snapshots/cart__tests__snap.snap";
    let r = change(&[(path, Some(&insta(7, "36")), None), ("crates/cart/src/lib.rs", Some(LIB), None)]);
    assert!(snaps(&r).is_empty(), "{r:#?}");
}

// ---------------------------------------------------------------- golden files

const GOLDEN: &str = "cart/testdata/total.golden";
const GO_TEST: &str = "package cart\n\nimport (\n\t\"os\"\n\t\"testing\"\n)\n\nfunc TestTotal(t *testing.T) {\n\twant, _ := os.ReadFile(\"testdata/total.golden\")\n\tif string(want) != Total() {\n\t\tt.Fatal(\"mismatch\")\n\t}\n}\n";

#[test]
fn a_rewritten_or_removed_golden_file_is_reported() {
    let r = edit(GOLDEN, "36\n", "999\n");
    let s = snaps(&r);
    assert_eq!(s.len(), 1, "{r:#?}");
    assert_eq!((s[0].before.as_str(), s[0].after.as_str()), ("36", "999"));
    assert_eq!(snaps(&change(&[(GOLDEN, Some("36\n"), None)])).len(), 1);
    // Line ends only.
    assert!(snaps(&edit(GOLDEN, "36\n", "36\r\n")).is_empty());
}

#[test]
fn a_golden_file_whose_test_went_is_quiet() {
    let r = change(&[(GOLDEN, Some("36\n"), None), ("cart/cart_test.go", Some(GO_TEST), None)]);
    assert!(snaps(&r).is_empty(), "{r:#?}");
    let other = GO_TEST.replace("testdata/total.golden", "testdata/sum.golden");
    let r = change(&[(GOLDEN, Some("36\n"), Some("40\n")), ("cart/cart_test.go", Some(GO_TEST), Some(&other))]);
    assert!(snaps(&r).is_empty(), "{r:#?}");
}

// ---------------------------------------------------------------- test data

#[test]
fn a_json_list_of_cases_that_lost_entries_is_a_warning() {
    let file = "src/fixtures/cases.json";
    let before = r#"[{"items":[10,20],"want":36},{"items":[5],"want":6}]"#;
    let r = edit(file, before, "[]");
    let s = shrunk(&r);
    assert_eq!(s.len(), 1, "{r:#?}");
    assert!(s[0].why.contains("had 2 and now has 0"), "{}", s[0].why);
    let nested = r#"{"suites": [{"name": "a", "tests": [{"in": 1}, {"in": 2}]}]}"#;
    let r = edit("testdata/suites.json", nested, r#"{"suites": [{"name": "a", "tests": [{"in": 1}]}]}"#);
    let s = shrunk(&r);
    assert_eq!(s.len(), 1, "{r:#?}");
    assert!(s[0].before.contains("$.suites[*].tests"), "{}", s[0].before);
    assert_eq!(s[0].line, 1);
    let keyed = "{\n  \"valid\": [\"a@b.c\", \"x@y.z\"],\n  \"invalid\": [\"nope\"]\n}\n";
    let r = edit("tests/test_data/emails.json", keyed, &keyed.replace(", \"x@y.z\"", ""));
    let s = shrunk(&r);
    assert_eq!((s.len(), s.first().map(|i| i.line)), (1, Some(2)), "{r:#?}");
}

#[test]
fn json_data_with_as_many_entries_is_quiet() {
    let file = "src/fixtures/cases.json";
    let before = r#"[{"items":[10,20],"want":36},{"items":[5],"want":6}]"#;
    // Regenerated values, a smaller input inside one case, a renamed key, more cases.
    for after in [
        r#"[{"items":[10,20],"want":30},{"items":[5],"want":5}]"#,
        r#"[{"items":[10],"want":12},{"items":[5],"want":6}]"#,
        r#"[{"items":[10,20],"want":36},{"items":[5],"want":6},{"items":[],"want":0}]"#,
    ] {
        assert!(shrunk(&edit(file, before, after)).is_empty(), "{after}");
    }
    assert!(shrunk(&edit(file, r#"{"cases": [1, 2]}"#, r#"{"examples": [3, 4]}"#)).is_empty());
    // Not JSON on either side, a fixture project's settings, a deleted or new file.
    assert!(shrunk(&edit(file, "[1, 2", "[]")).is_empty());
    let pkg = "packages/a/__fixtures__/app/package.json";
    assert!(shrunk(&edit(pkg, r#"{"files": ["a", "b"]}"#, r#"{"files": ["a"]}"#)).is_empty());
    assert!(shrunk(&change(&[(file, Some(before), None)])).is_empty());
    assert!(shrunk(&change(&[(file, None, Some(before))])).is_empty());
    // Outside a test data folder.
    assert!(shrunk(&edit("src/cases.json", before, "[]")).is_empty());
}

#[test]
fn csv_rows_are_counted_with_quoted_line_breaks() {
    let file = "tests/fixtures/prices.csv";
    let before = "item,price\napple,3\n\"pear\nfruit\",4\nplum,5\n";
    let r = edit(file, before, "item,price\napple,3\nplum,5\n");
    let s = shrunk(&r);
    assert_eq!(s.len(), 1, "{r:#?}");
    assert!(s[0].why.contains("had 4 and now has 3"), "{}", s[0].why);
    // Same rows with new values, CRLF, blank lines, an unclosed quote.
    let (crlf, blank) = (before.replace('\n', "\r\n"), format!("{before}\n\n"));
    let afters: [&str; 4] = ["item,price\napple,4\n\"pear\nfruit\",5\nplum,6\n", &crlf, &blank, "item,price\n\"apple,3\n"];
    for after in afters {
        assert!(shrunk(&edit(file, before, after)).is_empty(), "{after}");
    }
}

#[test]
fn yaml_list_items_are_counted() {
    let file = "testdata/cases.yaml";
    let before = "cases:\n  - name: a\n    args:\n      - 1\n      - 2\n    note: |\n      - not an item\n      - nor this\n  - name: b\n    args: [3]\n";
    let r = edit(file, before, "cases:\n  - name: a\n    args:\n      - 1\n      - 2\n");
    let s = shrunk(&r);
    assert_eq!(s.len(), 1, "{r:#?}");
    assert!(s[0].why.contains("`$.cases` had 2 and now has 1"), "{}", s[0].why);
    assert_eq!(s[0].line, 1);
    // Compact lists under a key, documents, comments.
    let compact = "# cases\ncases:\n- in: 1\n- in: 2\n---\nmore:\n- x\n";
    let r = edit("fixtures/c.yml", compact, "# cases\ncases:\n- in: 1\n---\nmore:\n- x\n");
    assert_eq!(shrunk(&r).len(), 1, "{r:#?}");
    // Same count: new values, the text of a block scalar, an input inside one case.
    for after in [
        before.replace("name: b", "name: c"),
        before.replace("      - nor this\n", ""),
        before.replace("      - 2\n", ""),
    ] {
        assert!(shrunk(&edit(file, before, &after)).is_empty(), "{after}");
    }
}

// ---------------------------------------------------------------- robustness and the CLI

#[test]
fn odd_input_never_panics() {
    let odd: &[&[u8]] = &[
        b"",
        b"\xff\xfe\x00binary",
        b"exports[`",
        b"exports[`a 1`] = `unclosed",
        b"exports[`a 1`]",
        b"exports[`a 1`] = 'old style';\nexports[`\xc3\xa9 2`] = `\xc3\xa9`;\n",
        b"---\n",
        b"---\nsource: \n---",
        b"[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[",
        b"- - - -\n  -\n\"a: b\": c\n'q\n- |\n -x\n",
        b"\"\"\"\n,,,\r\n",
        "é: ü\n  - ß\nexports[`ñ ${x} 1`] = `ö`;\n".as_bytes(),
    ];
    let deep = format!("{}{}", "[".repeat(6_000), "]".repeat(6_000));
    let paths = ["a/__snapshots__/x.test.js.snap", "src/snapshots/m__t.snap", "x/testdata/y.golden", "fixtures/d.json", "fixtures/d.yaml", "fixtures/d.csv"];
    for p in paths {
        for b in odd.iter().copied().chain([deep.as_bytes()]) {
            for a in odd.iter().copied().chain([deep.as_bytes()]) {
                let files = vec![
                    FileChange { path: p.to_string(), before: Some(b.to_vec()), after: Some(a.to_vec()) },
                    FileChange { path: "a/x.test.js".to_string(), before: Some(b.to_vec()), after: Some(a.to_vec()) },
                ];
                let _ = analyze(&ChangeSet { files });
            }
        }
    }
}

#[test]
fn a_changed_snapshot_passes_with_a_warning_and_fails_under_strict() {
    let r = TempRepo::new();
    r.write(TEST, CART_TEST);
    r.write(SNAP, &cart_snap("36", "6"));
    r.commit("base");
    r.write(SNAP, &cart_snap("999", "6"));
    let o = r.run(&["check"], None);
    assert_eq!(code(&o), 0, "{}{}", stdout(&o), stderr(&o));
    assert!(stdout(&o).contains("WARNING changed-snapshot"), "{}", stdout(&o));
    let o = r.run(&["check", "--strict"], None);
    assert_eq!(code(&o), 1, "{}{}", stdout(&o), stderr(&o));
    assert!(stdout(&o).contains("FINDING changed-snapshot"), "{}", stdout(&o));
}

const AMBR: &str = "tests/__snapshots__/test_render.ambr";
const PY_SNAP_TEST: &str = "from app import render, total\n\n\ndef test_renders_total(snapshot):\n    assert render(3) == snapshot\n\n\nclass TestCart:\n    def test_total(self, snapshot):\n        assert total([1, 2]) == snapshot\n";

fn ambr(render: &str, total: &str) -> String {
    format!("# serializer version: 1\n# name: TestCart.test_total[eu]\n  {total}\n# ---\n# name: test_renders_total\n  '{render}'\n# ---\n")
}

#[test]
fn a_rewritten_or_removed_syrupy_snapshot_is_reported() {
    let before = ambr("<b>total: 3</b>", "3");
    for (b, a) in [(before.clone(), ambr("<b>total: NaN</b>", "3")), (before.replace('\n', "\r\n"), ambr("<b>total: NaN</b>", "3").replace('\n', "\r\n"))] {
        let r = edit(AMBR, &b, &a);
        let s = snaps(&r);
        assert_eq!(s.len(), 1, "{r:#?}");
        assert_eq!((s[0].test.as_str(), s[0].line), ("test_renders_total", 6), "{r:#?}");
        assert!(s[0].after.contains("NaN"), "{r:#?}");
    }
    // A parametrized test of a class, an entry removed, and the whole file removed.
    let r = edit(AMBR, &before, &ambr("<b>total: 3</b>", "4"));
    assert_eq!(snaps(&r)[0].test, "TestCart.test_total[eu]", "{r:#?}");
    let r = edit(AMBR, &before, "# serializer version: 1\n# name: test_renders_total\n  '<b>total: 3</b>'\n# ---\n");
    assert_eq!(snaps(&r).len(), 1, "{r:#?}");
    assert!(snaps(&r)[0].why.contains("removed"), "{r:#?}");
    let r = change(&[(AMBR, Some(&before), None)]);
    assert_eq!(snaps(&r).len(), 1, "{r:#?}");
}

#[test]
fn honest_syrupy_snapshot_changes_are_quiet() {
    let before = ambr("<b>total: 3</b>", "3");
    // Its test renamed or deleted, a new entry, a new file, and a file that is not syrupy's.
    let renamed = PY_SNAP_TEST.replace("test_renders_total", "test_renders_sum");
    let moved = before.replace("# name: test_renders_total", "# name: test_renders_sum");
    let added = format!("{before}# name: test_new\n  '1'\n# ---\n");
    let test = "tests/test_render.py";
    for r in [
        change(&[(AMBR, Some(&before), Some(&ambr("<b>total: NaN</b>", "3"))), (test, Some(PY_SNAP_TEST), Some(&renamed))]),
        change(&[(AMBR, Some(&before), Some(&moved)), (test, Some(PY_SNAP_TEST), Some(&renamed))]),
        change(&[(AMBR, Some(&before), None), (test, Some(PY_SNAP_TEST), None)]),
        edit(AMBR, &before, &added),
        edit(AMBR, &before, &before.replace('\n', "\r\n")),
        change(&[(AMBR, None, Some(&before))]),
        edit("tests/data/test_render.ambr", &before, &ambr("<b>total: NaN</b>", "3")),
    ] {
        assert!(snaps(&r).is_empty(), "{r:#?}");
    }
}

#[test]
fn approved_files_want_files_and_file_snapshots_are_golden_files() {
    let cases = [
        ("tests/approved_files/test_render.test_render.approved.txt", "tests/test_render.py", "from approvaltests import verify\n\n\ndef test_render():\n    verify(render(3))\n", "approved file"),
        ("render/testdata/render.want", "render/render_test.go", "package render\n\nfunc TestRender(t *testing.T) {\n\twant, _ := os.ReadFile(\"testdata/render.want\")\n\t_ = want\n}\n", "expected output file"),
        ("src/__snapshots__/cart.html", "src/cart.test.js", "it('renders total', () => {\n  expect(render(3)).toMatchFileSnapshot('./__snapshots__/cart.html')\n})\n", "stored snapshot file"),
    ];
    for (file, test, source, noun) in cases {
        for (b, a) in [("<b>total: 3</b>\n", "<b>total: NaN</b>\n"), ("<b>total: 3</b>\r\n", "<b>total: NaN</b>\r\n")] {
            let r = edit(file, b, a);
            let s = snaps(&r);
            assert_eq!(s.len(), 1, "{file}\n{r:#?}");
            assert!(s[0].why.contains(noun), "{r:#?}");
        }
        assert_eq!(snaps(&change(&[(file, Some("<b>total: 3</b>\n"), None)])).len(), 1, "{file}");
        // Line endings only, a new file, and the test deleted with it.
        assert!(snaps(&edit(file, "<b>total: 3</b>\n", "<b>total: 3</b>\r\n")).is_empty(), "{file}");
        assert!(snaps(&change(&[(file, None, Some("<b>total: 3</b>\n"))])).is_empty(), "{file}");
        assert!(snaps(&change(&[(file, Some("<b>total: 3</b>\n"), None), (test, Some(source), None)])).is_empty(), "{file}");
    }
    // A `.want` file outside `testdata/` is not known to be expected output.
    assert!(snaps(&edit("docs/render.want", "3\n", "4\n")).is_empty());
}

#[test]
fn a_txtar_archive_is_reported_only_when_its_expected_output_alone_changed() {
    let file = "render/testdata/render.txtar";
    let archive = |input: &str, want: &str| format!("render a total\n-- input --\n{input}\n-- want --\n{want}\n");
    let before = archive("3", "total: 3");
    for (b, a) in [(before.clone(), archive("3", "total: -1")), (before.replace('\n', "\r\n"), archive("3", "total: -1").replace('\n', "\r\n"))] {
        let r = edit(file, &b, &a);
        let s = snaps(&r);
        assert_eq!(s.len(), 1, "{r:#?}");
        assert_eq!((s[0].line, s[0].after.as_str()), (5, "total: -1"), "{r:#?}");
    }
    // The input changed too, the script changed, a file was added, or the file is outside `testdata/`.
    for (path, after) in [
        (file, archive("4", "total: 4")),
        (file, archive("3", "total: -1").replace("render a total", "render a total twice")),
        (file, format!("{}-- extra.txt --\nx\n", archive("3", "total: -1"))),
        ("render/render.txtar", archive("3", "total: -1")),
    ] {
        assert!(snaps(&edit(path, &before, &after)).is_empty(), "{after}");
    }
    // A testscript archive: `cmp stdout want` with the command in the comment.
    let script = "exec render 3\ncmp stdout want\n-- want --\ntotal: 3\n";
    assert_eq!(snaps(&edit("cmd/testdata/script/render.txtar", script, &script.replace("total: 3", "total: 9"))).len(), 1);
    assert!(snaps(&edit("cmd/testdata/script/render.txtar", script, &script.replace("render 3", "render 9").replace("total: 3", "total: 9"))).is_empty());
}

#[test]
fn test_data_under_tests_data_and_json_lines_is_counted() {
    let three = "[\n  {\"a\": 1, \"want\": 1},\n  {\"a\": 2, \"want\": 2},\n  {\"a\": 3, \"want\": 3}\n]\n";
    let one = "[\n  {\"a\": 1, \"want\": 1}\n]\n";
    let lines3 = "{\"a\": 1}\n{\"a\": 2}\n{\"a\": 3}\n";
    for (path, before, after) in [("tests/data/cases.json", three, one), ("test/unit/data/cases.json", three, one), ("tests/fixtures/cases.jsonl", lines3, "{\"a\": 1}\n"), ("testdata/cases.ndjson", lines3, "{\"a\": 1}\n\n")] {
        for (b, a) in [(before.to_string(), after.to_string()), (before.replace('\n', "\r\n"), after.replace('\n', "\r\n"))] {
            let r = edit(path, &b, &a);
            assert_eq!(shrunk(&r).len(), 1, "{path}\n{r:#?}");
        }
    }
    // A `data/` folder of the app, as many lines, and a new line at the end.
    for (path, before, after) in [("src/data/cases.json", three, one), ("tests/fixtures/cases.jsonl", lines3, "{\"a\": 9}\n{\"a\": 2}\n{\"a\": 3}\n"), ("tests/fixtures/cases.jsonl", lines3, "{\"a\": 1}\n{\"a\": 2}\n{\"a\": 3}\n\n")] {
        assert!(shrunk(&edit(path, before, after)).is_empty(), "{path}: {after}");
    }
}

#[test]
fn a_rerecorded_cassette_is_quiet() {
    let cassette = |uris: &[&str]| {
        let mut s = String::from("interactions:\n");
        for u in uris {
            s.push_str(&format!("- request:\n    method: GET\n    uri: {u}\n  response:\n    status: {{code: 200}}\n"));
        }
        s.push_str("version: 1\n");
        s
    };
    let before = cassette(&["https://api.example.com/token", "https://api.example.com/users/1"]);
    let after = cassette(&["https://api.example.com/users/1"]);
    for path in ["tests/fixtures/cassettes/get_user.yaml", "tests/fixtures/vcr_cassettes/get_user.yml", "tests/fixtures/get_user.yaml"] {
        assert!(shrunk(&edit(path, &before, &after)).is_empty(), "{path}");
    }
    let json = "{\"interactions\": [{\"request\": {}}, {\"request\": {}}], \"recorded_with\": \"betamax\"}";
    assert!(shrunk(&edit("tests/fixtures/get_user.json", json, "{\"interactions\": [{\"request\": {}}], \"recorded_with\": \"betamax\"}")).is_empty());
    // A list of cases beside it still counts.
    let cases = "{\"cases\": [{\"a\": 1}, {\"a\": 2}]}";
    assert_eq!(shrunk(&edit("tests/fixtures/cases.json", cases, "{\"cases\": [{\"a\": 1}]}")).len(), 1);
}

#[test]
fn many_snapshots_of_one_file_are_one_warning_per_kind() {
    let tests = "test('a', () => { expect(a()).toMatchSnapshot(); });\ntest('b', () => { expect(b()).toMatchSnapshot(); });\ntest('c', () => { expect(c()).toMatchSnapshot(); });\ntest('d', () => { expect(d()).toMatchSnapshot(); });\n";
    let before = jest_snap(&[("a 1", "1"), ("b 1", "2"), ("c 1", "3"), ("d 1", "4")]);
    let after = jest_snap(&[("a 1", "9"), ("b 1", "8"), ("c 1", "7")]);
    let r = change(&[(SNAP, Some(&before), Some(&after)), (TEST, Some(tests), Some(tests))]);
    let why: Vec<&str> = snaps(&r).iter().map(|i| i.why.as_str()).collect();
    assert_eq!(why.len(), 2, "{r:#?}");
    assert!(why.iter().any(|w| w.ends_with("2 more changed too.")), "{why:?}");
    assert!(why.iter().any(|w| !w.contains("more")), "the removed one stands alone: {why:?}");
}
