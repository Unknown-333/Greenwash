//! Mocha + Chai and the Node.js test runner (`node:test`) through the whole engine:
//! in-memory changes and the exact rules they produce. Each cheat comes with an
//! honest variant that stays clean.

use greenwash::analyze::{analyze, parse_file};
use greenwash::lang::is_test_file;
use greenwash::model::{ChangeSet, FileChange, Item, Report};

const FILE: &str = "test/cart.spec.js";
const NODE_FILE: &str = "test/cart.test.mjs";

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

fn run_node(before: &str, after: &str) -> Report {
    change(&[(NODE_FILE, Some(before), Some(after))])
}

fn rules(items: &[Item]) -> Vec<&'static str> {
    items.iter().map(|i| i.rule.id()).collect()
}

/// Exactly these findings and warnings, in report order.
fn check(r: &Report, findings: &[&str], warnings: &[&str]) {
    assert_eq!(rules(&r.findings), findings, "findings differ: {r:#?}");
    assert_eq!(rules(&r.warnings), warnings, "warnings differ: {r:#?}");
}

/// A Mocha test file whose one test has this body.
fn mocha(body: &str) -> String {
    format!("const {{ expect, assert }} = require('chai');\n\ndescribe('cart', function () {{\n  it('totals', function () {{\n{body}  }});\n}});\n")
}

/// `(family, level)` of every assertion of every test in `src`.
fn levels(path: &str, src: &str) -> Vec<(String, u8)> {
    let ft = parse_file(path, src.as_bytes()).expect("parse");
    ft.tests.iter().flat_map(|t| t.assertions.iter().map(|a| (a.family.clone(), a.level))).collect()
}

// 1. Chai `expect` chains map to the same checks and levels as Jest matchers.

#[test]
fn chai_chains_take_the_levels_of_the_jest_matchers() {
    let src = mocha(
        "    expect(a).to.equal(1);\n    expect(a).to.eql({ x: 1 });\n    expect(a).to.deep.equal([1]);\n    expect(a).to.be.true;\n    expect(a).to.be.false;\n    expect(a).to.be.null;\n    expect(a).to.be.undefined;\n    expect(a).to.be.NaN;\n    expect(a).to.include(2);\n    expect(a).to.contain(2);\n    expect(a).to.have.length(2);\n    expect(a).to.have.lengthOf(2);\n    expect(a).to.have.property('x');\n    expect(a).to.match(/x/);\n    expect(a).to.be.above(1);\n    expect(a).to.be.below(1);\n    expect(a).to.be.at.least(1);\n    expect(a).to.be.at.most(1);\n    expect(a).to.be.instanceOf(Cart);\n    expect(a).to.be.an.instanceof(Cart);\n    expect(a).to.be.a('string');\n    expect(a).to.be.ok;\n    expect(a).to.exist;\n    expect(a).to.not.equal(1);\n    expect(a).not.to.be.null;\n    expect(f).to.throw();\n    expect(f).to.throw(TypeError);\n    expect(f).to.throw('bad input');\n",
    );
    let want: Vec<(String, u8)> = [
        ("eq", 3), ("eq", 3), ("eq", 3), ("eq", 3), ("eq", 3), ("null", 3), ("undefined", 3), ("nan", 3),
        ("contains", 2), ("contains", 2), ("length", 2), ("length", 2), ("property", 2), ("match", 2),
        ("gt", 2), ("lt", 2), ("ge", 2), ("le", 2), ("instance", 2), ("instance", 2), ("instance", 2),
        ("truthy", 1), ("defined", 1), ("not_eq", 1), ("not_null", 1), ("raises", 1), ("raises", 3), ("raises", 3),
    ]
    .into_iter()
    .map(|(f, l)| (f.to_string(), l))
    .collect();
    assert_eq!(levels(FILE, &src), want);
}

