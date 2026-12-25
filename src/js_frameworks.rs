//! Mocha, Chai (`expect`, `should`, `assert`, chai-as-promised) and the Node.js test
//! runner (`node:test`) on top of the Jest / Vitest reading in `extract_js`.
//!
//! A child module of `extract_js`, so it uses that module's private helpers.
//! Each function here is called from one small hook there and returns `None`
//! (or `false`) when the code is not one of the forms it knows, which leaves the
//! Jest / Vitest reading as it was.

use tree_sitter::Node;

use super::{Chain, Js, Walker, args_of, first_param, fn_params, is_fn, is_literal, literal_truthy, nospace, predicate};
use crate::lang::{named_children, snippet, text};
use crate::suite::{Assertion, Ctx, FileTests};

/// Chai words that only make an assertion read well, flags (`not`, `deep`,
/// `eventually`) and chainable methods (`a`, `include`, `length`) that assert
/// nothing until they are called. A chain that ends in one of them checks nothing.
const CHAIN_WORDS: &[&str] = &[
    "to", "be", "been", "is", "that", "which", "and", "has", "have", "with", "at", "of", "same", "but", "does",
    "still", "also", "deep", "not", "nested", "own", "ordered", "any", "all", "itself", "a", "an", "include",
    "includes", "contain", "contains", "length", "lengthOf", "eventually",
];

/// Chai, chai-as-promised and sinon-chai properties that assert without being
/// called: `expect(x).to.be.true`, `expect(p).to.be.rejected`.
const PROPERTY_ASSERTIONS: &[&str] = &[
    "true", "false", "null", "undefined", "NaN", "ok", "exist", "empty", "finite", "arguments", "Arguments",
    "extensible", "sealed", "frozen", "rejected", "fulfilled", "called", "calledOnce", "calledTwice",
    "calledThrice", "calledWithNew",
];

/// Chai methods that assert only when called: `expect(x).to.equal;` checks nothing.
const METHOD_ASSERTIONS: &[&str] = &[
    "equal", "equals", "eq", "eql", "eqls", "above", "gt", "greaterThan", "least", "gte", "greaterThanOrEqual",
    "below", "lt", "lessThan", "most", "lte", "lessThanOrEqual", "within", "instanceof", "instanceOf", "property",
    "ownProperty", "haveOwnProperty", "ownPropertyDescriptor", "match", "matches", "string", "keys", "key", "throw",
    "throws", "Throw", "respondTo", "respondsTo", "satisfy", "satisfies", "closeTo", "approximately", "members",
    "oneOf", "change", "changes", "increase", "increases", "decrease", "decreases", "by", "rejectedWith", "become",
    "becomes", "fulfilledWith", "calledWith", "calledOnceWith", "calledWithExactly", "calledOnceWithExactly",
    "strictEqual", "deepEqual",
];

/// Function kinds with their own parameters (and, except arrows, their own `this`).
const FUNCTION_KINDS: &[&str] =
    &["function_expression", "function", "function_declaration", "generator_function", "arrow_function", "method_definition", "class"];

/// Does `body` call a function whose callee (spaces removed) passes `is`, outside
/// nested functions? `Some(false)` when such a call is a statement of the body
/// itself, so it always runs; `Some(true)` when every such call sits under a
/// condition or in a nested block; `None` when there is none.
pub(super) fn skip_call(body: Node, src: &str, is: &dyn Fn(&str) -> bool) -> Option<bool> {
    let mut found = None;
    let mut stack = vec![body];
    while let Some(n) = stack.pop() {
        if n != body && FUNCTION_KINDS.contains(&n.kind()) {
            continue;
        }
        if n.kind() == "call_expression" && n.child_by_field_name("function").is_some_and(|f| is(&nospace(text(f, src)))) {
            let top = n == body
                || n.parent().filter(|p| p.kind() == "expression_statement").and_then(|p| p.parent()) == Some(body);
            if top {
                return Some(false);
            }
            found = Some(true);
        }
        stack.extend(named_children(n));
    }
    found
}

/// The skip text for a runtime skip call: conditional ones are marked so the
/// base test still counts as running.
pub(super) fn skip_text(call: &str, conditional: bool) -> String {
    if conditional { format!("{call} (conditional)") } else { call.to_string() }
}

