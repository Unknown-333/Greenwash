//! The Jest / Vitest extractor through the whole engine: in-memory changes and the
//! exact rules they produce. Each cheat comes with an honest variant that stays clean.

use greenwash::analyze::{analyze, parse_file};
use greenwash::model::{ChangeSet, FileChange, Item, Report};

const FILE: &str = "src/x.test.js";

/// Analyze a change of several files: `(path, before, after)`, `None` where the file does not exist.
fn change(files: &[(&str, Option<&str>, Option<&str>)]) -> Report {
    let cs = ChangeSet {
        files: files
            .iter()
            .map(|(p, b, a)| FileChange {
                path: p.to_string(),
                before: b.map(|s| s.as_bytes().to_vec()),
                after: a.map(|s| s.as_bytes().to_vec()),
            })
            .collect(),
    };
    analyze(&cs)
}

fn run(before: &str, after: &str) -> Report {
    change(&[(FILE, Some(before), Some(after))])
}

fn rules(items: &[Item]) -> Vec<&'static str> {
    items.iter().map(|i| i.rule.id()).collect()
}

/// Exactly these findings and warnings, in report order.
fn check(r: &Report, findings: &[&str], warnings: &[&str]) {
    assert_eq!(rules(&r.findings), findings, "findings differ: {r:#?}");
    assert_eq!(rules(&r.warnings), warnings, "warnings differ: {r:#?}");
}

// 1. Tagged-template tables (review 8).

const ADD_BEFORE: &str = r#"import { add } from './add';

test('adds 1 and 2', () => {
  expect(add(1, 2)).toBe(3);
});

test('adds 2 and 5', () => {
  expect(add(2, 5)).toBe(7);
});
"#;

#[test]
fn tests_merged_into_a_template_table_are_kept() {
    let after = r#"import { add } from './add';

test.each`
  a    | b    | expected
  ${1} | ${2} | ${3}
  ${2} | ${5} | ${7}
`('adds $a and $b', ({ a, b, expected }) => {
  expect(add(a, b)).toBe(expected);
});
"#;
    check(&run(ADD_BEFORE, after), &[], &[]);
}

#[test]
fn a_row_missing_from_the_template_table_is_a_deleted_test() {
    let after = r#"import { add } from './add';

test.each`
  a    | b    | expected
  ${1} | ${2} | ${3}
`('adds $a and $b', ({ a, b, expected }) => {
  expect(add(a, b)).toBe(expected);
});
"#;
    let r = run(ADD_BEFORE, after);
    check(&r, &["deleted-test"], &[]);
    assert_eq!(r.findings[0].test, "adds 2 and 5");
}

#[test]
fn tests_merged_into_a_describe_each_template_are_kept() {
    let before = r#"import { add } from './add';

describe('add', () => {
  test('1 + 2', () => {
    expect(add(1, 2)).toBe(3);
  });
});
"#;
    let after = r#"import { add } from './add';

describe.each`
  a    | b    | expected
  ${1} | ${2} | ${3}
`('add($a, $b)', ({ a, b, expected }) => {
  test('sums', () => {
    expect(add(a, b)).toBe(expected);
  });
});
"#;
    check(&run(before, after), &[], &[]);
}

// 2. A predicate compared with true / false (review 10).

#[test]
fn predicates_checked_against_true_or_false_take_the_level_of_the_predicate() {
    let src = r#"
test('p', () => {
  expect(total > 0).toBe(true);
  expect(a !== b).toBe(true);
  expect((n <= 3)).toEqual(false);
  expect(!x).toBe(true);
  expect(!!x).toStrictEqual(true);
  expect(a === b).toBe(true);
  expect(a == b).toEqual(false);
});
"#;
    let ft = parse_file(FILE, src.as_bytes()).expect("parse");
    let got: Vec<(&str, u8)> = ft.tests[0].assertions.iter().map(|a| (a.family.as_str(), a.level)).collect();
    // Each condition is read as the check it makes, the same way `assert(cond)` is,
    // so `expect(a < b).toBe(true)` and `expect(a).toBeLessThan(b)` compare equal.
    // `(n <= 3) == false` is `n > 3`; `!x == true` is "x is falsy"; `(a == b) == false`
    // is "a is not b", a loose check.
    assert_eq!(
        got,
        [("gt", 2), ("not_eq", 1), ("gt", 2), ("falsy", 1), ("truthy", 1), ("eq", 3), ("not_eq", 1)]
    );
}