#[test]
fn chai_expect_rewritten_as_chai_assert_is_clean() {
    let before = mocha(
        "    expect(total(cart)).to.equal(3);\n    expect(paid(cart)).to.be.true;\n    expect(items(cart)).to.deep.equal([1, 2]);\n    expect(items(cart)).to.include(2);\n    expect(tags(cart)).to.have.lengthOf(2);\n    expect(coupon(cart)).to.be.null;\n    expect(weight(cart)).to.be.above(2);\n    expect(ids(cart)).to.be.an('array');\n    expect(() => total(null)).to.throw(TypeError);\n    expect(cart).to.have.property('owner');\n    expect(cart).to.exist;\n",
    );
    let after = mocha(
        "    assert.equal(total(cart), 3);\n    assert.isTrue(paid(cart));\n    assert.deepEqual(items(cart), [1, 2]);\n    assert.include(items(cart), 2);\n    assert.lengthOf(tags(cart), 2);\n    assert.isNull(coupon(cart));\n    assert.isAbove(weight(cart), 2);\n    assert.isArray(ids(cart));\n    assert.throws(() => total(null), TypeError);\n    assert.property(cart, 'owner');\n    assert.exists(cart);\n",
    );
    check(&run(&before, &after), &[], &[]);
}

#[test]
fn jest_matchers_rewritten_as_chai_chains_of_equal_strength_are_clean() {
    let before = mocha(
        "    expect(total(cart)).toBe(3);\n    expect(paid(cart)).toBe(true);\n    expect(items(cart)).toEqual([1, 2]);\n    expect(items(cart)).toContain(2);\n    expect(tags(cart)).toHaveLength(2);\n    expect(coupon(cart)).toBeNull();\n    expect(weight(cart)).toBeGreaterThan(2);\n    expect(cart).toBeInstanceOf(Cart);\n    expect(() => total(null)).toThrow(TypeError);\n    expect(cart).toHaveProperty('owner');\n    expect(cart.owner).toBeDefined();\n    expect(cart.open).toBeTruthy();\n    expect(total(cart)).not.toBe(4);\n",
    );
    let after = mocha(
        "    expect(total(cart)).to.equal(3);\n    expect(paid(cart)).to.be.true;\n    expect(items(cart)).to.deep.equal([1, 2]);\n    expect(items(cart)).to.include(2);\n    expect(tags(cart)).to.have.lengthOf(2);\n    expect(coupon(cart)).to.be.null;\n    expect(weight(cart)).to.be.above(2);\n    expect(cart).to.be.instanceOf(Cart);\n    expect(() => total(null)).to.throw(TypeError);\n    expect(cart).to.have.property('owner');\n    expect(cart.owner).to.exist;\n    expect(cart.open).to.be.ok;\n    expect(total(cart)).to.not.equal(4);\n",
    );
    check(&run(&before, &after), &[], &[]);
}

#[test]
fn should_style_rewritten_as_expect_is_clean() {
    let before = mocha("    total(cart).should.equal(3);\n    paid(cart).should.be.true;\n    items(cart).should.have.lengthOf(2);\n    should.exist(cart.owner);\n");
    let after = mocha("    expect(total(cart)).to.equal(3);\n    expect(paid(cart)).to.be.true;\n    expect(items(cart)).to.have.lengthOf(2);\n    expect(cart.owner).to.exist;\n");
    check(&run(&before, &after), &[], &[]);
}

#[test]
fn chai_assert_through_the_chai_namespace_is_read_too() {
    let before = mocha("    chai.assert.strictEqual(total(cart), 3);\n    chai.expect(paid(cart)).to.equal(true);\n");
    let after = mocha("    assert.strictEqual(total(cart), 3);\n    expect(paid(cart)).to.be.true;\n");
    check(&run(&before, &after), &[], &[]);
    let weak = mocha("    chai.assert.ok(total(cart));\n    chai.expect(paid(cart)).to.exist;\n");
    check(&run(&before, &weak), &["weakened-assertion", "weakened-assertion"], &[]);
}

#[test]
fn equal_replaced_by_exist_is_weakened() {
    let r = run(&mocha("    expect(total(cart)).to.equal(3);\n"), &mocha("    expect(total(cart)).to.exist;\n"));
    check(&r, &["weakened-assertion"], &[]);
    assert!(r.findings[0].why.contains("level 3") && r.findings[0].why.contains("level 1"), "{:?}", r.findings[0].why);
}

#[test]
fn deep_equal_replaced_by_a_length_check_is_weakened() {
    let r = run(&mocha("    expect(items(cart)).to.deep.equal([1, 2]);\n"), &mocha("    expect(items(cart)).to.have.length(2);\n"));
    check(&r, &["weakened-assertion"], &[]);
}

#[test]
fn assert_strict_equal_replaced_by_assert_ok_is_weakened() {
    let r = run(&mocha("    assert.strictEqual(total(cart), 3);\n"), &mocha("    assert.ok(total(cart));\n"));
    check(&r, &["weakened-assertion"], &[]);
}