/// Mocha hooks whose `this.skip()` skips every test of their group.
const SKIP_HOOKS: &[&str] = &["before", "beforeEach", "suiteSetup", "setup"];

const NOT_AWAITED: &str = "async assertion is not awaited or returned";

/// `expect(x)` and the other calls a matcher chain starts from.
pub(super) fn expect_root(f: &str) -> bool {
    matches!(f, "expect" | "expect.soft" | "expect.poll" | "chai.expect")
}

/// Where a Chai chain starts.
#[derive(Clone, Copy)]
enum Root<'t> {
    /// `expect(x)`: the subject is the first argument.
    Expect(Node<'t>),
    /// `x.should`: the subject is `x`.
    Should(Node<'t>),
    /// `should.exist(x)`: the subject is the first argument of the call.
    ShouldStatic,
}

/// One `.name` of a chain, with the call made on it (`.equal(3)`), if any.
struct Link<'t> {
    name: String,
    call: Option<Node<'t>>,
    /// The member expression that ends with this name.
    member: Node<'t>,
}

/// Read `node` as a Chai chain: where it starts and its links in order.
fn links<'t>(src: &str, node: Node<'t>) -> Option<(Root<'t>, Vec<Link<'t>>)> {
    let mut links = Vec::new();
    let mut call = None;
    let mut cur = node;
    let root = loop {
        match cur.kind() {
            "call_expression" => {
                let f = cur.child_by_field_name("function")?;
                if expect_root(&nospace(text(f, src))) {
                    break Root::Expect(cur);
                }
                if f.kind() != "member_expression" {
                    return None;
                }
                call = Some(cur);
                cur = f;
            }
            "member_expression" => {
                let name = text(cur.child_by_field_name("property")?, src).to_string();
                let obj = cur.child_by_field_name("object")?;
                if name == "should" {
                    if call.is_some() {
                        return None; // `x.should(...)` is something else
                    }
                    break Root::Should(obj);
                }
                links.push(Link { name, call: call.take(), member: cur });
                cur = obj;
            }
            "identifier" if text(cur, src) == "should" && !links.is_empty() => break Root::ShouldStatic,
            _ => return None,
        }
    };
    links.reverse();
    Some((root, links))
}

/// Does this link make an assertion of its own? Every call does, except
/// chai-as-promised's `.notify(done)`; an unknown property does at the end of
/// the chain (a plugin's assertion such as chai-http's `.json`).
fn is_assertion(l: &Link, last: bool) -> bool {
    if l.name == "notify" {
        return false;
    }
    let name = l.name.as_str();
    l.call.is_some()
        || PROPERTY_ASSERTIONS.contains(&name)
        || (last && !CHAIN_WORDS.contains(&name) && !METHOD_ASSERTIONS.contains(&name))
}

/// Chai chains the `expect(x).matcher(y)` reading does not cover: the `should`
/// style, several assertions chained with `.and`, a chain that ends in a language
/// word (`expect(x).to.be`, which checks nothing), and a property assertion that
/// is awaited or returned (`await expect(p).to.be.rejected`). One assertion per
/// link that asserts, with the flags (`not`, `eventually`) set before it.
/// `None` leaves a plain `expect(x)...matcher(y)` to the generic reading.
pub(super) fn chai_chain<'t>(w: &Walker<'_, '_, 't>, node: Node<'t>, ctx: Ctx) -> Option<Vec<Assertion>> {
    let src = w.src();
    let parent = w.js.parents.of(node);
    if node.kind() == "member_expression"
        && parent.is_some_and(|p| {
            p.kind() == "member_expression"
                || (p.kind() == "call_expression" && p.child_by_field_name("function") == Some(node))
        })
    {
        return None; // not the end of the chain
    }
    let (root, links) = links(src, node)?;
    let n = links.len();
    if n == 0 {
        return None;
    }
    let steps: Vec<usize> = (0..n).filter(|&i| is_assertion(&links[i], i + 1 == n)).collect();
    let statement = parent.is_some_and(|p| p.kind() == "expression_statement");
    let generic = matches!(root, Root::Expect(_))
        && steps.as_slice() == [n - 1]
        && (node.kind() == "call_expression" || statement);
    if generic {
        return None;
    }
    let subject = match root {
        Root::Expect(c) => args_of(c).first().copied(),
        Root::Should(s) => Some(s),
        Root::ShouldStatic => None,
    };
    if matches!(root, Root::ShouldStatic) && steps.as_slice() != [n - 1] {
        return None;
    }
    let notify = links.iter().any(|l| l.name == "notify" && l.call.is_some());
    let mut out = Vec::new();
    for &i in &steps {
        let l = &links[i];
        let mut props: Vec<String> = links[..i].iter().map(|x| x.name.clone()).collect();
        if notify {
            props.push("notify".to_string());
        }
        let mut args = l.call.map(args_of).unwrap_or_default();
        let mut subj = subject;
        if matches!(root, Root::ShouldStatic) {
            if args.is_empty() {
                return None;
            }
            subj = Some(args.remove(0));
        }
        let ch = Chain { subject: subj, props, matcher: l.name.clone(), called: l.call.is_some() };
        let mut a = w.chain_assertion(l.call.unwrap_or(l.member), ch, &args);
        a.apply_ctx(&ctx);
        out.push(a);
    }
    if out.is_empty() {
        let mut a = w.js.mk("expect", 0, subject, &[], false, node);
        a.note = Some("the chain ends before any assertion".into());
        a.apply_ctx(&ctx);
        out.push(a);
    }
    Some(out)
}