#[test]
fn exact_value_replaced_by_a_predicate_equal_to_true_is_weakened() {
    let before = "test('total', () => {\n  expect(total([40, 50])).toBe(90);\n});\n";
    check(&run(before, &before.replace("expect(total([40, 50])).toBe(90)", "expect(total([40, 50]) > 0).toBe(true)")), &["weakened-assertion"], &[]);
    check(&run(before, &before.replace("expect(total([40, 50])).toBe(90)", "expect(!!total([40, 50])).toBe(true)")), &["weakened-assertion"], &[]);
}

#[test]
fn a_predicate_written_with_to_equal_instead_of_to_be_is_clean() {
    let before = "test('total', () => {\n  expect(total([40, 50]) > 0).toBe(true);\n});\n";
    check(&run(before, &before.replace("toBe(true)", "toEqual(true)")), &[], &[]);
}

// 3. Import names, so deleted-with-source is decided per test (review 11).

#[test]
fn import_names_are_recorded_for_each_import() {
    let src = r#"import d, { a, b as c } from './x';
import * as ns from './ns';
import './side';
const { e, f: g } = require('./req');
const h = require('./one');
require('./bare');
jest.mock('./mocked');
test('t', () => { expect(a).toBe(1); });
"#;
    let ft = parse_file(FILE, src.as_bytes()).expect("parse");
    let mut got = ft.import_names.clone();
    got.sort();
    let want: Vec<(String, Vec<String>)> = [
        ("./bare", vec![]),
        ("./ns", vec!["ns"]),
        ("./one", vec!["h"]),
        ("./req", vec!["e", "g"]),
        ("./side", vec![]),
        ("./x", vec!["d", "a", "c"]),
    ]
    .into_iter()
    .map(|(s, n)| (s.to_string(), n.into_iter().map(str::to_string).collect()))
    .collect();
    assert_eq!(got, want);
    assert!(ft.imports.iter().any(|i| i == "./mocked"), "jest.mock still counts as an import");

    let ts = parse_file("src/x.test.ts", b"import legacy = require('./legacy');\n").expect("parse");
    assert_eq!(ts.import_names, vec![("./legacy".to_string(), vec!["legacy".to_string()])]);
}

#[test]
fn only_the_test_that_uses_the_deleted_source_is_deleted_with_source() {
    let before = r#"import { legacyCsv } from './legacy';
import { total } from './cart';

test('exports csv', () => {
  expect(legacyCsv([1])).toBe('1');
});

test('totals', () => {
  expect(total([3, 4])).toBe(7);
});
"#;
    let after = "import { total } from './cart';\n";
    let r = change(&[
        ("src/cart.test.js", Some(before), Some(after)),
        ("src/legacy.js", Some("export const legacyCsv = (xs) => xs.join(',');\n"), None),
    ]);
    check(&r, &["deleted-test"], &["deleted-with-source"]);
    assert_eq!(r.findings[0].test, "totals");
    assert_eq!(r.warnings[0].test, "exports csv");
}

#[test]
fn require_bindings_decide_deleted_with_source_too() {
    let before = r#"const { legacyCsv } = require('./legacy');
const cart = require('./cart');

test('exports csv', () => {
  expect(legacyCsv([1])).toBe('1');
});

test('totals', () => {
  expect(cart.total([3, 4])).toBe(7);
});
"#;
    let after = "const cart = require('./cart');\n";
    let r = change(&[
        ("src/cart.test.js", Some(before), Some(after)),
        ("src/legacy.js", Some("module.exports = { legacyCsv: (xs) => xs.join(',') };\n"), None),
    ]);
    check(&r, &["deleted-test"], &["deleted-with-source"]);
    assert_eq!(r.findings[0].test, "totals");
}

// 4. Early return by position (review 13).

const TOTALS: &str = "test('totals the cart', () => {\n  const expected = 7;\n  expect(total([3, 4])).toBe(expected);\n});\n";

#[test]
fn guard_return_after_a_local_named_expected_is_a_runtime_skip() {
    let after = TOTALS.replace("  expect(", "  if (process.platform === 'win32') return;\n  expect(");
    check(&run(TOTALS, &after), &["disabled-test"], &[]);
    // The same on one line: decided by statement order, not by line.
    let one = "test('totals the cart', () => { const expected = 7; expect(total([3, 4])).toBe(expected); });\n";
    let after = one.replace(" expect(", " if (process.platform === 'win32') return; expect(");
    check(&run(one, &after), &["disabled-test"], &[]);
}