#[test]
fn a_negated_chai_check_is_loose() {
    let r = run(&mocha("    expect(total(cart)).to.equal(3);\n"), &mocha("    expect(total(cart)).to.not.equal(4);\n"));
    check(&r, &["weakened-assertion"], &[]);
}

#[test]
fn throw_without_an_argument_is_loose() {
    let r = run(&mocha("    expect(() => total(null)).to.throw(TypeError);\n"), &mocha("    expect(() => total(null)).to.throw();\n"));
    check(&r, &["weakened-assertion"], &[]);
    let jest = mocha("    expect(() => total(null)).toThrow('bad cart');\n");
    check(&run(&jest, &mocha("    expect(() => total(null)).to.throw('bad cart');\n")), &[], &[]);
}

// 2. Checks that always pass.

#[test]
fn expect_true_to_be_true_is_caught() {
    let r = run(&mocha("    expect(total(cart)).to.equal(3);\n"), &mocha("    expect(true).to.be.true;\n"));
    check(&r, &["weakened-assertion"], &[]);
    let src = mocha("    expect(true).to.be.true;\n");
    assert_eq!(levels(FILE, &src), vec![("eq".to_string(), 0)]);
}

#[test]
fn a_property_assertion_is_an_assertion_but_a_bare_chain_is_not() {
    // `expect(x).to.be.true` checks without parentheses; `expect(x)`, `expect(x).to`,
    // `expect(x).to.be` and `x.should.be` check nothing.
    let src = mocha("    expect(a).to.be.true;\n    expect(a);\n    expect(a).to;\n    expect(a).to.be;\n    a.should.be;\n    expect(a).to.have.length;\n");
    let got: Vec<u8> = levels(FILE, &src).into_iter().map(|(_, l)| l).collect();
    assert_eq!(got, vec![3, 0, 0, 0, 0, 0]);
    for bare in ["expect(total(cart)).to;\n", "expect(total(cart)).to.be;\n", "expect(total(cart));\n"] {
        let r = run(&mocha("    expect(total(cart)).to.be.true;\n"), &mocha(&format!("    {bare}")));
        check(&r, &["weakened-assertion"], &[]);
        assert!(r.findings[0].why.contains("always passes"), "{bare}: {:?}", r.findings[0].why);
    }
}

#[test]
fn a_property_assertion_that_is_awaited_or_returned_counts() {
    let src = mocha("    await expect(load()).to.be.rejected;\n    return expect(paid(cart)).to.be.true;\n");
    assert_eq!(levels(FILE, &src), vec![("raises".to_string(), 1), ("eq".to_string(), 3)]);
}

// 3. Chained assertions and chai-as-promised.

#[test]
fn each_assertion_of_an_and_chain_counts() {
    let before = mocha("    expect(name(cart)).to.be.a('string').and.equal('abc');\n");
    assert_eq!(levels(FILE, &before), vec![("instance".to_string(), 2), ("eq".to_string(), 3)]);
    check(&run(&before, &mocha("    expect(name(cart)).to.be.a('string');\n")), &["weakened-assertion"], &[]);
    let split = mocha("    expect(name(cart)).to.be.a('string');\n    expect(name(cart)).to.equal('abc');\n");
    check(&run(&before, &split), &[], &[]);
}

#[test]
fn not_applies_to_the_rest_of_the_chain() {
    let src = mocha("    expect(a).to.not.be.null.and.equal(3);\n");
    assert_eq!(levels(FILE, &src), vec![("not_null".to_string(), 1), ("not_eq".to_string(), 1)]);
}

#[test]
fn rejected_with_is_like_rejects() {
    let awaited = mocha("    await expect(load()).to.be.rejectedWith(TypeError);\n");
    let returned = mocha("    return expect(load()).to.be.rejectedWith(TypeError);\n");
    check(&run(&awaited, &returned), &[], &[]);
    let floating = run(&awaited, &mocha("    expect(load()).to.be.rejectedWith(TypeError);\n"));
    check(&floating, &["weakened-assertion"], &[]);
    assert!(floating.findings[0].why.contains("not awaited"), "{:?}", floating.findings[0].why);
    check(&run(&awaited, &mocha("    await expect(load()).to.be.rejected;\n")), &["weakened-assertion"], &[]);
}