/// Chai and should.js names the shared matcher table reads as something else:
/// `(family, level, symmetric)`, given the words before the matcher.
pub(super) fn family(m: &str, props: &[String]) -> Option<(String, u8, bool)> {
    let flag = |w: &[&str]| props.iter().any(|p| w.contains(&p.as_str()));
    Some(match m {
        // `.members(set)` is set equality unless `.include` / `.contain` makes it a subset.
        "members" if !flag(&["include", "includes", "contain", "contains"]) => ("eq".into(), 3, true),
        "become" | "becomes" | "fulfilledWith" | "exactly" => ("eq".into(), 3, true),
        "rejected" => ("raises".into(), 1, false),
        "fulfilled" => ("fulfilled".into(), 1, false),
        "containEql" | "containDeep" => ("contains".into(), 2, false),
        "type" => ("instance".into(), 2, false),
        "calledOnceWith" | "calledOnceWithExactly" => ("called_with".into(), 3, false),
        _ => return None,
    })
}

/// A chai-as-promised assertion: it checks a promise and only fails the test if
/// the test awaits or returns it (or hands it to `.notify(done)`).
pub(super) fn promised(props: &[String], m: &str) -> bool {
    !props.iter().any(|p| p == "notify")
        && (props.iter().any(|p| p == "eventually")
            || matches!(m, "rejected" | "rejectedWith" | "fulfilled" | "become" | "becomes" | "fulfilledWith"))
}

/// `chai.assert.equal` and node:test's `t.assert.equal` are `assert.equal`.
pub(super) fn assert_alias(ft: String, params: &[String]) -> String {
    if let Some(rest) = ft.strip_prefix("chai.assert.") {
        return format!("assert.{rest}");
    }
    if let Some((head, rest)) = ft.split_once(".assert.")
        && params.first().is_some_and(|p| p == head)
    {
        return format!("assert.{rest}");
    }
    ft
}

