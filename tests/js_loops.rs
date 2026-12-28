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