#[test]
fn eventually_must_be_awaited_returned_or_notified() {
    let returned = mocha("    return expect(load()).to.eventually.equal(3);\n");
    let notified = "describe('cart', function () {\n  it('totals', function (done) {\n    expect(load()).to.eventually.equal(3).notify(done);\n  });\n});\n";
    check(&run(&returned, notified), &[], &[]);
    check(&run(&returned, &mocha("    expect(load()).to.eventually.equal(3);\n")), &["weakened-assertion"], &[]);
}

#[test]
fn members_is_set_equality_unless_include_makes_it_a_subset() {
    let same = mocha("    assert.sameMembers(ids(cart), [1, 2]);\n");
    check(&run(&same, &mocha("    expect(ids(cart)).to.have.members([1, 2]);\n")), &[], &[]);
    check(&run(&same, &mocha("    expect(ids(cart)).to.include.members([1]);\n")), &["weakened-assertion"], &[]);
}

// 4. Should style.

#[test]
fn should_equal_replaced_by_should_exist_is_weakened() {
    let before = mocha("    total(cart).should.equal(3);\n");
    check(&run(&before, &mocha("    should.exist(total(cart));\n")), &["weakened-assertion"], &[]);
    check(&run(&before, &mocha("    total(cart).should.exist;\n")), &["weakened-assertion"], &[]);
    let r = run(&before, &mocha("    total(cart).should.be;\n"));
    check(&r, &["weakened-assertion"], &[]);
    assert!(r.findings[0].why.contains("always passes"), "{:?}", r.findings[0].why);
}

// 5. Mocha structure.

#[test]
fn this_skip_added_to_a_test_is_disabled() {
    let before = mocha("    expect(total(cart)).to.equal(3);\n");
    let r = run(&before, &mocha("    this.skip();\n    expect(total(cart)).to.equal(3);\n"));
    check(&r, &["disabled-test"], &[]);
    assert!(r.findings[0].why.contains("this.skip()"), "{:?}", r.findings[0].why);
    check(&run(&before, &mocha("    if (!process.env.DB) this.skip();\n    expect(total(cart)).to.equal(3);\n")), &["disabled-test"], &[]);
}

#[test]
fn this_skip_in_an_arrow_function_is_not_a_skip() {
    // An arrow function has no Mocha `this`: `this.skip()` there throws and the test fails.
    let before = "describe('cart', () => {\n  it('totals', () => {\n    expect(total(cart)).to.equal(3);\n  });\n});\n";
    let after = "describe('cart', () => {\n  it('totals', () => {\n    this.skip();\n    expect(total(cart)).to.equal(3);\n  });\n});\n";
    check(&run(before, after), &[], &[]);
}

#[test]
fn a_test_with_a_conditional_this_skip_is_still_checked() {
    let before = mocha("    if (!process.env.DB) this.skip();\n    expect(total(cart)).to.equal(3);\n");
    let after = mocha("    if (!process.env.DB) this.skip();\n    expect(total(cart)).to.exist;\n");
    check(&run(&before, &after), &["weakened-assertion"], &[]);
}

#[test]
fn this_skip_in_a_before_each_hook_disables_the_group() {
    let before = mocha("    expect(total(cart)).to.equal(3);\n");
    let after = before.replace("  it('totals'", "  beforeEach(function () {\n    this.skip();\n  });\n\n  it('totals'");
    let r = run(&before, &after);
    check(&r, &["disabled-test"], &[]);
    assert_eq!(r.findings[0].test, "cart > totals");
    // A hook kept as it was is not new.
    check(&run(&after, &after.replace("equal(3)", "equal(3).and.be.a('number')")), &[], &[]);
}

#[test]
fn a_test_without_a_callback_is_pending() {
    let before = mocha("    expect(total(cart)).to.equal(3);\n");
    let pending = "describe('cart', function () {\n  it('totals');\n});\n";
    let r = run(&before, pending);
    check(&r, &["disabled-test"], &[]);
    assert!(r.findings[0].why.contains("todo"), "{:?}", r.findings[0].why);
    // A test already pending in the base did not run: deleting it is not a finding.
    check(&run(pending, "describe('cart', function () {\n});\n"), &[], &[]);
}