/// Chai's `assert.*` functions that node's `assert` does not have, read like the
/// matching `expect` chain: `assert.isTrue(x)` is `expect(x).to.be.true`,
/// `assert.isAbove(x, 2)` is `expect(x).to.be.above(2)`. Node's own functions
/// (`equal`, `ok`, `throws`, `match`, ...) return `None` and keep their reading.
pub(super) fn chai_assert<'t>(w: &Walker<'_, '_, 't>, name: &str, args: &[Node<'t>], call: Node<'t>) -> Option<Assertion> {
    let js = w.js;
    let (name, mut is_async) = match name.strip_prefix("eventually.") {
        Some(n) => (n, true),
        None => (name, false),
    };
    let a0 = args.first().copied();
    let tail = args.get(1..2).unwrap_or(&[]);
    let rest = args.get(1..).unwrap_or(&[]);
    let typed = |t: &str| {
        let mut a = js.mk("instance", 2, a0, &[], false, call);
        a.expected = vec![format!("S:{t}")];
        a
    };
    let mut a = match name {
        "isTrue" | "isFalse" => {
            if let Some(s) = a0
                && predicate(Some(s), w.src()).is_some()
            {
                return Some(w.condition(s, name == "isFalse", call));
            }
            let mut a = js.mk("eq", 3, a0, &[], false, call);
            a.expected = vec![if name == "isTrue" { "true" } else { "false" }.to_string()];
            a
        }
        "isNotTrue" | "isNotFalse" => {
            let mut a = js.mk("not_eq", 1, a0, &[], false, call);
            a.expected = vec![if name == "isNotTrue" { "true" } else { "false" }.to_string()];
            a
        }
        "isNotOk" | "notOk" => match a0 {
            Some(c) => w.condition(c, true, call),
            None => js.mk("falsy", 1, None, &[], false, call),
        },
        "notExists" => js.mk("not_defined", 1, a0, &[], false, call),
        "isNaN" => js.mk("nan", 3, a0, &[], false, call),
        "isNotNaN" => js.mk("not_nan", 1, a0, &[], false, call),
        "isAbove" => js.mk("gt", 2, a0, tail, false, call),
        "isBelow" => js.mk("lt", 2, a0, tail, false, call),
        "isAtLeast" => js.mk("ge", 2, a0, tail, false, call),
        "isAtMost" => js.mk("le", 2, a0, tail, false, call),
        "typeOf" => js.mk("instance", 2, a0, tail, false, call),
        "isArray" => typed("array"),
        "isString" => typed("string"),
        "isNumber" => typed("number"),
        "isObject" => typed("object"),
        "isFunction" => typed("function"),
        "isBoolean" => typed("boolean"),
        "notTypeOf" | "notInstanceOf" | "isNotArray" | "isNotString" | "isNotNumber" | "isNotObject"
        | "isNotFunction" | "isNotBoolean" => js.mk("not_instance", 1, a0, tail, false, call),
        "deepInclude" | "nestedInclude" | "ownInclude" | "deepNestedInclude" | "deepOwnInclude" => {
            js.mk("contains", 2, a0, tail, false, call)
        }
        "notInclude" | "notDeepInclude" | "notNestedInclude" | "notOwnInclude" => js.mk("not_contains", 1, a0, tail, false, call),
        "notMatch" => js.mk("not_match", 1, a0, tail, false, call),
        "nestedProperty" | "deepProperty" | "ownProperty" | "propertyVal" | "deepPropertyVal" | "nestedPropertyVal"
        | "deepNestedPropertyVal" | "ownPropertyVal" | "deepOwnPropertyVal" => js.mk("property", 2, a0, rest, false, call),
        "notProperty" | "notNestedProperty" | "notOwnProperty" | "notPropertyVal" | "notDeepPropertyVal" => {
            js.mk("not_property", 1, a0, rest, false, call)
        }
        "hasAllKeys" | "hasAnyKeys" | "containsAllKeys" | "hasAllDeepKeys" | "hasAnyDeepKeys" | "containsAllDeepKeys" => {
            js.mk("partial", 2, a0, rest, false, call)
        }
        "sameDeepMembers" | "sameOrderedMembers" | "sameDeepOrderedMembers" => js.mk("eq", 3, a0, tail, true, call),
        "notSameMembers" | "notSameDeepMembers" | "notSameOrderedMembers" | "notSameDeepOrderedMembers" => {
            js.mk("not_eq", 1, a0, tail, false, call)
        }
        "includeMembers" | "includeDeepMembers" | "includeOrderedMembers" | "includeDeepOrderedMembers" => {
            js.mk("partial", 2, a0, tail, false, call)
        }
        "closeTo" | "approximately" => js.mk("close", 3, a0, rest, false, call),
        "isEmpty" => js.mk("length", 2, a0, &[], false, call),
        "isNotEmpty" => js.mk("not_length", 1, a0, &[], false, call),
        "snapshot" => js.mk("snapshot", 3, a0, rest, false, call),
        "isRejected" => {
            is_async = true;
            js.mk("raises", if args.len() > 1 { 3 } else { 1 }, a0, rest, false, call)
        }
        "isFulfilled" => {
            is_async = true;
            js.mk("fulfilled", 1, a0, &[], false, call)
        }
        "becomes" => {
            is_async = true;
            js.mk("eq", 3, a0, tail, true, call)
        }
        "equal" | "strictEqual" | "deepEqual" | "deepStrictEqual" if is_async => js.mk("eq", 3, a0, tail, true, call),
        other if is_async => js.mk(other, 2, a0, rest, false, call),
        _ => return None,
    };
    if is_async && !w.awaited(call) {
        a.level = 0;
        a.note = Some(NOT_AWAITED.into());
    }
    Some(a)
}

