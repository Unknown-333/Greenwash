//! A JavaScript loop over a literal list is a parameter table: checks folded into it are kept,
//! and a row taken out of it is a deleted test.

mod common;

use greenwash::analyze::analyze;
use greenwash::model::{ChangeSet, FileChange, Report};

const FILE: &str = "src/cart.test.js";

fn edit(before: &str, after: &str) -> Report {
    let side = |s: &str| Some(s.as_bytes().to_vec());
    analyze(&ChangeSet { files: vec![FileChange { path: FILE.to_string(), before: side(before), after: side(after) }] })
}

fn file(body: &str) -> String {
    format!("import {{ total }} from './cart'\n\ntest('totals', () => {{\n{body}}})\n")
}

const PLAIN: &str = "  expect(total([1, 2])).toBe(3)\n  expect(total([4, 5])).toBe(9)\n";
const ROWS: &str = "[[[1, 2], 3], [[4, 5], 9]]";
const CHECK: &str = "    expect(total(items)).toBe(want)\n";

/// The three ways to write the loop.
fn loops(rows: &str) -> [String; 3] {
    [
        file(&format!("  const cases = {rows}\n  for (const [items, want] of cases) {{\n{CHECK}  }}\n")),
        file(&format!("  for (const [items, want] of {rows}) {{\n{CHECK}  }}\n")),
        file(&format!("  {rows}.forEach(([items, want]) => {{\n{CHECK}  }})\n")),
    ]
}

fn rules(r: &Report) -> Vec<&str> {
    r.findings.iter().map(|i| i.rule.id()).collect()
}

fn warned(r: &Report) -> Vec<&str> {
    r.warnings.iter().map(|i| i.rule.id()).collect()
}

/// The report for the change as written and with CRLF line ends, which must agree.
#[track_caller]
fn both_ends(before: &str, after: &str) -> Report {
    let r = edit(before, after);
    let crlf = edit(&before.replace('\n', "\r\n"), &after.replace('\n', "\r\n"));
    assert_eq!((rules(&r), warned(&r)), (rules(&crlf), warned(&crlf)), "{after}\n{r:#?}\n{crlf:#?}");
    r
}

#[track_caller]
fn fails(before: &str, after: &str, rule: &str) {
    let r = both_ends(before, after);
    assert!(rules(&r).contains(&rule), "{after}\n{r:#?}");
}

#[track_caller]
fn warns(before: &str, after: &str) {
    let r = both_ends(before, after);
    assert_eq!((rules(&r), warned(&r)), (vec![], vec!["skippable-check"]), "{after}\n{r:#?}");
}

#[track_caller]
fn quiet(before: &str, after: &str) {
    let r = both_ends(before, after);
    assert_eq!((rules(&r), warned(&r)), (vec![], vec![]), "{after}\n{r:#?}");
}

fn for_of(pass: &str) -> String {
    file(&format!("  for (const [items, want] of {ROWS}) {{\n{pass}  }}\n"))
}

fn for_each(pass: &str) -> String {
    file(&format!("  {ROWS}.forEach(([items, want]) => {{\n{pass}  }})\n"))
}

#[test]
fn a_loop_that_always_stops_in_its_first_pass_runs_one_row() {
    for pass in [
        format!("{CHECK}    break\n"),
        format!("{CHECK}    return\n"),
        format!("{CHECK}    if (true) break\n"),
        format!("    {{\n      break\n    }}\n{CHECK}"),
    ] {
        let r = both_ends(&file(PLAIN), &for_of(&pass));
        assert_eq!(rules(&r), ["deleted-test"], "{pass}\n{r:#?}");
        assert!(r.findings[0].why.contains("stops in its first pass"), "{r:#?}");
        // The loop was a table already: its other row no longer runs.
        let r = both_ends(&for_of(CHECK), &for_of(&pass));
        assert!(rules(&r).contains(&"deleted-test"), "{pass}\n{r:#?}");
    }
    // A jump that ends only an inner loop or a `switch`, a `continue` or a `forEach` `return`
    // that ends the pass anyway, or a `break` that was already there.
    for pass in [
        format!("    for (const x of items) {{\n      if (x > 100) break\n    }}\n{CHECK}"),
        format!("    switch (want) {{\n      case 3:\n        break\n    }}\n{CHECK}"),
        format!("{CHECK}    continue\n"),
    ] {
        quiet(&file(PLAIN), &for_of(&pass));
    }
    quiet(&file(PLAIN), &for_each(&format!("{CHECK}    return\n")));
    let stops = for_of(&format!("{CHECK}    break\n"));
    quiet(&stops, &stops.replace("totals", "totals once"));
}