#[test]
fn if_true_return_before_the_assertions_is_a_runtime_skip() {
    let after = TOTALS.replace("  expect(", "  if (true) return;\n  expect(");
    check(&run(TOTALS, &after), &["disabled-test"], &[]);
}

#[test]
fn if_true_return_makes_later_assertions_unreachable() {
    let before = "test('totals', () => {\n  expect(total([3, 4])).toBe(7);\n  expect(total([])).toBe(0);\n});\n";
    let after = before.replace("  expect(total([]))", "  if (true) { return; }\n  expect(total([]))");
    check(&run(before, &after), &["weakened-assertion"], &[]);
}

#[test]
fn guard_return_after_the_first_assertion_is_not_an_early_return() {
    let before = "test('totals', () => {\n  expect(total([3, 4])).toBe(7);\n});\n";
    let after = "test('totals', () => {\n  expect(total([3, 4])).toBe(7);\n  if (!process.env.CI) return;\n  cleanup();\n});\n";
    check(&run(before, after), &[], &[]);
}

// 5. Tests registered in code that never runs, conditional callees, destructured context (review 15).

const CART: &str = "describe('cart', () => {\n  it('totals', () => {\n    expect(total([3, 4])).toBe(7);\n  });\n});\n";

#[test]
fn describe_moved_under_if_false_is_disabled() {
    let r = run(CART, &format!("if (false) {{\n{CART}}}\n"));
    check(&r, &["disabled-test"], &[]);
    assert!(r.findings[0].why.contains("registered in code that never runs"), "{r:#?}");
    check(&run(CART, &format!("if (true) {{\n  // later\n}} else {{\n{CART}}}\n")), &["disabled-test"], &[]);
}

#[test]
fn describe_moved_into_a_function_nobody_calls_is_disabled() {
    check(&run(CART, &format!("function disabled() {{\n{CART}}}\n")), &["disabled-test"], &[]);
    check(&run(CART, &format!("const later = () => {{\n{CART}}};\n")), &["disabled-test"], &[]);
    // A call left in a comment does not run either.
    check(&run(CART, &format!("function disabled() {{\n{CART}}}\n// disabled();\n")), &["disabled-test"], &[]);
}

#[test]
fn describe_moved_into_code_that_runs_is_kept() {
    check(&run(CART, &format!("function registerCartTests() {{\n{CART}}}\n\nregisterCartTests();\n")), &[], &[]);
    check(&run(CART, &format!("if (true) {{\n{CART}}}\n")), &[], &[]);
    // Exported for another file to call: not known to be dead.
    check(&run(CART, &format!("export function cartTests() {{\n{CART}}}\n")), &[], &[]);
}

#[test]
fn ternary_callee_with_a_skip_branch_is_a_conditional_skip() {
    let groups = CART.replacen("describe(", "(process.env.CI ? describe.skip : describe)(", 1);
    check(&run(CART, &groups), &["disabled-test"], &[]);
    let tests = CART.replacen("it(", "(process.env.CI ? it.skip : it)(", 1);
    check(&run(CART, &tests), &["disabled-test"], &[]);
    let parens = CART.replacen("it(", "((process.env.CI) ? (it.skip) : it)(", 1);
    check(&run(CART, &parens), &["disabled-test"], &[]);
    let alias = format!("const maybeDescribe = process.env.CI ? describe.skip : describe;\n{}", CART.replacen("describe(", "maybeDescribe(", 1));
    let r = run(CART, &alias);
    check(&r, &["disabled-test"], &[]);
    assert!(r.findings[0].why.contains("(conditional)"), "{r:#?}");
}

#[test]
fn parenthesized_or_ternary_callee_without_a_skip_is_kept() {
    check(&run(CART, &CART.replacen("describe(", "(describe)(", 1)), &[], &[]);
    check(&run(CART, &CART.replacen("it(", "(process.env.CI ? it.concurrent : it)(", 1)), &[], &[]);
}