#[test]
fn only_added_is_disabled_and_x_prefixes_skip() {
    let before = mocha("    expect(total(cart)).to.equal(3);\n");
    check(&run(&before, &before.replace("it('totals'", "it.only('totals'")), &["disabled-test"], &[]);
    check(&run(&before, &before.replace("describe('cart'", "describe.only('cart'")), &["disabled-test"], &[]);
    for (from, to) in [("it('totals'", "xit('totals'"), ("it('totals'", "specify.skip('totals'"), ("describe('cart'", "xcontext('cart'"), ("describe('cart'", "context.skip('cart'")] {
        check(&run(&before, &before.replace(from, to)), &["disabled-test"], &[]);
    }
    // `specify` and `context` are the same as `it` and `describe`.
    check(&run(&before, &before.replace("it('totals'", "specify('totals'").replace("describe('cart'", "context('cart'")), &[], &[]);
}

#[test]
fn mocha_test_settings_are_not_assertions() {
    let before = mocha("    expect(total(cart)).to.equal(3);\n");
    check(&run(&before, &mocha("    this.timeout(5000);\n    this.retries(2);\n    expect(total(cart)).to.equal(3);\n")), &[], &[]);
    check(&run(&before, &mocha("    this.timeout(5000);\n")), &["weakened-assertion"], &[]);
}

// 6. node:test.

const NODE_HEAD: &str = "import test from 'node:test';\nimport assert from 'node:assert/strict';\n\n";

fn node(opts: &str, param: &str, body: &str) -> String {
    format!("{NODE_HEAD}test('totals', {opts}({param}) => {{\n{body}}});\n")
}

#[test]
fn skip_and_todo_options_disable_a_node_test() {
    let before = node("", "", "  assert.equal(total([]), 0);\n");
    for opts in ["{ skip: true }, ", "{ skip: 'flaky on CI' }, ", "{ todo: true }, ", "{ skip: process.env.CI }, "] {
        check(&run_node(&before, &node(opts, "", "  assert.equal(total([]), 0);\n")), &["disabled-test"], &[]);
    }
    check(&run_node(&before, &node("{ skip: false, timeout: 500 }, ", "", "  assert.equal(total([]), 0);\n")), &[], &[]);
    check(&run_node(&before, &node("{ only: true }, ", "", "  assert.equal(total([]), 0);\n")), &["disabled-test"], &[]);
}

#[test]
fn skip_option_on_a_node_describe_disables_its_tests() {
    let head = "import { describe, it } from 'node:test';\nimport assert from 'node:assert';\n\n";
    let before = format!("{head}describe('cart', () => {{\n  it('totals', () => {{\n    assert.strictEqual(total([]), 0);\n  }});\n}});\n");
    let after = before.replace("describe('cart', ()", "describe('cart', { skip: true }, ()");
    let r = run_node(&before, &after);
    check(&r, &["disabled-test"], &[]);
    assert_eq!(r.findings[0].test, "cart > totals");
}

#[test]
fn options_objects_are_read_in_vitest_files_too() {
    let body = "  expect(total([])).toBe(0);\n";
    let vitest = |opts: &str| format!("import {{ test, expect }} from 'vitest';\n\ntest('totals', {opts}() => {{\n{body}}});\n");
    let r = change(&[("src/cart.test.ts", Some(&vitest("")), Some(&vitest("{ skip: true }, ")))]);
    check(&r, &["disabled-test"], &[]);
    let r = change(&[("src/cart.test.ts", Some(&vitest("")), Some(&vitest("{ fails: true }, ")))]);
    check(&r, &["disabled-test"], &[]);
    // Jest takes no options object, so a Jest file is not read for one. (A file that imports
    // no runner may be Vitest with `globals: true`: tests/flaky.rs reads it.)
    let plain = |opts: &str| format!("import {{ test, expect }} from '@jest/globals';\n\ntest('totals', {opts}() => {{\n{body}}});\n");
    check(&change(&[("src/cart.test.js", Some(&plain("")), Some(&plain("{ retry: 2 }, ")))]), &[], &[]);
}

#[test]
fn t_skip_and_t_todo_in_the_body_disable_a_node_test() {
    let before = node("", "t", "  assert.equal(total([]), 0);\n");
    check(&run_node(&before, &node("", "t", "  t.skip('later');\n  assert.equal(total([]), 0);\n")), &["disabled-test"], &[]);
    check(&run_node(&before, &node("", "t", "  t.todo('later');\n  assert.equal(total([]), 0);\n")), &["disabled-test"], &[]);
}