#[test]
fn a_check_after_a_break_or_continue_never_runs() {
    for jump in ["break", "continue"] {
        let pass = format!("    {jump}\n{CHECK}");
        assert!(!rules(&both_ends(&file(PLAIN), &for_of(&pass))).is_empty(), "{pass}");
        let r = both_ends(&for_of(CHECK), &for_of(&pass));
        assert!(rules(&r).contains(&"weakened-assertion"), "{pass}\n{r:#?}");
        assert!(r.findings.iter().any(|f| f.why.contains("unconditional `break` or `continue`")), "{r:#?}");
    }
}

#[test]
fn a_check_that_rows_can_skip_warns() {
    let inner = "    for (const x of [0]) {\n      break outer\n    }\n";
    for after in [
        for_of(&format!("    if (want > 5) continue\n{CHECK}")),
        for_of(&format!("    if (want > 5) break\n{CHECK}")),
        for_of(&format!("{CHECK}    if (want === 3) break\n")),
        for_of(&format!("    if (want > 5) return\n{CHECK}")),
        for_of(&format!("{CHECK}    if (want === 3) return\n")),
        for_of(&format!("    if (want < 5) {{\n  {CHECK}    }}\n")),
        for_each(&format!("    if (want > 5) return\n{CHECK}")),
        for_each(&format!("    if (want < 5) {{\n  {CHECK}    }}\n")),
        for_of(&format!("{inner}{CHECK}")).replace("  for (const [items", "  outer: for (const [items"),
    ] {
        warns(&file(PLAIN), &after);
    }
    // The loop was a table already.
    warns(&for_of(CHECK), &for_of(&format!("{CHECK}    if (want === 3) break\n")));
    // A `continue` after every check skips no check; both branches of an `if` check.
    quiet(&file(PLAIN), &for_of(&format!("{CHECK}    if (want > 5) continue\n    log(want)\n")));
    let both = "    if (want > 5) {\n      expect(total(items)).toBe(want)\n    } else {\n      expect(total(items)).toEqual(want)\n    }\n";
    quiet(&file(PLAIN), &for_of(both));
}

#[test]
fn checks_in_an_async_foreach_callback_are_not_awaited() {
    let each_async = |pass: &str| for_each(pass).replace(".forEach(([items", ".forEach(async ([items");
    let r = both_ends(&file(PLAIN), &each_async(CHECK));
    assert_eq!(rules(&r), ["weakened-assertion", "weakened-assertion"], "{r:#?}");
    let r = both_ends(&for_each(CHECK), &each_async(CHECK));
    assert!(r.findings.iter().any(|f| f.why.contains("not awaited")), "{r:#?}");
    // `for await` and an `await` inside `for ... of` wait for each row.
    let plain = file("  expect(await total([1, 2])).toBe(3)\n  expect(await total([4, 5])).toBe(9)\n").replace("() =>", "async () =>");
    let pass = "    expect(await total(items)).toBe(want)\n";
    quiet(&plain, &for_of(pass).replace("() =>", "async () =>"));
    quiet(&plain, &for_of(pass).replace("() =>", "async () =>").replace("for (", "for await ("));
}

#[test]
fn a_loop_in_a_nested_function_is_not_a_table() {
    for wrap in ["  setTimeout(() => {\n", "  ;(async () => {\n"] {
        let close = if wrap.contains("async") { "  })()\n" } else { "  })\n" };
        let after = file(&format!("{wrap}  for (const [items, want] of {ROWS}) {{\n{CHECK}  }}\n{close}"));
        fails(&file(PLAIN), &after, "weakened-assertion");
    }
    // A callback inside the loop of the test body leaves it a table.
    quiet(&file(PLAIN), &for_of(&format!("    items.map((x) => x)\n{CHECK}")));
}

#[test]
fn a_list_changed_through_another_name_is_not_a_table() {
    let module = |head: &str, test_head: &str| {
        format!("import {{ total }} from './cart'\n\nconst cases = {ROWS}\n{head}\ntest('totals', () => {{\n{test_head}  for (const [items, want] of cases) {{\n{CHECK}  }}\n}})\n")
    };
    for (head, test_head) in [
        ("", "  const alias = cases\n  alias.pop()\n"),
        ("", "  delete cases[1]\n"),
        ("const drop = (xs) => xs.pop()\n", "  drop(cases)\n"),
        ("", "  Array.prototype.pop.call(cases)\n"),
        ("", "  Object.assign(cases, { 1: cases[0] })\n"),
    ] {
        fails(&file(PLAIN), &module(head, test_head), "weakened-assertion");
    }
    // Code that reads the list, or runs it as another test's table.
    for (head, test_head) in [
        ("", "  expect(cases).toHaveLength(2)\n"),
        ("", "  console.log(cases.length, cases)\n"),
        ("\ntest.each(cases)('each %j', (items, want) => {\n  expect(total(items)).toBe(want)\n})\n", ""),
    ] {
        let after = module(head, test_head);
        let r = both_ends(&file(PLAIN), &after);
        assert!(rules(&r).is_empty(), "{after}\n{r:#?}");
    }
}