/// Calls on node:test's test context `t` that the generic reading misses:
/// `t.plan(n)` (like `expect.assertions(n)`) and a subtest `t.test(...)` that is
/// skipped. The checks of a subtest that runs count for its test as they are.
pub(super) fn context_call<'t>(w: &Walker<'_, '_, 't>, call: Node<'t>, ctx: Ctx) -> Option<Vec<Assertion>> {
    let src = w.src();
    let f = call.child_by_field_name("function")?;
    let obj = f.child_by_field_name("object").filter(|o| o.kind() == "identifier")?;
    if w.params.first().map(String::as_str) != Some(text(obj, src)) {
        return None;
    }
    let args = args_of(call);
    match text(f.child_by_field_name("property")?, src) {
        "plan" => {
            let zero = args.first().is_some_and(|a| text(*a, src) == "0");
            let mut a = w.js.mk("expect_assertions", if zero { 0 } else { 3 }, None, &args, false, call);
            if zero {
                a.note = Some("expects zero assertions".into());
            }
            a.apply_ctx(&ctx);
            Some(vec![a])
        }
        "test" => {
            let cb = args.iter().skip(1).rev().copied().find(|a| is_fn(*a))?;
            let body = cb.child_by_field_name("body")?;
            // A conditional skip (`{ skip: cond }`) still runs the subtest somewhere: its checks count.
            let off = |key: &str| option(w.js, &args, key) == Some(Some(true));
            let skipped = off("skip") || off("todo") || runtime_skip(w.js, cb, body).is_some() || context_skip(src, cb, body);
            if !skipped {
                return None;
            }
            let params = fn_params(cb, src);
            let sub = Walker { js: w.js, test_body: w.test_body, params: &params };
            let mut v = Vec::new();
            sub.walk(body, ctx, &mut v);
            for a in &mut v {
                a.level = 0;
                a.note = Some("inside a skipped subtest".into());
            }
            Some(v)
        }
        _ => None,
    }
}

/// `t.skip(...)` on the function's own context, as a statement of its body (a
/// skip under a condition still runs the subtest somewhere).
fn context_skip(src: &str, f: Node, body: Node) -> bool {
    first_param(f).is_some_and(|p| {
        let callee = format!("{}.skip", text(p, src));
        p.kind() == "identifier" && skip_call(body, src, &|c| c == callee) == Some(false)
    })
}

/// The value of `key` in the options object of a test call
/// (`test('x', { skip: true }, fn)`): `Some(Some(truthy))` for a constant,
/// `Some(None)` for a value only known when the test runs, `None` when absent.
fn option<'t>(js: &Js<'_, 't>, args: &[Node<'t>], key: &str) -> Option<Option<bool>> {
    let src = js.src;
    for p in named_children(options_object(js, args)?) {
        match p.kind() {
            "shorthand_property_identifier" if text(p, src) == key => return Some(None),
            "pair" => {
                let (Some(k), Some(v)) = (p.child_by_field_name("key"), p.child_by_field_name("value")) else {
                    continue;
                };
                if text(k, src).trim_matches(|c| c == '\'' || c == '"' || c == '`') == key {
                    return Some(is_literal(v, src).then(|| literal_truthy(v, src)));
                }
            }
            _ => {}
        }
    }
    None
}

/// The options object of a test call: written inline, or a `const` object of the file.
fn options_object<'t>(js: &Js<'_, 't>, args: &[Node<'t>]) -> Option<Node<'t>> {
    args.iter().skip(1).find_map(|a| match a.kind() {
        "object" => Some(*a),
        "identifier" => js.consts.get(text(*a, js.src)).copied().filter(|v| v.kind() == "object"),
        _ => None,
    })
}

/// Options objects are read only in files of runners that take them:
/// node:test and Vitest (`test(name, { skip: true }, fn)`).
fn takes_options(out: &FileTests) -> bool {
    out.imports.iter().any(|s| s == "node:test" || s == "vitest")
}