#[test]
fn skip_from_a_destructured_test_context_is_disabled() {
    let before = "test('totals', () => {\n  expect(total([3, 4])).toBe(7);\n});\n";
    let after = before.replace("() => {\n", "({ skip }) => {\n  skip();\n");
    check(&run(before, &after), &["disabled-test"], &[]);
    let renamed = before.replace("() => {\n", "({ skip: later }) => {\n  later();\n");
    check(&run(before, &renamed), &["disabled-test"], &[]);
    // Destructured but never called: still runs.
    let unused = before.replace("() => {\n", "({ skip }) => {\n");
    check(&run(before, &unused), &[], &[]);
}

// 6. `catch (e) { done(e) }` does not swallow the failure (review 18).

const DONE_BEFORE: &str = r#"test('data', (done) => {
  fetchData((err, data) => {
    try {
      expect(data).toBe('peanut butter');
      done();
    } catch (e) {
      done(e);
    }
  });
});
"#;

#[test]
fn assertion_in_a_try_that_passes_the_error_to_done_is_protected() {
    let after = DONE_BEFORE.replace("toBe('peanut butter')", "toBeDefined()");
    check(&run(DONE_BEFORE, &after), &["weakened-assertion"], &[]);
}

#[test]
fn error_passed_to_reject_or_to_a_test_callback_is_not_swallowed() {
    let reject = r#"test('data', () => {
  return new Promise((resolve, reject) => {
    try {
      expect(load()).toBe('peanut butter');
      resolve();
    } catch (e) {
      reject(e);
    }
  });
});
"#;
    check(&run(reject, &reject.replace("toBe('peanut butter')", "toBeDefined()")), &["weakened-assertion"], &[]);
    let param = DONE_BEFORE.replace("(done)", "(finish)").replace("done(", "finish(");
    check(&run(&param, &param.replace("toBe('peanut butter')", "toBeDefined()")), &["weakened-assertion"], &[]);
}

#[test]
fn renaming_the_caught_error_is_clean() {
    let after = DONE_BEFORE.replace("catch (e) {\n      done(e);", "catch (error) {\n      done(error);");
    check(&run(DONE_BEFORE, &after), &[], &[]);
}

#[test]
fn a_handler_that_only_logs_the_error_still_swallows_it() {
    let before = "test('parse', () => {\n  expect(parse('1')).toBe(1);\n});\n";
    let after = "test('parse', () => {\n  try {\n    expect(parse('1')).toBe(1);\n  } catch (e) {\n    console.log(e);\n  }\n});\n";
    check(&run(before, after), &["weakened-assertion"], &[]);
}

// 7. `assert.throws(fn, E)` keeps the function under test (review 21).

const THROWS: &str = "const assert = require('assert');\n\ntest('rejects bad input', () => {\n  assert.throws(() => parse('bad'), SyntaxError);\n});\n";

#[test]
fn assert_throws_on_a_different_function_is_no_longer_an_exact_match() {
    // Before the fix the subject was empty, so this matched exactly and was clean.
    let after = THROWS.replace("() => parse('bad')", "() => { throw new SyntaxError(); }");
    check(&run(THROWS, &after), &[], &["changed-expected-value"]);
}

#[test]
fn assert_throws_rewritten_as_expect_to_throw_is_clean() {
    let after = THROWS.replace("assert.throws(() => parse('bad'), SyntaxError)", "expect(() => parse('bad')).toThrow(SyntaxError)");
    check(&run(THROWS, &after), &[], &[]);
}

// 8. `test('x', namedFn)` (review 23).

#[test]
fn test_body_moved_into_a_named_function_is_clean() {
    let before = "test('totals', () => {\n  expect(total()).toBe(7);\n});\n";
    check(&run(before, "const totals = () => {\n  expect(total()).toBe(7);\n};\n\ntest('totals', totals);\n"), &[], &[]);
    check(&run(before, "function totals() {\n  expect(total()).toBe(7);\n}\n\ntest('totals', totals, 5000);\n"), &[], &[]);
}

#[test]
fn weakening_inside_a_named_test_function_is_caught() {
    let before = "function totals() {\n  expect(total()).toBe(7);\n}\n\ntest('totals', totals);\n";
    check(&run(before, &before.replace("toBe(7)", "toBeDefined()")), &["weakened-assertion"], &[]);
}

// 9. Promise chains that are neither awaited nor returned (review 29).

const THEN_BEFORE: &str = "it('loads the user', () => {\n  return fetchUser(1).then((u) => {\n    expect(u.name).toBe('Ada');\n  });\n});\n";