#[test]
fn a_name_declared_again_nearer_the_loop_is_not_the_table() {
    let module = |test: &str| format!("import {{ total }} from './cart'\n\nconst cases = {ROWS}\n\n{test}");
    let looped = format!("  for (const [items, want] of cases) {{\n{CHECK}  }}\n");
    for test in [
        format!("test('totals', () => {{\n  const [cases] = [[[[1, 2], 3]]]\n{looped}}})\n"),
        format!("test('totals', ({{ cases }}) => {{\n{looped}}})\n"),
    ] {
        fails(&file(PLAIN), &module(&test), "weakened-assertion");
    }
    quiet(&file(PLAIN), &module(&format!("test('totals', () => {{\n{looped}}})\n")));
    // A group's own list, next to another group with a list of the same name.
    let group = |name: &str, head: &str, body: &str| format!("describe('{name}', () => {{\n{head}\n  test('totals', () => {{\n{body}  }})\n}})\n");
    let other = group("other", "  const cases = [[[7], 7]]", &looped);
    let before = format!("import {{ total }} from './cart'\n\n{}{other}", group("cart", "", PLAIN));
    let after = format!("import {{ total }} from './cart'\n\n{}{other}", group("cart", &format!("  const cases = {ROWS}"), &looped));
    quiet(&before, &after);
}

#[test]
fn a_loop_that_assigns_its_own_names_is_not_a_table() {
    let let_of = |pass: &str| for_of(pass).replace("for (const [items", "for (let [items");
    for after in [
        let_of(&format!("    want = total(items)\n{CHECK}")),
        let_of(&format!("    items = [1, 2]\n    want = 3\n{CHECK}")),
        for_of(&format!("    const want = total(items)\n{CHECK}")),
        for_of(&format!("    const [want] = [total(items)]\n{CHECK}")),
        for_each(&format!("    want = total(items)\n{CHECK}")),
    ] {
        assert!(!rules(&both_ends(&file(PLAIN), &after)).is_empty(), "{after}");
    }
    let r = both_ends(&let_of(CHECK), &let_of(&format!("    want = total(items)\n{CHECK}")));
    assert!(rules(&r).contains(&"deleted-test"), "{r:#?}");
    // Other names the pass changes.
    quiet(&file(PLAIN), &file(&format!("  let seen = 0\n  for (const [items, want] of {ROWS}) {{\n    seen += 1\n{CHECK}  }}\n")));
}

#[test]
fn checks_folded_into_a_loop_over_the_same_values_are_kept() {
    for after in loops(ROWS) {
        for after in [after.clone(), after.replace('\n', "\r\n")] {
            let r = edit(&file(PLAIN), &after);
            assert!(r.findings.is_empty(), "{after}\n{r:#?}");
        }
    }
}

#[test]
fn a_loop_that_loses_or_changes_a_value_still_fails() {
    for rows in ["[[[1, 2], 3]]", "[[[1, 2], 3], [[4, 5], 0]]"] {
        for after in loops(rows) {
            let r = edit(&file(PLAIN), &after);
            // The same report as for a Python or Rust table that lost a value.
            assert_eq!(rules(&r), ["deleted-test"], "{after}\n{r:#?}");
        }
    }
}

#[test]
fn a_row_taken_out_of_a_loop_is_a_deleted_test() {
    for (before, after) in loops(ROWS).into_iter().zip(loops("[[[1, 2], 3]]")) {
        let r = edit(&before, &after);
        assert_eq!(rules(&r), ["deleted-test"], "{after}\n{r:#?}");
    }
    // The same rows in another order are the same test.
    for (before, after) in loops(ROWS).into_iter().zip(loops("[[[4, 5], 9], [[1, 2], 3]]")) {
        assert!(edit(&before, &after).findings.is_empty(), "{after}");
    }
}

#[test]
fn a_list_that_the_code_changes_is_not_a_table() {
    for change in ["cases.pop()", "cases.splice(0, 2)", "cases.length = 0", "cases[1] = [[1, 2], 3]"] {
        let after = file(&format!("  const cases = {ROWS}\n  {change}\n  for (const [items, want] of cases) {{\n{CHECK}  }}\n"));
        let r = edit(&file(PLAIN), &after);
        assert!(rules(&r).contains(&"weakened-assertion"), "{change}\n{r:#?}");
    }
}