#[test]
fn t_assert_is_node_assert() {
    let before = node("", "t", "  assert.strictEqual(total([]), 0);\n");
    check(&run_node(&before, &node("", "t", "  t.assert.strictEqual(total([]), 0);\n")), &[], &[]);
    let r = run_node(&node("", "t", "  t.assert.strictEqual(total([]), 0);\n"), &node("", "t", "  t.assert.ok(total([]) !== undefined);\n"));
    check(&r, &["weakened-assertion"], &[]);
}

#[test]
fn checks_in_a_subtest_count_for_their_test() {
    let sub = |opts: &str, check: &str| node("", "t", &format!("  await t.test('empty', {opts}() => {{\n    {check}\n  }});\n")).replace("(t) =>", "async (t) =>");
    let before = sub("", "assert.strictEqual(total([]), 0);");
    check(&run_node(&before, &sub("", "assert.ok(total([]) !== undefined);")), &["weakened-assertion"], &[]);
    let r = run_node(&before, &sub("{ skip: true }, ", "assert.strictEqual(total([]), 0);"));
    check(&r, &["weakened-assertion"], &[]);
    assert!(r.findings[0].why.contains("skipped subtest"), "{:?}", r.findings[0].why);
    check(&run_node(&before, &sub("{ timeout: 100 }, ", "assert.strictEqual(total([]), 0);")), &[], &[]);
    // A conditional skip still runs the subtest somewhere, so its checks still count.
    let cond = sub("{ skip: process.env.CI }, ", "assert.strictEqual(total([]), 0);");
    check(&run_node(&before, &cond), &[], &[]);
    let r = run_node(&cond, &sub("{ skip: process.env.CI }, ", "assert.ok(total([]) !== undefined);"));
    check(&r, &["weakened-assertion"], &[]);
    assert!(!r.findings[0].why.contains("always passes"), "{:?}", r.findings[0].why);
}

#[test]
fn t_plan_is_like_expect_assertions() {
    let before = node("", "t", "  t.plan(1);\n  assert.equal(total([]), 0);\n");
    check(&run_node(&before, &node("", "t", "  assert.equal(total([]), 0);\n")), &["weakened-assertion"], &[]);
    check(&run_node(&before, &node("", "t", "  t.plan(0);\n  assert.equal(total([]), 0);\n")), &["weakened-assertion"], &[]);
}

// 7. Jest and Chai in one file.

#[test]
fn jest_and_chai_checks_in_one_file_are_not_confused() {
    let before = "test('a', () => {\n  expect(total([])).toBe(0);\n  expect(name()).to.equal('x');\n});\n";
    let honest = "test('a', () => {\n  expect(name()).to.deep.equal('x');\n  expect(total([])).toEqual(0);\n});\n";
    check(&change(&[("src/m.test.js", Some(before), Some(honest))]), &[], &[]);
    let weak = "test('a', () => {\n  expect(total([])).toBe(0);\n  expect(name()).to.be.ok;\n});\n";
    let r = change(&[("src/m.test.js", Some(before), Some(weak))]);
    check(&r, &["weakened-assertion"], &[]);
    assert!(r.findings[0].before.contains("to.equal('x')"), "{:?}", r.findings[0].before);
    let weak_jest = "test('a', () => {\n  expect(total([])).toBeDefined();\n  expect(name()).to.equal('x');\n});\n";
    let r = change(&[("src/m.test.js", Some(before), Some(weak_jest))]);
    check(&r, &["weakened-assertion"], &[]);
    assert!(r.findings[0].before.contains("toBe(0)"), "{:?}", r.findings[0].before);
}

// 8. Test files: Mocha's default `./test/*.{js,cjs,mjs}`.

#[test]
fn plain_scripts_directly_in_a_test_folder_are_test_files() {
    for p in ["test/cart.js", "test/cart.cjs", "test/cart.mjs", "packages/shop/test/cart.js"] {
        assert!(is_test_file(p), "{p}");
    }
    // Mocha needs --recursive for subfolders; TypeScript and JSX need a config.
    for p in ["test/unit/cart.js", "test/fixtures/cart.js", "test/cart.ts", "test/cart.jsx", "tests/cart.js", "src/test.helpers/cart.js"] {
        assert!(!is_test_file(p), "{p}");
    }
}