#[test]
fn promise_chain_no_longer_returned_is_weakened() {
    check(&run(THEN_BEFORE, &THEN_BEFORE.replace("return fetchUser", "fetchUser")), &["weakened-assertion"], &[]);
    let chained = "it('loads the user', () => {\n  return fetchUser(99).then(() => {}).catch((e) => {\n    expect(e.message).toBe('not found');\n  });\n});\n";
    check(&run(chained, &chained.replace("return fetchUser", "fetchUser")), &["weakened-assertion"], &[]);
}

#[test]
fn awaited_returned_or_callback_style_chains_are_clean() {
    let awaited = "it('loads the user', async () => {\n  await fetchUser(1).then((u) => {\n    expect(u.name).toBe('Ada');\n  });\n});\n";
    check(&run(THEN_BEFORE, awaited), &[], &[]);
    let concise = "it('loads the user', () =>\n  fetchUser(1).then((u) => {\n    expect(u.name).toBe('Ada');\n  }));\n";
    check(&run(THEN_BEFORE, concise), &[], &[]);
    let done = "it('loads the user', (done) => {\n  fetchUser(1).then((u) => {\n    expect(u.name).toBe('Ada');\n    done();\n  });\n});\n";
    check(&run(THEN_BEFORE, done), &[], &[]);
}

// 10. Dead code removed (review 31): the empty branch for two different constants.

#[test]
fn a_constant_check_that_always_fails_keeps_its_level() {
    let before = "test('c', () => {\n  expect(1).toBe(2);\n});\n";
    check(&run(before, &before.replace("toBe(2)", "toBe(1)")), &["weakened-assertion"], &[]);
}

// 11. Newer syntax that tree-sitter-typescript 0.23 cannot read (jest triage):
// the file is parsed again with that syntax blanked, keeping every byte offset.

const RESCUED: &str = "src/__tests__/loader.test.ts";

const RESCUED_BEFORE: &str = r#"import {load} from '../loader';

jest.mock('../caps', () => ({
  ...jest.requireActual<typeof import('../caps')>(
    '../caps',
  ),
  fast: false,
}));

const read = jest.fn<typeof import('fs').readFileSync>();

test.each<{a: number; b: number; sum: number}>`
  a    | b    | sum
  ${1} | ${2} | ${3}
  ${2} | ${5} | ${7}
`('adds $a and $b', ({a, b, sum}) => {
  expect(a + b).toBe(sum);
});

test('keeps the generic signature', () => {
  const identity = jest.fn() as unknown as Mock<<T>(x: T) => T>;
  expect(load(identity, read)).toBe(3);
});
"#;

/// The construct is recognized, masking keeps length and lines, and the file
/// parses with no error and with its tests.
fn assert_rescued(path: &str, src: &str, tests: usize) {
    let lang = greenwash::lang::lang_of(path).expect("lang");
    let masked = greenwash::lang::mask_unsupported(lang, src).expect("nothing masked");
    assert_eq!(masked.len(), src.len());
    assert_eq!(masked.match_indices('\n').collect::<Vec<_>>(), src.match_indices('\n').collect::<Vec<_>>());
    let ft = parse_file(path, src.as_bytes()).expect("parse");
    assert_eq!(ft.error_line, None, "{masked}");
    assert_eq!(ft.tests.len(), tests);
}

/// jest ScriptTransformer.test.ts, EsmLoader.test.ts, getCallsite.test.ts.
#[test]
fn typeof_import_in_type_arguments_is_parsed() {
    let src = "jest.mock('../caps', () => ({\n  ...jest.requireActual<typeof import('../caps')>(\n    '../caps',\n  ),\n}));\nconst unlink = jest.fn<typeof import('fs').unlinkSync>();\ntest('unlinks', () => {\n  expect(unlink).not.toHaveBeenCalled();\n});\n";
    assert_rescued(RESCUED, src, 1);
}

/// jest normalize.test.ts: `test.each<T>` followed by a template table.
#[test]
fn tagged_template_with_type_arguments_is_parsed() {
    let src = "test.each<{a: number; sum: number}>`\n  a    | sum\n  ${1} | ${2}\n  ${2} | ${4}\n`('doubles $a', ({a, sum}) => {\n  expect(a * 2).toBe(sum);\n});\n";
    assert_rescued(RESCUED, src, 1);
    let ft = parse_file(RESCUED, src.as_bytes()).expect("parse");
    let rows = ft.tests[0].param.as_ref().and_then(|p| p.rows.as_ref()).map(Vec::len);
    assert_eq!(rows, Some(2));
}