/// A skip set in the options object: `{ skip: true }`, `{ skip: 'reason' }`,
/// `{ skip: cond }` (conditional), Vitest's `{ fails: true }`.
pub(super) fn option_skip<'t>(js: &Js<'_, 't>, args: &[Node<'t>], out: &FileTests) -> Option<String> {
    if !takes_options(out) {
        return None;
    }
    let shown = snippet(options_object(js, args)?, js.src);
    match option(js, args, "skip") {
        Some(Some(true)) => return Some(format!("skip option {shown}")),
        Some(None) => return Some(format!("skip option {shown} (conditional)")),
        _ => {}
    }
    match option(js, args, "fails") {
        Some(Some(true)) => Some(format!("{shown} (expects failure)")),
        _ => None,
    }
}

/// `{ only: true }` in the options object.
pub(super) fn option_only<'t>(js: &Js<'_, 't>, args: &[Node<'t>], out: &FileTests) -> bool {
    takes_options(out) && option(js, args, "only") == Some(Some(true))
}

/// A test that is only a name, `it('works')`, is pending in Mocha (and a todo in
/// Vitest); `{ todo: true }` in the options object makes a todo in node:test.
pub(super) fn todo<'t>(js: &Js<'_, 't>, args: &[Node<'t>], out: &FileTests) -> bool {
    args.len() == 1 || (takes_options(out) && option(js, args, "todo") == Some(Some(true)))
}

/// A skip the test makes while it runs, other than Vitest's `ctx.skip()`:
/// Mocha's `this.skip()` in a `function` callback (an arrow function has no
/// Mocha `this`) and node:test's `t.todo()`.
pub(super) fn runtime_skip(js: &Js, f: Node, body: Node) -> Option<String> {
    let src = js.src;
    if matches!(f.kind(), "function_expression" | "function" | "function_declaration" | "generator_function")
        && let Some(conditional) = this_skip(js, body)
    {
        return Some(if conditional { "this.skip() (conditional)" } else { "this.skip()" }.to_string());
    }
    let p = first_param(f).filter(|p| p.kind() == "identifier")?;
    let callee = format!("{}.todo", text(p, src));
    let conditional = skip_call(body, src, &|c| c == callee)?;
    Some(skip_text(&format!("{callee}()"), conditional))
}

/// Does `body` call `this.skip()`, outside nested `function`s (which have their
/// own `this`)? `Some(true)` when every such call sits under a condition.
fn this_skip(js: &Js, body: Node) -> Option<bool> {
    let src = js.src;
    // `const self = this; self.skip()` is the same call.
    let body_text = nospace(text(body, src));
    let is_skip = |callee: String| {
        callee == "this.skip"
            || callee.strip_suffix(".skip").is_some_and(|o| ["self", "that", "_this"].contains(&o) && body_text.contains(&format!("{o}=this")))
    };
    let mut found = None;
    let mut stack = vec![body];
    while let Some(n) = stack.pop() {
        if n != body
            && matches!(n.kind(), "function_expression" | "function" | "function_declaration" | "generator_function" | "method_definition" | "class")
        {
            continue;
        }
        if n.kind() == "call_expression"
            && n.child_by_field_name("function").is_some_and(|f| is_skip(nospace(text(f, src))))
        {
            let top = js.parents.of(n).filter(|p| p.kind() == "expression_statement").and_then(|p| js.parents.of(p)) == Some(body);
            if top {
                return Some(false);
            }
            found = Some(true);
        }
        stack.extend(named_children(n));
    }
    found
}

/// `this.skip()` in a Mocha `before` / `beforeEach` hook directly in a group
/// body (or at the top of the file) skips every test of the group.
pub(super) fn hook_skip(js: &Js, body: Node) -> Option<String> {
    let src = js.src;
    for st in named_children(body).into_iter().filter(|s| s.kind() == "expression_statement") {
        let Some(call) = st.named_child(0).filter(|c| c.kind() == "call_expression") else { continue };
        let Some(name) = call.child_by_field_name("function").map(|f| text(f, src)).filter(|f| SKIP_HOOKS.contains(f)) else {
            continue;
        };
        for cb in args_of(call).into_iter().filter(|a| matches!(a.kind(), "function_expression" | "function")) {
            if let Some(b) = cb.child_by_field_name("body")
                && let Some(conditional) = this_skip(js, b)
            {
                let cond = if conditional { " (conditional)" } else { "" };
                return Some(format!("this.skip() in {name}{cond}"));
            }
        }
    }
    None
}