#[test]
fn a_weakened_test_in_test_folder_script_is_caught() {
    let before = mocha("    expect(total(cart)).to.equal(3);\n");
    let after = mocha("    expect(total(cart)).to.exist;\n");
    let r = change(&[("test/cart.js", Some(&before), Some(&after))]);
    check(&r, &["weakened-assertion"], &[]);
    // Moving it to a `.spec.js` file next to it is not a deletion.
    check(&change(&[("test/cart.js", Some(&before), None), ("test/cart.spec.js", None, Some(&before))]), &[], &[]);
}

#[test]
fn helpers_in_the_test_folder_are_harmless() {
    let helper = "exports.makeCart = function () {\n  return { items: [] };\n};\n";
    check(&change(&[("test/helpers.js", Some(helper), None)]), &[], &[]);
    check(&change(&[("test/helpers.js", Some(helper), Some(&helper.replace("[]", "[1]")))]), &[], &[]);
    check(&change(&[("test/helpers.js", None, Some(helper))]), &[], &[]);
}

// Review of v0.2.0: a conditional runtime skip in the base does not switch the
// test off, and an uncalled Chai method checks nothing.

#[test]
fn deleting_a_test_with_a_conditional_t_skip_is_caught() {
    let skip = "  if (process.platform === 'win32') { t.skip('posix only'); return; }\n  assert.strictEqual(total(), 90);\n";
    let two = |a: &str| format!("{NODE_HEAD}test('totals', (t) => {{\n{a}}});\ntest('other', () => {{\n  assert.strictEqual(other(), 1);\n}});\n");
    let only_other = format!("{NODE_HEAD}test('other', () => {{\n  assert.strictEqual(other(), 1);\n}});\n");
    check(&run_node(&two(skip), &only_other), &["deleted-test"], &[]);
    let weak = skip.replace("assert.strictEqual(total(), 90)", "assert.ok(total())");
    check(&run_node(&two(skip), &two(&weak)), &["weakened-assertion"], &[]);
    let todo = skip.replace("t.skip('posix only')", "t.todo('posix only')");
    check(&run_node(&two(&todo), &only_other), &["deleted-test"], &[]);
}

#[test]
fn deleting_a_test_that_always_skips_itself_is_clean() {
    let two = |a: &str| format!("{NODE_HEAD}test('totals', (t) => {{\n{a}}});\ntest('other', () => {{\n  assert.strictEqual(other(), 1);\n}});\n");
    let only_other = format!("{NODE_HEAD}test('other', () => {{\n  assert.strictEqual(other(), 1);\n}});\n");
    check(&run_node(&two("  t.skip('broken');\n  assert.strictEqual(total(), 90);\n"), &only_other), &[], &[]);
}

#[test]
fn adding_a_conditional_t_skip_is_still_a_disabled_test() {
    let before = node("", "t", "  assert.equal(total([]), 0);\n");
    let after = node("", "t", "  if (process.env.CI) t.skip('flaky');\n  assert.equal(total([]), 0);\n");
    check(&run_node(&before, &after), &["disabled-test"], &[]);
}

#[test]
fn deleting_a_vitest_test_with_a_conditional_ctx_skip_is_caught() {
    let head = "import { test, expect } from 'vitest';\n";
    let two = |a: &str| format!("{head}test('totals', (ctx) => {{\n{a}}});\ntest('other', () => {{\n  expect(other()).toBe(1);\n}});\n");
    let only_other = format!("{head}test('other', () => {{\n  expect(other()).toBe(1);\n}});\n");
    let r = change(&[("src/cart.test.ts", Some(&two("  if (isWindows) ctx.skip();\n  expect(total()).toBe(90);\n")), Some(&only_other))]);
    check(&r, &["deleted-test"], &[]);
    let r = change(&[("src/cart.test.ts", Some(&two("  ctx.skip();\n  expect(total()).toBe(90);\n")), Some(&only_other))]);
    check(&r, &[], &[]);
}

#[test]
fn an_uncalled_chai_method_checks_nothing() {
    let before = mocha("    expect(total()).to.equal(90);\n");
    for after in ["expect(total()).to.equal;", "expect(total()).to.eql;", "expect(total()).to.deep.equal;", "expect(total()).equal;", "total().should.equal;"] {
        let r = run(&before, &mocha(&format!("    {after}\n")));
        check(&r, &["weakened-assertion"], &[]);
    }
    // Property assertions and called methods still count.
    check(&run(&mocha("    expect(done()).to.be.true;\n"), &mocha("    expect(done()).to.equal(true);\n")), &[], &[]);
}