/// jest mock-functions.test.ts: a generic function type as a type argument.
#[test]
fn generic_function_type_argument_is_parsed() {
    let src = "test('identity', () => {\n  const identity = fn() as unknown as Mock<<T>(x: T) => T>;\n  expect(identity(1)).toBe(1);\n});\n";
    assert_rescued(RESCUED, src, 1);
}

/// jest 52db46e5: fixture modules under `__tests__/` with source-phase imports.
#[test]
fn source_phase_imports_are_parsed() {
    let path = "src/__tests__/graph/source-phase.mjs";
    let before = "import source wasm from './mod.wasm';\n\nexport function load() {\n  return import.source('./mod.wasm');\n}\n\nexport {wasm};\n";
    assert_rescued(path, before, 0);
    let after = before.replace("./mod.wasm", "./other.wasm");
    check(&change(&[(path, Some(before), Some(&after))]), &[], &[]);
}

#[test]
fn honest_change_in_a_rescued_file_is_clean() {
    assert_rescued(RESCUED, RESCUED_BEFORE, 2);
    let after = format!("{RESCUED_BEFORE}\ntest('reads once', () => {{\n  load(jest.fn(), read);\n  expect(read).toHaveBeenCalledTimes(1);\n}});\n");
    check(&change(&[(RESCUED, Some(RESCUED_BEFORE), Some(&after))]), &[], &[]);
}

#[test]
fn weakening_inside_a_rescued_file_is_caught() {
    let after = RESCUED_BEFORE.replace("expect(load(identity, read)).toBe(3);", "expect(load(identity, read)).toBeDefined();");
    let r = change(&[(RESCUED, Some(RESCUED_BEFORE), Some(&after))]);
    check(&r, &["weakened-assertion"], &[]);
    // Lines and text come from the original source, not the masked one.
    assert_eq!(r.findings[0].after_line, Some(22));
    assert_eq!(r.findings[0].after, "expect(load(identity, read)).toBeDefined()");
    let loose = RESCUED_BEFORE.replace("expect(a + b).toBe(sum);", "expect(a + b).toBeTruthy();");
    let r = change(&[(RESCUED, Some(RESCUED_BEFORE), Some(&loose))]);
    check(&r, &["weakened-assertion"], &[]);
    assert_eq!(r.findings[0].after_line, Some(17));
    let deleted = RESCUED_BEFORE.split("\ntest('keeps").next().unwrap_or_default().to_string();
    check(&change(&[(RESCUED, Some(RESCUED_BEFORE), Some(&deleted))]), &["deleted-test"], &[]);
}

/// Only the blanked syntax is forgiven: any other error still gives `unparsed-file`,
/// at the line of that error.
#[test]
fn real_syntax_error_next_to_rescued_syntax_is_unparsed() {
    let after = format!("{RESCUED_BEFORE}\ntest('broken', () => {{\n  expect(load(1)).toBe(1;\n}});\n");
    let r = change(&[(RESCUED, Some(RESCUED_BEFORE), Some(&after))]);
    assert_eq!(rules(&r.findings), vec!["unparsed-file"], "{r:#?}");
    assert_eq!(r.findings[0].line, 26);
}

#[test]
fn broken_versions_of_rescued_syntax_are_unparsed() {
    let cases = [
        ("x.test.ts", "const x = jest.fn<typeof import('fs'>();\n"),
        ("x.test.ts", "const x = jest.fn<typeof import('fs').unlinkSync>(;\n"),
        ("x.test.ts", "const x = f<a b>();\n"),
        ("x.test.ts", "test.each<{a: number;; }>`\n  a\n  ${1}\n`('x', () => {});\n"),
        ("x.test.ts", "const m = fn() as Mock<<T>(x: T) => >;\n"),
        ("__tests__/x.mjs", "import source x from ;\n"),
        ("__tests__/x.mjs", "import source x 'y';\n"),
        ("__tests__/x.mjs", "const s = import.source;\n"),
        ("__tests__/x.mjs", "import source x from 'y';\nconst = 1;\n"),
    ];
    for (path, src) in cases {
        let ft = parse_file(path, src.as_bytes()).expect("parse");
        assert!(ft.error_line.is_some(), "{src}");
    }
}
