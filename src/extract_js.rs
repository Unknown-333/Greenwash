//! Tests and assertions in Jest and Vitest files.

use std::cell::{OnceCell, RefCell};
use std::collections::{HashMap, HashSet};

use tree_sitter::Node;

use crate::extract_py::substitute;
use crate::lang::{self, Lang, line, named_children, snippet, text};
use crate::suite::{Assertion, Ctx, FileTests, FocusMark, Param, Row, TestCase};

#[path = "js_frameworks.rs"]
mod frameworks;

const TEST_BASES: &[&str] = &["test", "it", "xit", "xtest", "fit", "ftest", "specify", "xspecify"];
const GROUP_BASES: &[&str] = &["describe", "suite", "context", "xdescribe", "fdescribe", "xcontext", "xsuite"];
/// First parameter names of a callback-style test, which ends when it calls them.
const DONE_NAMES: &[&str] = &["done", "cb", "callback", "next"];
/// Calls that hand a caught error on to the test runner.
const ERROR_SINKS: &[&str] = &["done", "reject", "fail", "next", "cb", "callback"];
const NEVER_RUNS: &str = "registered in code that never runs";
/// Line and one-line text of each row of a table.
type RowSrc = Vec<(usize, String)>;

struct Js<'a, 't> {
    src: &'a str,
    path: &'a str,
    lang: Lang,
    helpers: HashMap<String, (Vec<String>, Node<'t>)>,
    consts: HashMap<String, Node<'t>>,
    /// How often each name is used in the file, not counting its declaration.
    refs: HashMap<String, usize>,
    parents: Parents<'t>,
    /// `references` of each test body (by node id), read once: a test with thousands of
    /// local functions asked for each of them.
    body_refs: RefCell<HashMap<usize, HashMap<String, usize>>>,
    /// Names changed somewhere in the file, read once and only when a loop names its table.
    changed: OnceCell<HashSet<&'a str>>,
    /// The variables of each block a table name was looked up in (by node id), read once.
    blocks: RefCell<HashMap<usize, HashMap<&'a str, Option<Node<'t>>>>>,
}

/// Parent lookups. `Node::parent` walks down from the root past every earlier sibling on
/// the way. tree-sitter keeps long lists balanced, so that is cheap, except where error
/// recovery left thousands of statements as siblings in one flat `ERROR` node: a lookup
/// per assertion then made a 5 MB file take minutes. Such a tree gets a table of every
/// named node's parent, read once.
struct Parents<'t>(Option<HashMap<usize, Node<'t>>>);

impl<'t> Parents<'t> {
    fn new(root: Node<'t>) -> Self {
        if !has_flat_error(root) {
            return Parents(None);
        }
        // Named nodes only: no reader asks for the parent of a `(` or a `;`, and they are
        // about half of all nodes.
        let mut map = HashMap::new();
        let mut stack = vec![root];
        while let Some(n) = stack.pop() {
            let mut c = n.walk();
            for ch in n.children(&mut c) {
                if ch.is_named() {
                    map.insert(ch.id(), n);
                }
                if ch.child_count() > 0 {
                    stack.push(ch);
                }
            }
        }
        Parents(Some(map))
    }

    /// What `n.parent()` returns.
    fn of(&self, n: Node<'t>) -> Option<Node<'t>> {
        match &self.0 {
            Some(map) if n.is_named() => map.get(&n.id()).copied(),
            _ => n.parent(),
        }
    }
}

/// Whether an `ERROR` node of the tree holds more than 64 nodes side by side. Only the
/// nodes on the way to an error are visited.
fn has_flat_error(root: Node) -> bool {
    let mut stack = vec![root];
    while let Some(n) = stack.pop() {
        if n.is_error() && n.child_count() > 64 {
            return true;
        }
        let mut c = n.walk();
        stack.extend(n.children(&mut c).filter(|ch| ch.has_error()));
    }
    false
}

#[derive(Clone, Default)]
struct Group {
    names: Vec<String>,
    skip: Option<String>,
    param: Option<Param>,
}

/// A parsed `test(...)` / `describe(...)` call.
struct Call<'t> {
    base: String,
    mods: Vec<String>,
    table: Option<Node<'t>>,
}

/// A callee read as `base.mod1.mod2`, with the table of `.each(table)` if any.
type Flat<'t> = (String, Vec<String>, Option<Node<'t>>);

pub fn extract(path: &str, src: &str, root: Node, lang: Lang, error_line: Option<usize>) -> FileTests {
    let mut out = FileTests::empty(path, lang);
    out.error_line = error_line;
    let refs = references(&lang::tokens(root, src, lang));
    let mut js = Js {
        src,
        path,
        lang,
        helpers: HashMap::new(),
        consts: HashMap::new(),
        refs,
        parents: Parents::new(root),
        body_refs: RefCell::new(HashMap::new()),
        changed: OnceCell::new(),
        blocks: RefCell::new(HashMap::new()),
    };
    js.scan(root, &mut out);
    let top = Group { skip: frameworks::hook_skip(&js, root), ..Group::default() };
    js.visit(root, &top, &mut out);
    out
}

/// Is `toks[i]` the name in its own declaration (`function f`, `const f`)?
fn declared_at(toks: &[String], i: usize) -> bool {
    i > 0 && matches!(toks[i - 1].as_str(), "function" | "const" | "let" | "var")
}

/// How often each name is used in `toks`, not counting where it is declared.
fn references(toks: &[String]) -> HashMap<String, usize> {
    let mut refs: HashMap<String, usize> = HashMap::new();
    for (i, t) in toks.iter().enumerate() {
        if !declared_at(toks, i) {
            *refs.entry(t.clone()).or_default() += 1;
        }
    }
    refs
}

fn unparen(mut n: Node) -> Node {
    while n.kind() == "parenthesized_expression" {
        match named_children(n).into_iter().find(|c| c.kind() != "comment") {
            Some(x) => n = x,
            None => break,
        }
    }
    n
}

/// `(always false, always true)` for a condition that is a constant.
fn const_bool(cond: Node, src: &str) -> (bool, bool) {
    let c = unparen(cond);
    if is_literal(c, src) {
        let t = literal_truthy(c, src);
        return (!t, t);
    }
    (false, false)
}

/// The branch is a `return`, or a block that holds one.
fn returns(branch: Node) -> bool {
    branch.kind() == "return_statement" || named_children(branch).iter().any(|x| x.kind() == "return_statement")
}

/// Does this code hold a `return`, outside nested functions?
fn returns_here(node: Node) -> bool {
    let mut stack = vec![node];
    while let Some(n) = stack.pop() {
        if n.kind() == "return_statement" {
            return true;
        }
        if n != node && (is_fn(n) || matches!(n.kind(), "function_declaration" | "class_declaration" | "method_definition")) {
            continue;
        }
        stack.extend(named_children(n));
    }
    false
}

/// Plain assignments that are statements of the test body itself:
/// `const t = 36;`, `let t;`, `t = 36;`.
fn plain_binds(body: Node, src: &str, toks: impl Fn(Node) -> Vec<String>) -> Vec<crate::suite::Bind> {
    let mut out = Vec::new();
    if body.kind() != "statement_block" {
        return out;
    }
    let constant = |v: Option<Node>| {
        let t = toks(v?);
        match t.as_slice() {
            [one] if crate::suite::const_token(one) => Some(one.clone()),
            _ => None,
        }
    };
    for st in named_children(body) {
        match st.kind() {
            "lexical_declaration" | "variable_declaration" => {
                for d in named_children(st).into_iter().filter(|d| d.kind() == "variable_declarator") {
                    if let Some(n) = d.child_by_field_name("name").filter(|n| n.kind() == "identifier") {
                        let value = d.child_by_field_name("value");
                        out.push(crate::suite::Bind { name: text(n, src).to_string(), line: line(d), value: constant(value) });
                    }
                }
            }
            "expression_statement" => {
                let Some(e) = named_children(st).into_iter().find(|c| c.kind() == "assignment_expression") else { continue };
                if let Some(l) = e.child_by_field_name("left").filter(|l| l.kind() == "identifier") {
                    out.push(crate::suite::Bind { name: text(l, src).to_string(), line: line(e), value: constant(e.child_by_field_name("right")) });
                }
            }
            _ => {}
        }
    }
    out
}

/// The first parameter of a function, without a TypeScript annotation wrapper.
fn first_param(f: Node) -> Option<Node> {
    if let Some(p) = f.child_by_field_name("parameter") {
        return Some(p);
    }
    let p = named_children(f.child_by_field_name("parameters")?).into_iter().find(|c| c.kind() != "comment")?;
    match p.kind() {
        "required_parameter" | "optional_parameter" => p.child_by_field_name("pattern"),
        "assignment_pattern" => p.child_by_field_name("left"),
        _ => Some(p),
    }
}

/// The local name `skip` gets in a destructured test context: `{ skip }` or `{ skip: s }`.
fn skip_binding(c: Node, src: &str) -> Option<String> {
    match c.kind() {
        "shorthand_property_identifier_pattern" if text(c, src) == "skip" => Some("skip".to_string()),
        "object_assignment_pattern" => c.child_by_field_name("left").and_then(|l| skip_binding(l, src)),
        "pair_pattern" => {
            let k = c.child_by_field_name("key")?;
            let v = c.child_by_field_name("value")?;
            (text(k, src) == "skip" && v.kind() == "identifier").then(|| text(v, src).to_string())
        }
        _ => None,
    }
}

/// Local names an `import` statement binds: `import d, { a, b as c } from './x'` gives `[d, a, c]`.
fn import_bindings(stmt: Node, src: &str) -> Vec<String> {
    let mut names = Vec::new();
    for clause in named_children(stmt).into_iter().filter(|c| c.kind() == "import_clause") {
        for c in named_children(clause) {
            match c.kind() {
                "identifier" => names.push(text(c, src).to_string()),
                "namespace_import" => names.extend(
                    named_children(c).into_iter().filter(|x| x.kind() == "identifier").map(|x| text(x, src).to_string()),
                ),
                "named_imports" => {
                    for s in named_children(c).into_iter().filter(|x| x.kind() == "import_specifier") {
                        if let Some(id) = s.child_by_field_name("alias").or_else(|| s.child_by_field_name("name")) {
                            names.push(text(id, src).to_string());
                        }
                    }
                }
                _ => {}
            }
        }
    }
    names
}

/// The local names a `require(...)` or `import(...)` result is bound to:
/// `const { a, b } = require('./x')` gives `[a, b]`; a bare call gives none.
fn required_names<'t>(call: Node<'t>, src: &str, parents: &Parents<'t>) -> Vec<String> {
    let mut cur = call;
    while let Some(p) = parents.of(cur) {
        match p.kind() {
            "member_expression" | "await_expression" | "parenthesized_expression" | "as_expression" | "non_null_expression" => cur = p,
            "variable_declarator" => {
                let mut names = Vec::new();
                if p.child_by_field_name("value") == Some(cur)
                    && let Some(n) = p.child_by_field_name("name") {
                        collect_binding_names(n, src, &mut names);
                    }
                return names;
            }
            _ => break,
        }
    }
    Vec::new()
}

/// A comparison or a negation checked against `true` / `false` is only as strict
/// as the comparison: `expect(total > 0).toBe(true)` checks what `toBeGreaterThan(0)` does.
/// Strict equality (`===`, `==`) inside stays an exact check.
fn predicate(subject: Option<Node>, src: &str) -> Option<(String, u8, bool)> {
    let s = unparen(subject?);
    if s.kind() == "call_expression" {
        let f = s.child_by_field_name("function").map(|f| nospace(text(f, src))).unwrap_or_default();
        if matches!(f.as_str(), "isNaN" | "Number.isNaN" | "Array.isArray") {
            return Some(("nan".to_string(), 3, false));
        }
        return None;
    }
    let op = text(s.child_by_field_name("operator")?, src);
    match s.kind() {
        "binary_expression" if matches!(op, ">" | "<" | ">=" | "<=" | "!=" | "!==" | "===" | "==" | "instanceof") => {
            Some(("compare".to_string(), 2, false))
        }
        "unary_expression" if op == "!" => Some(("truthy".to_string(), 1, false)),
        _ => None,
    }
}

/// One callee for `cond ? describe.skip : describe`: the branch that runs, with
/// a conditional skip when the other branch skips and a focus when it focuses.
fn either<'t>(x: Flat<'t>, y: Flat<'t>) -> Flat<'t> {
    let skips = |f: &Flat| f.0.starts_with('x') || f.1.iter().any(|m| m == "skip");
    let focus = |f: &Flat| f.0.starts_with('f') || f.1.iter().any(|m| m == "only");
    let (mut run, other) = if skips(&x) { (y, x) } else { (x, y) };
    if skips(&other) && !skips(&run) {
        run.1.push("skipIf".to_string());
    }
    if focus(&other) && !focus(&run) {
        run.1.push("only".to_string());
    }
    run.2 = run.2.or(other.2);
    run
}

fn nospace(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect()
}

fn is_fn(n: Node) -> bool {
    matches!(n.kind(), "arrow_function" | "function_expression" | "function" | "generator_function")
}

fn is_literal(n: Node, src: &str) -> bool {
    match n.kind() {
        "number" | "string" | "true" | "false" | "null" | "regex" => true,
        "template_string" => !named_children(n).iter().any(|c| c.kind() == "template_substitution"),
        "identifier" => text(n, src) == "undefined",
        "unary_expression" => n.child_by_field_name("argument").is_some_and(|a| is_literal(a, src)),
        "parenthesized_expression" => named_children(n).first().is_some_and(|c| is_literal(*c, src)),
        "array" => named_children(n).iter().all(|c| c.kind() == "comment" || is_literal(*c, src)),
        "object" => named_children(n).iter().all(|c| match c.kind() {
            "pair" => c.child_by_field_name("value").is_some_and(|v| is_literal(v, src)),
            "comment" => true,
            _ => false,
        }),
        _ => false,
    }
}

fn literal_truthy(n: Node, src: &str) -> bool {
    match n.kind() {
        "false" | "null" => false,
        "identifier" => text(n, src) != "undefined",
        "number" => text(n, src).parse::<f64>().map(|v| v != 0.0).unwrap_or(true),
        "string" | "template_string" => text(n, src).len() > 2,
        _ => true,
    }
}

fn contains_kind(node: Node, kinds: &[&str]) -> bool {
    let mut stack = vec![node];
    while let Some(n) = stack.pop() {
        if kinds.contains(&n.kind()) {
            return true;
        }
        let mut c = n.walk();
        for ch in n.children(&mut c) {
            stack.push(ch);
        }
    }
    false
}

/// Does this code fail the test by itself: `throw`, or a call of Jest's `fail()`,
/// Vitest's `expect.fail()` and `expect.unreachable()`, or `assert.fail()`? Such calls in
/// nested functions do not count.
fn fails_test(node: Node, src: &str) -> bool {
    if contains_kind(node, &["throw_statement"]) {
        return true;
    }
    let mut stack = vec![node];
    while let Some(n) = stack.pop() {
        match n.kind() {
            "call_expression"
                if n
                    .child_by_field_name("function")
                    .is_some_and(|f| matches!(nospace(text(f, src)).as_str(), "fail" | "expect.fail" | "expect.unreachable" | "assert.fail")) =>
            {
                return true;
            }
            _ if n.id() != node.id() && (is_fn(n) || matches!(n.kind(), "function_declaration" | "method_definition" | "class_declaration")) => continue,
            _ => {}
        }
        stack.extend(named_children(n));
    }
    false
}

fn args_of(call: Node) -> Vec<Node> {
    call.child_by_field_name("arguments")
        .map(|a| named_children(a).into_iter().filter(|c| c.kind() != "comment").collect())
        .unwrap_or_default()
}

fn fn_params(f: Node, src: &str) -> Vec<String> {
    let mut names = Vec::new();
    if let Some(p) = f.child_by_field_name("parameter") {
        names.push(text(p, src).to_string());
        return names;
    }
    let Some(params) = f.child_by_field_name("parameters") else {
        return names;
    };
    for p in named_children(params) {
        collect_binding_names(p, src, &mut names);
    }
    names
}

fn collect_binding_names(p: Node, src: &str, out: &mut Vec<String>) {
    let mut nodes = Vec::new();
    binding_nodes(p, &mut nodes);
    out.extend(nodes.into_iter().map(|n| text(n, src).to_string()));
}

/// The names a binding pattern binds: `x`, `[a, b]`, `{ a, b: c }`, `...rest`, `a = 1`.
fn binding_nodes<'t>(p: Node<'t>, out: &mut Vec<Node<'t>>) {
    match p.kind() {
        "identifier" | "shorthand_property_identifier_pattern" => out.push(p),
        "required_parameter" | "optional_parameter" => {
            if let Some(pat) = p.child_by_field_name("pattern") {
                binding_nodes(pat, out);
            }
        }
        "assignment_pattern" | "object_assignment_pattern" => {
            if let Some(l) = p.child_by_field_name("left") {
                binding_nodes(l, out);
            }
        }
        "pair_pattern" => {
            if let Some(v) = p.child_by_field_name("value") {
                binding_nodes(v, out);
            }
        }
        "object_pattern" | "array_pattern" | "rest_pattern" => {
            for c in named_children(p) {
                binding_nodes(c, out);
            }
        }
        _ => {}
    }
}

fn string_value(n: Node, src: &str, lang: Lang) -> String {
    match n.kind() {
        "string" | "template_string" => {
            let t = lang::tokens(n, src, lang).concat();
            t.get(2..).unwrap_or("").to_string()
        }
        _ => snippet(n, src),
    }
}

impl<'a, 't> Js<'a, 't> {
    fn toks(&self, n: Node) -> Vec<String> {
        lang::tokens(n, self.src, self.lang)
    }

    fn toks_list(&self, nodes: &[Node]) -> Vec<String> {
        let mut out = Vec::new();
        for (i, n) in nodes.iter().enumerate() {
            if i > 0 {
                out.push(",".to_string());
            }
            out.extend(self.toks(*n));
        }
        out
    }

    /// Comments, imports, helper functions and constants anywhere in the file.
    fn scan(&mut self, root: Node<'t>, out: &mut FileTests) {
        let src = self.src;
        let mut stack = vec![root];
        while let Some(n) = stack.pop() {
            match n.kind() {
                "comment" => {
                    out.comments.push(text(n, src).to_string());
                    continue;
                }
                "import_statement" | "export_statement" => {
                    if let Some(s) = n.child_by_field_name("source") {
                        let spec = string_value(s, src, self.lang);
                        if n.kind() == "import_statement" {
                            out.import_names.push((spec.clone(), import_bindings(n, src)));
                        }
                        out.imports.push(spec);
                    } else if let Some(r) = named_children(n).into_iter().find(|c| c.kind() == "import_require_clause")
                        && let Some(s) = r.child_by_field_name("source") {
                            // TypeScript `import x = require('./x')`.
                            let spec = string_value(s, src, self.lang);
                            let names = named_children(r)
                                .into_iter()
                                .filter(|c| c.kind() == "identifier")
                                .map(|c| text(c, src).to_string())
                                .collect();
                            out.import_names.push((spec.clone(), names));
                            out.imports.push(spec);
                        }
                }
                "call_expression" => {
                    let f = n.child_by_field_name("function").map(|f| text(f, src)).unwrap_or("");
                    if (f == "require" || f == "import" || f.ends_with(".mock"))
                        && let Some(a) = args_of(n).first()
                            && a.kind() == "string" {
                                let spec = string_value(*a, src, self.lang);
                                // `jest.mock('./x')` binds no name and comes with an import of its own.
                                if !f.ends_with(".mock") {
                                    out.import_names.push((spec.clone(), required_names(n, src, &self.parents)));
                                }
                                out.imports.push(spec);
                            }
                }
                "function_declaration" => {
                    if let (Some(name), Some(body)) = (n.child_by_field_name("name"), n.child_by_field_name("body")) {
                        self.helpers.insert(text(name, src).to_string(), (fn_params(n, src), body));
                    }
                }
                "variable_declarator" => {
                    if let (Some(name), Some(value)) = (n.child_by_field_name("name"), n.child_by_field_name("value")) {
                        let nm = text(name, src).to_string();
                        if is_fn(value) {
                            if let Some(body) = value.child_by_field_name("body") {
                                self.helpers.insert(nm, (fn_params(value, src), body));
                            }
                        } else {
                            self.consts.entry(nm).or_insert(value);
                        }
                    }
                }
                _ => {}
            }
            let mut c = n.walk();
            for ch in n.children(&mut c) {
                stack.push(ch);
            }
        }
    }

    fn flatten(&self, f: Node<'t>) -> Option<Flat<'t>> {
        self.flatten_at(f, 0)
    }

    /// `hops` counts aliases followed, so `const a = b; const b = a;` cannot loop.
    fn flatten_at(&self, f: Node<'t>, hops: u8) -> Option<Flat<'t>> {
        match f.kind() {
            "identifier" => {
                let name = text(f, self.src);
                let base = TEST_BASES.contains(&name) || GROUP_BASES.contains(&name);
                if !base && hops < 4
                    && let Some(v) = self.consts.get(name) {
                        // An alias such as `const maybe = process.env.CI ? describe.skip : describe`.
                        return self.flatten_at(*v, hops + 1);
                    }
                Some((name.to_string(), Vec::new(), None))
            }
            "parenthesized_expression" => {
                let inner = named_children(f).into_iter().find(|c| c.kind() != "comment")?;
                self.flatten_at(inner, hops)
            }
            "ternary_expression" => {
                let x = self.flatten_at(f.child_by_field_name("consequence")?, hops)?;
                let y = self.flatten_at(f.child_by_field_name("alternative")?, hops)?;
                Some(either(x, y))
            }
            "member_expression" => {
                let (b, mut m, t) = self.flatten_at(f.child_by_field_name("object")?, hops)?;
                m.push(text(f.child_by_field_name("property")?, self.src).to_string());
                Some((b, m, t))
            }
            "call_expression" => {
                let (b, m, mut t) = self.flatten_at(f.child_by_field_name("function")?, hops)?;
                let last = m.last().map(String::as_str).unwrap_or("");
                if last == "each" || last == "for" {
                    let a = f.child_by_field_name("arguments")?;
                    t = if a.kind() == "template_string" { Some(a) } else { args_of(f).first().copied() };
                }
                Some((b, m, t))
            }
            _ => None,
        }
    }

    fn test_call(&self, call: Node<'t>) -> Option<Call<'t>> {
        let args = call.child_by_field_name("arguments")?;
        if args.kind() != "arguments" {
            return None;
        }
        let (base, mods, table) = self.flatten(call.child_by_field_name("function")?)?;
        if !TEST_BASES.contains(&base.as_str()) && !GROUP_BASES.contains(&base.as_str()) {
            return None;
        }
        let known = ["skip", "only", "todo", "each", "concurrent", "sequential", "skipIf", "runIf", "fails", "failing", "for", "shuffle", "extend"];
        if mods.iter().any(|m| !known.contains(&m.as_str())) {
            return None;
        }
        let first = args_of(call).into_iter().next()?;
        if is_fn(first) {
            return None;
        }
        Some(Call { base, mods, table })
    }

    fn param(&self, table: Option<Node<'t>>, params: &[String]) -> Option<Param> {
        let table = self.table_value(table?);
        let table = if table.kind() == "identifier" {
            self.scoped_value(table)
                .or_else(|| self.consts.get(text(table, self.src)).copied())
                .map(|v| self.table_value(v))
                .unwrap_or(table)
        } else {
            table
        };
        let (names, rows, row_src) = match self.template_rows(table) {
            Some((names, rows, src)) => (names, Some(rows), src),
            None => match self.rows(table, params.len()) {
                Some((rows, src)) => (params.to_vec(), Some(rows), src),
                None => (params.to_vec(), None, Vec::new()),
            },
        };
        Some(Param { names, rows, row_skipped: Vec::new(), row_src, table: self.toks(table), axes: Vec::new() })
    }

    /// A loop over a literal table is a parameter table, as in Python: the one loop of the test
    /// that holds a check, `for (const [a, b] of cases)` or `cases.forEach(([a, b]) => ...)`,
    /// over an array written there or under a name that is never changed.
    ///
    /// A loop in a nested function is not read: it may run after the test, or never. Rows that
    /// a `break` or a `return` always stops are not run: only the first row is. A check that a
    /// conditional `break`, `continue` or `return` can skip is marked as such (`Guard::Skip`).
    fn loop_param(&self, body: Node<'t>, assertions: &mut [Assertion]) -> Option<Param> {
        let mut found = None;
        let mut stack = vec![body];
        while let Some(n) = stack.pop() {
            if n != body && nested_fn(n) {
                continue;
            }
            stack.extend(named_children(n));
            let Some(each) = self.each_of(n) else { continue };
            let lines = n.start_position().row + 1..=n.end_position().row + 1;
            if assertions.iter().any(|a| a.level >= 1 && lines.contains(&a.line)) && found.replace((n, each)).is_some() {
                return None;
            }
        }
        let (lp, (table, names)) = found?;
        let mut value = self.table_value(unparen(table));
        if value.kind() == "identifier" {
            let changed = self.changed.get_or_init(|| self.changed_names(value));
            if changed.contains(text(value, self.src)) {
                return None;
            }
            value = self.table_value(self.scoped_value(value)?);
        }
        if value.kind() != "array" {
            return None;
        }
        let pass = self.pass_of(lp)?;
        if self.rebinds(pass, &names) {
            return None;
        }
        let mut param = self.param(Some(table), &names)?;
        let lines = lp.start_position().row + 1..=lp.end_position().row + 1;
        for (exit, stops, always) in self.exits(lp, pass) {
            let at = line(exit);
            if stops && always {
                // Only the first row runs; `row_src` keeps every row written (see
                // `analyze::stops_after_first_row`).
                if let Some(rows) = param.rows.as_mut() {
                    rows.truncate(1);
                }
                param.row_skipped.truncate(1);
            } else if !always {
                let skipped = assertions.iter_mut().filter(|a| a.guard.is_none() && lines.contains(&a.line) && (stops || a.line > at));
                for a in skipped {
                    a.guard = Some((crate::suite::Guard::Skip, at));
                }
            }
        }
        Some(param)
    }

    /// The code one pass of a loop runs: the body of `for (... of ...)`, or of the
    /// `forEach` callback.
    fn pass_of(&self, lp: Node<'t>) -> Option<Node<'t>> {
        if lp.kind() == "for_in_statement" {
            return lp.child_by_field_name("body");
        }
        args_of(lp).first().and_then(|cb| cb.child_by_field_name("body"))
    }

    /// Does the loop's pass assign to or declare again one of the loop's names
    /// (`want = total(items)`)? A check on that name then no longer checks the row's value.
    fn rebinds(&self, pass: Node<'t>, names: &[String]) -> bool {
        let mut stack = vec![pass];
        while let Some(n) = stack.pop() {
            let target = match n.kind() {
                "assignment_expression" | "augmented_assignment_expression" => n.child_by_field_name("left"),
                "update_expression" => n.child_by_field_name("argument"),
                "variable_declarator" => n.child_by_field_name("name"),
                _ => None,
            };
            let mut bound = Vec::new();
            if let Some(t) = target {
                collect_binding_names(t, self.src, &mut bound);
            }
            if bound.iter().any(|b| names.contains(b)) {
                return true;
            }
            stack.extend(named_children(n));
        }
        false
    }

    /// The statements that end a pass of the loop `lp` early, outside nested functions:
    /// `break` and `continue` aimed at it, and `return` (in a `for ... of` it ends the test,
    /// in a `forEach` callback the pass). For each: whether it ends the whole loop (`break`, a
    /// `for ... of` `return`), and whether every pass reaches it (not under an `if`, a
    /// `switch`, a `catch` or an inner loop).
    fn exits(&self, lp: Node<'t>, pass: Node<'t>) -> Vec<(Node<'t>, bool, bool)> {
        let each = lp.kind() == "call_expression";
        let own = self.parents.of(lp).filter(|p| p.kind() == "labeled_statement").and_then(|p| p.child_by_field_name("label"));
        let own = own.map(|l| text(l, self.src));
        let mut out = Vec::new();
        // (node, under a condition, inside an inner loop, inside a `switch`)
        let mut stack = vec![(pass, false, false, false)];
        while let Some((n, cond, in_loop, in_switch)) = stack.pop() {
            match n.kind() {
                "break_statement" | "continue_statement" => {
                    let brk = n.kind() == "break_statement";
                    // Whether the jump ends the loop, if it leaves this pass at all. A label on a
                    // statement inside the pass names that statement; a label outside it other
                    // than the loop's own leaves the loop.
                    let stops = match n.child_by_field_name("label").map(|l| text(l, self.src)) {
                        Some(l) if self.labels_inside(n, pass, l) => None,
                        Some(l) => Some(brk || Some(l) != own),
                        None => (!in_loop && !(brk && in_switch)).then_some(brk),
                    };
                    // `break` or `continue` cannot reach past a `forEach` callback.
                    if let Some(stops) = stops.filter(|_| !each) {
                        out.push((n, stops, !cond));
                    }
                    continue;
                }
                "return_statement" => {
                    out.push((n, !each, !cond));
                    continue;
                }
                _ if n != pass && nested_fn(n) => continue,
                _ => {}
            }
            let looping = matches!(n.kind(), "for_statement" | "for_in_statement" | "while_statement" | "do_statement");
            let (f, t) = match n.kind() {
                "if_statement" => n.child_by_field_name("condition").map(|c| const_bool(c, self.src)).unwrap_or((false, false)),
                _ => (false, false),
            };
            for ch in named_children(n) {
                let field = |name: &str| n.child_by_field_name(name) == Some(ch);
                let branch = match n.kind() {
                    "if_statement" => (field("consequence") && !t) || (field("alternative") && !f),
                    "switch_statement" => true,
                    "try_statement" => field("handler"),
                    _ => looping && field("body"),
                };
                stack.push((ch, cond || branch, in_loop || looping, in_switch || n.kind() == "switch_statement"));
            }
        }
        out
    }

    /// Is the label `name` that the jump `at` names on a statement between it and `pass`?
    fn labels_inside(&self, at: Node<'t>, pass: Node<'t>, name: &str) -> bool {
        let mut cur = self.parents.of(at);
        while let Some(p) = cur.filter(|p| *p != pass) {
            if p.kind() == "labeled_statement" && p.child_by_field_name("label").is_some_and(|l| text(l, self.src) == name) {
                return true;
            }
            cur = self.parents.of(p);
        }
        false
    }

    /// The iterable and the bound names of `for (const x of it)` or `it.forEach((x) => ...)`.
    fn each_of(&self, n: Node<'t>) -> Option<(Node<'t>, Vec<String>)> {
        match n.kind() {
            "for_in_statement" => {
                n.child_by_field_name("operator").filter(|o| text(*o, self.src) == "of")?;
                let mut names = Vec::new();
                collect_binding_names(n.child_by_field_name("left")?, self.src, &mut names);
                Some((n.child_by_field_name("right")?, names))
            }
            "call_expression" => {
                let f = n.child_by_field_name("function").filter(|f| f.kind() == "member_expression")?;
                f.child_by_field_name("property").filter(|p| text(*p, self.src) == "forEach")?;
                let cb = args_of(n).first().copied().filter(|cb| is_fn(*cb))?;
                Some((f.child_by_field_name("object")?, fn_params(cb, self.src)))
            }
            _ => None,
        }
    }

    /// The names of the file whose value some code changes or may change: a method that changes
    /// it in place, an element or `length` assignment or `delete`, a second assignment, another
    /// name bound to the same array (`const alias = cases`), or the array handed to code that
    /// can change it (`Object.assign(cases, ...)`, `pop.call(cases)`, a function of this file).
    /// `within` is any node of the file.
    fn changed_names(&self, within: Node<'t>) -> HashSet<&'a str> {
        const MUTATORS: &[&str] = &["push", "pop", "shift", "unshift", "splice", "sort", "reverse", "fill", "copyWithin"];
        const CHANGERS: &[&str] = &["Object.assign", "Object.defineProperty", "Object.defineProperties", "Object.setPrototypeOf"];
        // `n` is written to by `p`, its parent.
        let assigned = |n: Node, p: Node| {
            matches!(p.kind(), "assignment_expression" | "augmented_assignment_expression") && p.child_by_field_name("left") == Some(n)
        };
        let aliased = |n: Node, p: Node| match p.kind() {
            "variable_declarator" => p.child_by_field_name("value") == Some(n),
            "assignment_expression" => p.child_by_field_name("right") == Some(n),
            _ => false,
        };
        let changes = |n: Node<'t>, p: Node<'t>| {
            if assigned(n, p) || aliased(n, p) {
                return true;
            }
            if p.child_by_field_name("object") != Some(n) {
                return false;
            }
            let Some(up) = self.parents.of(p) else { return false };
            let method = p.kind() == "member_expression"
                && p.child_by_field_name("property").is_some_and(|x| MUTATORS.contains(&text(x, self.src)))
                && up.kind() == "call_expression"
                && up.child_by_field_name("function") == Some(p);
            let deleted = up.kind() == "unary_expression" && up.child_by_field_name("operator").is_some_and(|o| text(o, self.src) == "delete");
            method || deleted || assigned(p, up)
        };
        // The callee of the call whose argument list is `args`.
        let callee = |args: Node<'t>| {
            if args.kind() != "arguments" {
                return None;
            }
            self.parents.of(args).filter(|c| c.kind() == "call_expression")?.child_by_field_name("function")
        };
        let mut root = within;
        while let Some(p) = self.parents.of(root) {
            root = p;
        }
        let mut names = HashSet::new();
        let mut fns = HashSet::new();
        let mut passed = Vec::new();
        let mut stack = vec![root];
        while let Some(n) = stack.pop() {
            let parent = if n.kind() == "identifier" { self.parents.of(n) } else { None };
            match n.kind() {
                "identifier" if parent.is_some_and(|p| changes(n, p)) => {
                    names.insert(text(n, self.src));
                }
                "identifier" => {
                    if let Some(f) = parent.and_then(callee) {
                        let f_text = nospace(text(f, self.src));
                        let on_call = f.kind() == "member_expression"
                            && f.child_by_field_name("property").is_some_and(|p| matches!(text(p, self.src), "call" | "apply"));
                        if on_call || CHANGERS.contains(&f_text.as_str()) || f_text.starts_with("Reflect.") {
                            names.insert(text(n, self.src));
                        } else if f.kind() == "identifier" {
                            passed.push((text(f, self.src), text(n, self.src)));
                        }
                    }
                }
                "function_declaration" | "generator_function_declaration" => {
                    fns.extend(n.child_by_field_name("name").map(|x| text(x, self.src)));
                }
                "variable_declarator" if n.child_by_field_name("value").is_some_and(is_fn) => {
                    fns.extend(n.child_by_field_name("name").map(|x| text(x, self.src)));
                }
                _ => {}
            }
            stack.extend(named_children(n));
        }
        names.extend(passed.into_iter().filter(|(f, _)| fns.contains(f)).map(|(_, n)| n));
        names
    }

    /// The table inside wrappers that leave its rows as written:
    /// `[...] as const`, `[...] satisfies T`, `(...)`, `x!`, `Object.freeze([...])`.
    fn table_value(&self, mut n: Node<'t>) -> Node<'t> {
        loop {
            let inner = match n.kind() {
                "as_expression" | "satisfies_expression" | "parenthesized_expression" | "non_null_expression" => {
                    named_children(n).into_iter().find(|c| c.kind() != "comment")
                }
                "call_expression"
                    if n.child_by_field_name("function").is_some_and(|f| nospace(text(f, self.src)) == "Object.freeze") =>
                {
                    match args_of(n).as_slice() {
                        [one] => Some(*one),
                        _ => None,
                    }
                }
                _ => None,
            };
            match inner {
                Some(i) => n = i,
                None => return n,
            }
        }
    }

    /// The value of the variable `ident` names, declared in the nearest enclosing
    /// block: two `describe` blocks may each declare their own `const cases`.
    /// `None` when the nearest declaration of the name gives no such value: a function's
    /// parameter, a `for` loop's variable, a destructured or function-valued variable.
    fn scoped_value(&self, ident: Node<'t>) -> Option<Node<'t>> {
        let name = text(ident, self.src);
        let mut blocks = self.blocks.borrow_mut();
        let mut cur = self.parents.of(ident);
        while let Some(p) = cur {
            if matches!(p.kind(), "statement_block" | "program")
                && let Some(v) = blocks.entry(p.id()).or_insert_with(|| self.declared(p)).get(name)
            {
                return *v;
            }
            let mut bound = Vec::new();
            if p.kind() == "for_in_statement"
                && let Some(left) = p.child_by_field_name("left")
            {
                collect_binding_names(left, self.src, &mut bound);
            } else if is_fn(p) || matches!(p.kind(), "function_declaration" | "generator_function_declaration" | "method_definition") {
                bound = fn_params(p, self.src);
            }
            if bound.iter().any(|b| b == name) {
                return None;
            }
            cur = self.parents.of(p);
        }
        None
    }

    /// The variables a block declares: the value of each declared with a value that is not a
    /// function, and `None` for the other names it declares (destructured, function-valued,
    /// without a value, functions and classes). The first declaration of each name wins.
    fn declared(&self, block: Node<'t>) -> HashMap<&'a str, Option<Node<'t>>> {
        let mut values = HashMap::new();
        for st in named_children(block) {
            let decl = if st.kind() == "export_statement" { st.child_by_field_name("declaration") } else { Some(st) };
            let Some(decl) = decl else { continue };
            if matches!(decl.kind(), "function_declaration" | "generator_function_declaration" | "class_declaration")
                && let Some(n) = decl.child_by_field_name("name")
            {
                values.entry(text(n, self.src)).or_insert(None);
            }
            if !matches!(decl.kind(), "lexical_declaration" | "variable_declaration") {
                continue;
            }
            for d in named_children(decl).into_iter().filter(|d| d.kind() == "variable_declarator") {
                let Some(n) = d.child_by_field_name("name") else { continue };
                let v = d.child_by_field_name("value").filter(|v| !is_fn(*v));
                if n.kind() == "identifier" {
                    values.entry(text(n, self.src)).or_insert(v);
                    continue;
                }
                let mut bound = Vec::new();
                binding_nodes(n, &mut bound);
                for b in bound {
                    values.entry(text(b, self.src)).or_insert(None);
                }
            }
        }
        values
    }

    /// The line and one-line text of the source lines from `start` to `end` (bytes).
    fn line_src(&self, start: usize, end: usize, line: usize) -> (usize, String) {
        let from = self.src[..start].rfind('\n').map_or(0, |i| i + 1);
        let to = self.src[end..].find('\n').map_or(self.src.len(), |i| end + i);
        (line, lang::snippet_str(&self.src[from..to]))
    }

    /// A tagged-template table:
    ///
    /// ```text
    /// a    | b    | expected
    /// ${1} | ${2} | ${3}
    /// ```
    ///
    /// The header names the columns and the substitutions fill them row by row.
    /// `None` when the template does not have that shape.
    fn template_rows(&self, table: Node) -> Option<(Vec<String>, Vec<Row>, RowSrc)> {
        if table.kind() != "template_string" {
            return None;
        }
        let subs: Vec<Node> = named_children(table).into_iter().filter(|c| c.kind() == "template_substitution").collect();
        let header = self.src.get(table.start_byte() + 1..subs.first()?.start_byte())?;
        let names: Vec<String> = header.split('|').map(|s| s.trim().to_string()).collect();
        if names.iter().any(|n| n.is_empty() || n.contains(char::is_whitespace)) || !subs.len().is_multiple_of(names.len()) {
            return None;
        }
        let values: Vec<Vec<String>> = subs
            .iter()
            .map(|s| named_children(*s).into_iter().find(|c| c.kind() != "comment").map(|v| self.toks(v)).unwrap_or_default())
            .collect();
        let rows = values
            .chunks(names.len())
            .map(|row| Row::Keyed(names.iter().cloned().zip(row.iter().cloned()).collect()))
            .collect();
        let src = subs
            .chunks(names.len())
            .map(|row| {
                let (first, last) = (row[0], row[row.len() - 1]);
                self.line_src(first.start_byte(), last.end_byte(), line(first))
            })
            .collect();
        Some((names, rows, src))
    }

    fn rows(&self, table: Node, n_names: usize) -> Option<(Vec<Row>, RowSrc)> {
        if table.kind() != "array" {
            return None;
        }
        let mut rows = Vec::new();
        let mut src = Vec::new();
        for el in named_children(table) {
            if el.kind() != "comment" {
                src.push((line(el), snippet(el, self.src)));
            }
            match el.kind() {
                "comment" => {}
                "array" if n_names != 1 => rows.push(Row::Positional(
                    named_children(el).into_iter().filter(|c| c.kind() != "comment").map(|c| self.toks(c)).collect(),
                )),
                "object" => {
                    let mut pairs = Vec::new();
                    for p in named_children(el) {
                        match p.kind() {
                            "pair" => {
                                if let (Some(k), Some(v)) = (p.child_by_field_name("key"), p.child_by_field_name("value")) {
                                    pairs.push((string_value(k, self.src, self.lang), self.toks(v)));
                                }
                            }
                            "shorthand_property_identifier" => {
                                let k = text(p, self.src).to_string();
                                pairs.push((k.clone(), vec![k]));
                            }
                            _ => {}
                        }
                    }
                    rows.push(Row::Keyed(pairs));
                }
                _ => rows.push(Row::Positional(vec![self.toks(el)])),
            }
        }
        Some((rows, src))
    }

    /// Find tests and groups. Code that never runs (`if (false) { ... }`, a
    /// function nothing calls) registers nothing, so its tests count as skipped.
    fn visit(&self, node: Node<'t>, g: &Group, out: &mut FileTests) {
        let never = || Group { skip: g.skip.clone().or_else(|| Some(NEVER_RUNS.to_string())), ..g.clone() };
        match node.kind() {
            "call_expression" => {
                if let Some(c) = self.test_call(node) {
                    self.handle(node, c, g, out);
                    return;
                }
            }
            "if_statement" => {
                let (f, t) = node.child_by_field_name("condition").map(|c| const_bool(c, self.src)).unwrap_or((false, false));
                if f || t {
                    let dead = never();
                    let (cons, alt) = (node.child_by_field_name("consequence"), node.child_by_field_name("alternative"));
                    for ch in lang::children(node) {
                        let off = (f && Some(ch) == cons) || (t && Some(ch) == alt);
                        self.visit(ch, if off { &dead } else { g }, out);
                    }
                    return;
                }
            }
            "function_declaration" | "variable_declarator" if self.never_called(node) => {
                let dead = never();
                for ch in lang::children(node) {
                    self.visit(ch, &dead, out);
                }
                return;
            }
            _ => {}
        }
        for ch in lang::children(node) {
            self.visit(ch, g, out);
        }
    }

    /// A named function (declaration or function-valued variable) that nothing in
    /// the file calls or passes on, and that is not exported for other files.
    fn never_called(&self, node: Node) -> bool {
        let value_is_fn = node.kind() == "function_declaration" || node.child_by_field_name("value").is_some_and(is_fn);
        let Some(name) = node.child_by_field_name("name").filter(|n| n.kind() == "identifier") else {
            return false;
        };
        let exported = std::iter::successors(self.parents.of(node), |p| self.parents.of(*p)).take(2).any(|p| p.kind() == "export_statement");
        value_is_fn && !exported && self.refs.get(text(name, self.src)).copied().unwrap_or(0) == 0
    }

    /// The function passed to `test(...)` / `describe(...)`: the last function
    /// literal or, for a test, a function of this file passed by name (`test('x', run)`).
    fn callback(&self, args: &[Node<'t>], by_name: bool) -> Option<Node<'t>> {
        args.iter().skip(1).rev().copied().find_map(|a| {
            if is_fn(a) {
                return Some(a);
            }
            if by_name && a.kind() == "identifier" {
                return self.helpers.get(text(a, self.src)).and_then(|(_, body)| self.parents.of(*body));
            }
            None
        })
    }

    /// The call that skips a test through its context: `ctx.skip()`, or a bare
    /// `skip()` when the context is destructured (`({ skip }) => ...`).
    fn ctx_skip(&self, f: Node, body: Node) -> Option<String> {
        let p = first_param(f)?;
        match p.kind() {
            // A skip under a condition is conditional: the test still runs somewhere.
            "identifier" => {
                let callee = format!("{}.skip", text(p, self.src));
                let conditional = frameworks::skip_call(body, self.src, &|c| c == callee)?;
                Some(frameworks::skip_text(&format!("{callee}()"), conditional))
            }
            "object_pattern" => {
                let local = named_children(p).into_iter().find_map(|c| skip_binding(c, self.src))?;
                let conditional = frameworks::skip_call(body, self.src, &|c| c == local)?;
                Some(frameworks::skip_text(&format!("{local}()"), conditional))
            }
            _ => None,
        }
    }

    fn handle(&self, node: Node<'t>, c: Call<'t>, g: &Group, out: &mut FileTests) {
        let src = self.src;
        let args = args_of(node);
        let name = string_value(args[0], src, self.lang);
        let is_group = GROUP_BASES.contains(&c.base.as_str());
        let func = self.callback(&args, !is_group);
        let params = func.map(|f| fn_params(f, src)).unwrap_or_default();
        let has = |m: &str| c.mods.iter().any(|x| x == m);
        let own_skip = if c.base.starts_with('x') || has("skip") {
            Some(snippet_head(node, src))
        } else if has("skipIf") || has("runIf") {
            Some(format!("{} (conditional)", snippet_head(node, src)))
        } else if has("fails") || has("failing") {
            Some(format!("{} (expects failure)", snippet_head(node, src)))
        } else {
            None
        };
        let own_skip = own_skip.or_else(|| frameworks::option_skip(self, &args, out));
        let focus = c.base.starts_with('f') || has("only") || frameworks::option_only(self, &args, out);
        let mut names = g.names.clone();
        names.push(name.clone());
        let full = names.join(" > ");
        if focus {
            out.focus.push(FocusMark { full: full.clone(), line: line(node), text: snippet_head(node, src) });
        }
        let param = if has("each") || has("for") { self.param(c.table, &params) } else { None };
        if is_group {
            let inner = Group {
                names,
                skip: g.skip.clone().or(own_skip).or_else(|| frameworks::hook_skip(self, func?.child_by_field_name("body")?)),
                param: param.or_else(|| g.param.clone()),
            };
            if let Some(f) = func
                && let Some(body) = f.child_by_field_name("body") {
                    self.visit(body, &inner, out);
                }
            return;
        }
        let todo = has("todo") || frameworks::todo(self, &args, out);
        let body = func.and_then(|f| f.child_by_field_name("body"));
        let mut assertions = Vec::new();
        let mut early_return = None;
        let mut ctx_skip = None;
        if let (Some(f), Some(b)) = (func, body) {
            let w = Walker { js: self, test_body: b, params: &params };
            w.walk(b, Ctx::default(), &mut assertions);
            let binds = plain_binds(b, src, |n| self.toks(n));
            const NAMES: &[&str] = &["identifier", "shorthand_property_identifier", "shorthand_property_identifier_pattern"];
            crate::suite::flag_constant_subjects(&mut assertions, &binds, &|name| crate::suite::name_lines(b, src, name, NAMES));
            early_return = w.early_return(b);
            ctx_skip = self.ctx_skip(f, b).or_else(|| frameworks::runtime_skip(self, f, b));
        }
        let guarded = body.is_some_and(|b| crate::suite::first_check_is_guarded(b, &assertions.iter().filter(|a| a.level > 0).map(|a| a.line).collect::<Vec<_>>()));
        let param = param.or_else(|| g.param.clone()).or_else(|| self.loop_param(body?, &mut assertions));
        out.tests.push(TestCase {
            file: self.path.to_string(),
            groups: g.names.clone(),
            name,
            full,
            line: line(node),
            header: lang::first_line(node, src),
            body: body.map(|b| self.toks(b)).unwrap_or_default(),
            assertions,
            skip: g.skip.clone().or(own_skip).or(ctx_skip),
            todo,
            param,
            param_skips: 0,
            early_return,
            locals: body.map(|b| self.locals(b)).unwrap_or_default(),
            guarded,
            skip_if: None,
            removed_if: None,
        });
    }

    /// `const name = value` declarations in a test body, outside nested functions.
    fn locals(&self, body: Node) -> Vec<(String, Vec<String>)> {
        let mut out: Vec<(String, Vec<String>)> = Vec::new();
        let mut stack = vec![body];
        while let Some(n) = stack.pop() {
            if n.kind() == "variable_declarator"
                && let (Some(name), Some(value)) = (n.child_by_field_name("name"), n.child_by_field_name("value"))
                    && name.kind() == "identifier" && !is_fn(value) {
                        let k = text(name, self.src).to_string();
                        if !out.iter().any(|(x, _)| *x == k) {
                            out.push((k, self.toks(value)));
                        }
                    }
            if is_fn(n) && n != body {
                continue;
            }
            let mut c = n.walk();
            let kids: Vec<Node> = n.children(&mut c).collect();
            for ch in kids.into_iter().rev() {
                stack.push(ch);
            }
        }
        out
    }

    fn mk(&self, family: &str, level: u8, subject: Option<Node>, expected: &[Node], symmetric: bool, at: Node) -> Assertion {
        let src = self.src;
        let (mut s, mut e) = (subject, expected.to_vec());
        if symmetric && e.len() == 1
            && let Some(sn) = s
                && is_literal(sn, src) && !is_literal(e[0], src) {
                    let other = e[0];
                    e[0] = sn;
                    s = Some(other);
                }
        let mut a = Assertion {
            family: family.to_string(),
            level,
            subject: s.map(|n| self.toks(n)).unwrap_or_default(),
            expected: self.toks_list(&e),
            symmetric,
            note: None,
            text: snippet(at, src),
            line: line(at),
            loose_subject: false,
            guard: None,
        };
        if let Some(sn) = s {
            let lit = is_literal(sn, src);
            let exp_lit = e.iter().all(|x| is_literal(*x, src));
            if lit && exp_lit && level > 0 {
                let both_same = !a.expected.is_empty() && a.subject == a.expected;
                let truthy_kind = matches!(family, "truthy" | "defined" | "not_null" | "not_undefined");
                // Two different constants always fail, as strongly as fail(): the level stays.
                if (family == "eq" && (both_same || e.is_empty())) || (truthy_kind && literal_truthy(sn, src)) {
                    a.level = 0;
                    a.note = Some("checks a constant".into());
                }
            } else if (family == "eq" || family == "not_eq") && !a.subject.is_empty() && a.subject == a.expected {
                a.level = 0;
                a.note = Some("compares a value with itself".into());
            }
            if family == "eq" && a.level > 2 {
                let st = &a.subject;
                let reduced = st.ends_with(&[".".to_string(), "length".to_string()])
                    || st.first().map(String::as_str) == Some("typeof")
                    || st.starts_with(&["Object".to_string(), ".".to_string(), "keys".to_string()])
                    || st.starts_with(&["Array".to_string(), ".".to_string(), "isArray".to_string()]);
                if reduced {
                    a.level = 2;
                    a.note = Some("checks only the length or type of the value".into());
                }
            }
        }
        a
    }
}

/// Checks made unreachable by a `break` or `continue` rather than a `return`: say so.
fn after_jump<'x>(checks: impl Iterator<Item = &'x mut Assertion>) {
    for a in checks.filter(|a| a.note.as_deref() == Some("after an unconditional return")) {
        a.note = Some("after an unconditional `break` or `continue`".to_string());
    }
}

/// A function or class inside the code being read: its body runs when it is called, if ever.
fn nested_fn(n: Node) -> bool {
    is_fn(n) || matches!(n.kind(), "function_declaration" | "generator_function_declaration" | "method_definition" | "class_declaration" | "class")
}

/// `async (x) => ...` or `async function (x) { ... }`.
fn is_async(f: Node) -> bool {
    let mut c = f.walk();
    f.children(&mut c).any(|k| k.kind() == "async")
}

fn snippet_head(node: Node, src: &str) -> String {
    let t = lang::first_line(node, src);
    t.chars().take(80).collect()
}

struct Walker<'w, 'a, 't> {
    js: &'w Js<'a, 't>,
    test_body: Node<'t>,
    /// Parameter names of the function being walked (the test or a helper).
    params: &'w [String],
}

/// The parts of an `expect(x)....matcher(args)` chain.
struct Chain<'t> {
    /// The value checked: the argument of `expect(x)`, or `x` in `x.should`.
    subject: Option<Node<'t>>,
    props: Vec<String>,
    matcher: String,
    called: bool,
}

impl<'w, 'a, 't> Walker<'w, 'a, 't> {
    fn src(&self) -> &'a str {
        self.js.src
    }

    fn walk(&self, node: Node<'t>, ctx: Ctx, out: &mut Vec<Assertion>) {
        match node.kind() {
            "call_expression" => {
                if let Some(v) = self.call(node, ctx) {
                    out.extend(v);
                    return;
                }
                let c = Ctx {
                    floating: ctx.floating || self.floating_chain(node) || self.async_each(node),
                    dead: ctx.dead || self.empty_iteration(node),
                    ..ctx
                };
                for ch in named_children(node) {
                    self.walk(ch, c, out);
                }
            }
            "member_expression" => {
                if let Some(v) = frameworks::chai_chain(self, node, ctx) {
                    out.extend(v);
                    return;
                }
                if let Some(ch) = self.chain(node)
                    && self.js.parents.of(node).is_some_and(|p| p.kind() == "expression_statement") {
                        let mut a = self.chain_assertion(node, ch, &[]);
                        a.apply_ctx(&ctx);
                        out.push(a);
                        return;
                    }
                for ch in named_children(node) {
                    self.walk(ch, ctx, out);
                }
            }
            "statement_block" | "program" | "switch_body" => {
                let mut c = ctx;
                let mut jumped = None;
                for st in named_children(node) {
                    let before = out.len();
                    self.walk(st, c, out);
                    if matches!(st.kind(), "return_statement" | "throw_statement") || self.always_returns(st) {
                        c.unreachable = true;
                    } else if matches!(st.kind(), "break_statement" | "continue_statement") && !c.unreachable {
                        c.unreachable = true;
                        jumped = Some(out.len());
                    } else if c.guard.is_none()
                        && !out[before..].iter().any(|a| a.level >= 1)
                        && let Some(g) = self.leaves_if(st)
                    {
                        c.guard = Some((g, line(st)));
                    }
                }
                if let Some(from) = jumped {
                    after_jump(out.iter_mut().skip(from));
                }
            }
            "if_statement" => {
                let (f, t) = node.child_by_field_name("condition").map(|c| const_bool(c, self.src())).unwrap_or((false, false));
                let mut branches = Vec::new();
                for (part, dead) in [("consequence", f), ("alternative", t)] {
                    if let Some(b) = node.child_by_field_name(part) {
                        let mut v = Vec::new();
                        self.walk(b, Ctx { dead: ctx.dead || dead, ..ctx }, &mut v);
                        branches.push((v, fails_test(b, self.src())));
                    }
                }
                // With a constant condition one branch always runs: that is not a guard.
                if !(f || t) {
                    crate::suite::guard_branches(&mut branches, line(node));
                }
                for (v, _) in branches {
                    out.extend(v);
                }
            }
            "for_in_statement"
                if node.child_by_field_name("right").is_some_and(|r| self.empty_array(r)) =>
            {
                // `for (const x of [])`: the body never runs.
                for ch in named_children(node) {
                    self.walk(ch, Ctx { dead: true, ..ctx }, out);
                }
            }
            "try_statement" => {
                let handler = node.child_by_field_name("handler");
                let swallow = handler.is_some_and(|h| {
                    !contains_kind(h, &["throw_statement"]) && !self.passes_error(h) && {
                        let mut v = Vec::new();
                        self.walk(h, Ctx::default(), &mut v);
                        v.is_empty()
                    }
                });
                // `finally { return }` throws away whatever the body threw.
                let fin_returns = node.child_by_field_name("finalizer").is_some_and(returns_here);
                if let Some(b) = node.child_by_field_name("body") {
                    self.walk(b, Ctx { swallow: ctx.swallow || swallow || fin_returns, ..ctx }, out);
                }
                if let Some(h) = handler {
                    self.walk(h, Ctx { swallow: ctx.swallow || fin_returns, ..ctx }, out);
                }
                if let Some(f) = node.child_by_field_name("finalizer") {
                    self.walk(f, ctx, out);
                }
            }
            "function_declaration" => {
                let name = node.child_by_field_name("name").map(|n| text(n, self.src()).to_string()).unwrap_or_default();
                if let Some(b) = node.child_by_field_name("body") {
                    let uncalled = self.call_count(&name) == 0;
                    self.walk(b, Ctx { uncalled: ctx.uncalled || uncalled, ..ctx }, out);
                }
            }
            "variable_declarator" => {
                let name = node.child_by_field_name("name").map(|n| text(n, self.src()).to_string()).unwrap_or_default();
                if let Some(v) = node.child_by_field_name("value") {
                    if is_fn(v) {
                        let uncalled = self.call_count(&name) == 0;
                        if let Some(b) = v.child_by_field_name("body") {
                            self.walk(b, Ctx { uncalled: ctx.uncalled || uncalled, ..ctx }, out);
                        }
                    } else {
                        self.walk(v, ctx, out);
                    }
                }
            }
            "comment" | "string" | "template_string" | "identifier" => {}
            _ => {
                for ch in named_children(node) {
                    self.walk(ch, ctx, out);
                }
            }
        }
    }

    fn call_count(&self, name: &str) -> usize {
        if name.is_empty() {
            return 1;
        }
        let mut cache = self.js.body_refs.borrow_mut();
        let refs = cache
            .entry(self.test_body.id())
            .or_insert_with(|| references(&lang::tokens(self.test_body, self.src(), self.js.lang)));
        refs.get(name).copied().unwrap_or(0)
    }

    /// An empty array literal: `[]`.
    fn empty_array(&self, n: Node) -> bool {
        let n = unparen(n);
        n.kind() == "array" && named_children(n).iter().all(|c| c.kind() == "comment")
    }

    /// `[].forEach(cb)`: the callback never runs.
    fn empty_iteration(&self, call: Node) -> bool {
        const EACH: &[&str] = &["forEach", "map", "filter", "some", "every", "find", "findIndex", "flatMap", "reduce", "reduceRight"];
        call.child_by_field_name("function").filter(|f| f.kind() == "member_expression").is_some_and(|f| {
            f.child_by_field_name("object").is_some_and(|o| self.empty_array(o))
                && f.child_by_field_name("property").is_some_and(|p| EACH.contains(&text(p, self.src())))
        })
    }

    /// `if (cond) return;` in the test itself, or `if (cond) continue;` in a loop
    /// over a literal table: an `if` without `else` whose branch only leaves. What
    /// comes after it in the same block runs only on some paths.
    fn leaves_if(&self, st: Node<'t>) -> Option<crate::suite::Guard> {
        use crate::suite::Guard;
        if st.kind() != "if_statement" || st.child_by_field_name("alternative").is_some() {
            return None;
        }
        if st.child_by_field_name("condition").is_some_and(|c| const_bool(c, self.src()) != (false, false)) {
            return None;
        }
        let cons = st.child_by_field_name("consequence")?;
        let last = if cons.kind() == "statement_block" {
            let kids: Vec<Node> = named_children(cons).into_iter().filter(|c| c.kind() != "comment").collect();
            if kids.iter().any(|k| contains_kind(*k, &["throw_statement"])) {
                return None;
            }
            *kids.last()?
        } else {
            cons
        };
        match last.kind() {
            "return_statement" => {
                let mut up = self.js.parents.of(st);
                while let Some(p) = up {
                    if is_fn(p) || matches!(p.kind(), "function_declaration" | "method_definition" | "generator_function_declaration") {
                        if p.child_by_field_name("body") == Some(self.test_body) {
                            return Some(Guard::Return);
                        }
                        // `cases.forEach((c) => { if (...) return; ... })` skips a row.
                        let call = self.js.parents.of(p).and_then(|a| self.js.parents.of(a)).filter(|c| c.kind() == "call_expression")?;
                        let f = call.child_by_field_name("function").filter(|f| f.kind() == "member_expression")?;
                        let each = f.child_by_field_name("property").is_some_and(|x| text(x, self.src()) == "forEach");
                        let table = f.child_by_field_name("object").is_some_and(|o| self.literal_table(o));
                        return (each && table).then_some(Guard::Skip);
                    }
                    up = self.js.parents.of(p);
                }
                None
            }
            "continue_statement" | "break_statement" => {
                let mut up = self.js.parents.of(st);
                while let Some(p) = up {
                    match p.kind() {
                        "for_in_statement" => {
                            let table = p.child_by_field_name("right").is_some_and(|r| self.literal_table(r));
                            return table.then_some(Guard::Skip);
                        }
                        "for_statement" | "while_statement" | "do_statement" | "switch_statement" => return None,
                        k if is_fn(p) || k == "function_declaration" => return None,
                        _ => up = self.js.parents.of(p),
                    }
                }
                None
            }
            _ => None,
        }
    }

    /// An array literal, or a name declared in an enclosing block as one.
    fn literal_table(&self, n: Node<'t>) -> bool {
        let n = self.js.table_value(unparen(n));
        if n.kind() == "array" {
            return true;
        }
        n.kind() == "identifier" && self.js.scoped_value(n).is_some_and(|v| self.js.table_value(v).kind() == "array")
    }

    /// `if (true) return;` ends the test as surely as a bare `return`.
    fn always_returns(&self, st: Node) -> bool {
        st.kind() == "if_statement"
            && st.child_by_field_name("condition").is_some_and(|c| const_bool(c, self.src()).1)
            && st.child_by_field_name("consequence").is_some_and(returns)
    }

    /// Line of an `if (...)` whose branch returns, placed before the first
    /// assertion that can fail: the test may end before it checks anything.
    /// Decided by statement order, so `const expected = 7` before the guard does not hide it.
    fn early_return(&self, body: Node<'t>) -> Option<usize> {
        if body.kind() != "statement_block" {
            return None;
        }
        for st in named_children(body) {
            if st.kind() == "if_statement"
                && let Some(cons) = st.child_by_field_name("consequence")
                    && returns(cons) && !self.checks(cons) {
                        return Some(line(st));
                    }
            if self.checks(st) {
                return None;
            }
        }
        None
    }

    /// Does this code hold an assertion that can fail?
    fn checks(&self, node: Node<'t>) -> bool {
        let mut v = Vec::new();
        self.walk(node, Ctx::default(), &mut v);
        v.iter().any(|a| a.level >= 1)
    }

    /// `catch (e) { done(e) }`: the handler hands the error on to the runner, through
    /// `done`, `reject`, `fail`, ... or a callback the function received.
    fn passes_error(&self, handler: Node) -> bool {
        let src = self.src();
        let Some(err) = handler.child_by_field_name("parameter").filter(|p| p.kind() == "identifier") else {
            return false;
        };
        let err = text(err, src);
        let sink_name = |n: Node| n.kind() == "identifier" && {
            let t = text(n, src);
            ERROR_SINKS.contains(&t) || self.params.iter().any(|p| p == t)
        };
        let sink = |f: Node| match f.kind() {
            // `done.fail(e)`, `deferred.reject(e)`
            "member_expression" => {
                f.child_by_field_name("object").is_some_and(sink_name)
                    || f.child_by_field_name("property").is_some_and(|p| ERROR_SINKS.contains(&text(p, src)))
            }
            _ => sink_name(f),
        };
        let mut stack = vec![handler];
        while let Some(n) = stack.pop() {
            if n.kind() == "call_expression"
                && n.child_by_field_name("function").is_some_and(sink)
                    && args_of(n).iter().any(|a| lang::tokens(*a, src, self.js.lang).iter().any(|t| t == err)) {
                        return true;
                    }
            stack.extend(named_children(n));
        }
        false
    }

    /// A `.then` / `.catch` / `.finally` chain the test neither awaits nor returns:
    /// the test can end before its callbacks run. A callback-style test waits for
    /// `done`, so its chains do not count.
    fn floating_chain(&self, call: Node) -> bool {
        let Some(f) = call.child_by_field_name("function").filter(|f| f.kind() == "member_expression") else {
            return false;
        };
        f.child_by_field_name("property").is_some_and(|p| matches!(text(p, self.src()), "then" | "catch" | "finally"))
            && !self.params.first().is_some_and(|p| DONE_NAMES.contains(&p.as_str()))
            && !self.awaited(call)
    }

    /// `rows.forEach(async (row) => ...)`: `forEach` drops the promise each call returns, so a
    /// check that fails in the callback rejects a promise nobody waits for.
    fn async_each(&self, call: Node) -> bool {
        call.child_by_field_name("function")
            .filter(|f| f.kind() == "member_expression")
            .and_then(|f| f.child_by_field_name("property"))
            .is_some_and(|p| text(p, self.src()) == "forEach")
            && args_of(call).first().is_some_and(|cb| is_fn(*cb) && is_async(*cb))
    }

    /// `expect(x).a.b.matcher`: find the root `expect(...)` call under a member chain.
    fn chain(&self, node: Node<'t>) -> Option<Chain<'t>> {
        let mut props = Vec::new();
        let mut cur = node;
        loop {
            match cur.kind() {
                "member_expression" => {
                    props.push(text(cur.child_by_field_name("property")?, self.src()).to_string());
                    cur = cur.child_by_field_name("object")?;
                }
                "call_expression" => {
                    let f = cur.child_by_field_name("function")?;
                    let ft = nospace(text(f, self.src()));
                    if frameworks::expect_root(&ft) {
                        props.reverse();
                        let matcher = props.pop()?;
                        return Some(Chain { subject: args_of(cur).first().copied(), props, matcher, called: false });
                    }
                    if f.kind() == "member_expression" {
                        // A call in the middle of a chain such as `expect(x).to.be.oneOf([..]).and`.
                        props.push(text(f.child_by_field_name("property")?, self.src()).to_string());
                        cur = f.child_by_field_name("object")?;
                        continue;
                    }
                    return None;
                }
                _ => return None,
            }
        }
    }

    fn awaited(&self, call: Node) -> bool {
        let mut up = self.js.parents.of(call);
        while let Some(p) = up {
            match p.kind() {
                "await_expression" | "return_statement" => return true,
                "arrow_function" => return true,
                "expression_statement" => return false,
                "variable_declarator" | "assignment_expression" => return true,
                "statement_block" | "program" => return false,
                _ => up = self.js.parents.of(p),
            }
        }
        false
    }

    /// The check made by a boolean condition, as `assert(cond)` or
    /// `expect(cond).toBe(true)` make it. `assert(a === b)` is the same check as
    /// `expect(a).toBe(b)`, `assert(a < b)` as `toBeLessThan`, `assert(isNaN(x))`
    /// as `toBeNaN()`. `negated` means the condition must be false.
    fn condition(&self, expr: Node<'t>, negated: bool, at: Node<'t>) -> Assertion {
        let js = self.js;
        let src = self.src();
        let e = unparen(expr);
        let op = e.child_by_field_name("operator").map(|o| text(o, src)).unwrap_or("");
        match e.kind() {
            "unary_expression" if op == "!" => {
                if let Some(inner) = e.child_by_field_name("argument") {
                    return self.condition(inner, !negated, at);
                }
            }
            "binary_expression" => {
                let (Some(l), Some(r)) = (e.child_by_field_name("left"), e.child_by_field_name("right")) else {
                    return js.mk("truthy", 1, Some(e), &[], false, at);
                };
                fn flip(o: &str) -> &str {
                    match o {
                        "<" => ">=",
                        "<=" => ">",
                        ">" => "<=",
                        ">=" => "<",
                        x => x,
                    }
                }
                let o = if negated { flip(op) } else { op };
                return match (o, negated) {
                    ("===" | "==", false) | ("!==" | "!=", true) => js.mk("eq", 3, Some(l), &[r], true, at),
                    ("!==" | "!=", false) | ("===" | "==", true) => js.mk("not_eq", 1, Some(l), &[r], false, at),
                    ("<", _) => js.mk("lt", 2, Some(l), &[r], false, at),
                    ("<=", _) => js.mk("le", 2, Some(l), &[r], false, at),
                    (">", _) => js.mk("gt", 2, Some(l), &[r], false, at),
                    (">=", _) => js.mk("ge", 2, Some(l), &[r], false, at),
                    ("instanceof", false) => js.mk("instance", 2, Some(l), &[r], false, at),
                    ("instanceof", true) => js.mk("not_instance", 1, Some(l), &[r], false, at),
                    _ => js.mk(if negated { "falsy" } else { "truthy" }, 1, Some(e), &[], false, at),
                };
            }
            "call_expression" => {
                let f = e.child_by_field_name("function").map(|f| nospace(text(f, src))).unwrap_or_default();
                let a0 = args_of(e).first().copied();
                match (f.as_str(), negated) {
                    ("isNaN" | "Number.isNaN", false) => return js.mk("nan", 3, a0, &[], false, at),
                    ("isNaN" | "Number.isNaN", true) => return js.mk("not_nan", 1, a0, &[], false, at),
                    ("Array.isArray", false) => return js.mk("instance", 2, a0, &[], false, at),
                    _ => {}
                }
            }
            _ => {}
        }
        js.mk(if negated { "falsy" } else { "truthy" }, 1, Some(e), &[], false, at)
    }

    fn chain_assertion(&self, at: Node<'t>, ch: Chain<'t>, args: &[Node]) -> Assertion {
        let js = self.js;
        let subject = ch.subject;
        let neg = ch.props.iter().any(|p| p == "not");
        let is_async = ch.props.iter().any(|p| p == "resolves" || p == "rejects") || frameworks::promised(&ch.props, &ch.matcher);
        let m = ch.matcher.as_str();
        // `expect(cond).toBe(true)` on a comparison or negation checks what `cond` checks.
        let bool_arg = args.first().map(|x| text(*x, self.src())).filter(|t| *t == "true" || *t == "false");
        let bool_matcher = matches!(m, "toBe" | "toEqual" | "toStrictEqual" | "equal" | "eq");
        if !is_async && ch.called && bool_matcher && args.len() == 1 && predicate(subject, self.src()).is_some()
            && let (Some(b), Some(s)) = (bool_arg, subject) {
                return self.condition(s, (b == "false") != neg, at);
            }
        if !is_async && !ch.called && matches!(m, "true" | "false") && predicate(subject, self.src()).is_some()
            && let Some(s) = subject {
                return self.condition(s, (m == "false") != neg, at);
            }
        let jest_matcher = m.starts_with("to") && m.chars().nth(2).is_some_and(|c| c.is_ascii_uppercase());
        if !ch.called && jest_matcher {
            let mut a = js.mk(m, 0, subject, &[], false, at);
            a.note = Some("matcher is never called".into());
            return a;
        }
        // TSTyche (`expect(x).type.<matcher>`). `expect(f).type.not.toBeCallableWith(a)`
        // is the check `expect(f(a)).type.toRaiseError()` makes (TSTyche 4 added it for
        // that use), and `.toBeConstructableWith(a)` the same for `new C(a)`; TSTyche 5
        // renamed `toBeAssignableWith` to `toBeAssignableFrom`.
        let typed = ch.called && ch.props.first().is_some_and(|p| p == "type");
        let m = if typed && m == "toBeAssignableWith" { "toBeAssignableFrom" } else { m };
        if typed
            && matches!(m, "toBeCallableWith" | "toBeConstructableWith")
            && let Some(s) = subject
        {
            let mut call_toks = if m == "toBeConstructableWith" { vec!["new".to_string()] } else { Vec::new() };
            call_toks.extend(js.toks(s));
            call_toks.push("(".to_string());
            call_toks.extend(js.toks_list(args));
            call_toks.push(")".to_string());
            let (family, level) = if neg { ("toRaiseError", 2) } else { ("not_toRaiseError", 1) };
            let mut a = js.mk(family, level, Some(s), &[], false, at);
            a.subject = call_toks;
            return a;
        }
        let first_lit = |v: &str| args.first().is_some_and(|x| text(*x, self.src()) == v);
        let (family, level, symmetric): (String, u8, bool) = match m {
            "toBe" | "toEqual" | "toStrictEqual" | "equal" | "equals" | "eq" | "eql" | "deep" => {
                if first_lit("null") {
                    ("null".into(), 3, false)
                } else if first_lit("undefined") {
                    ("undefined".into(), 3, false)
                } else if (first_lit("true") || first_lit("false"))
                    && let Some(p) = predicate(subject, self.src()) {
                    p
                } else {
                    ("eq".into(), 3, true)
                }
            }
            "toBeNull" | "null" => ("null".into(), 3, false),
            "toBeUndefined" | "undefined" => ("undefined".into(), 3, false),
            "toBeNaN" | "NaN" => ("nan".into(), 3, false),
            "true" | "false" => predicate(subject, self.src()).unwrap_or(("eq".into(), 3, false)),
            "toHaveBeenCalledWith" | "toBeCalledWith" | "toHaveBeenLastCalledWith" | "lastCalledWith"
            | "toHaveBeenNthCalledWith" | "nthCalledWith" | "calledWith" | "calledWithExactly" => ("called_with".into(), 3, false),
            "toHaveReturnedWith" | "toReturnWith" | "toHaveLastReturnedWith" | "lastReturnedWith"
            | "toHaveNthReturnedWith" | "nthReturnedWith" | "toHaveResolvedWith" => ("returned_with".into(), 3, false),
            "toMatchSnapshot" | "toMatchInlineSnapshot" | "toMatchFileSnapshot" | "toThrowErrorMatchingSnapshot"
            | "toThrowErrorMatchingInlineSnapshot" | "matchSnapshot" => ("snapshot".into(), 3, false),
            "toBeCloseTo" | "closeTo" | "approximately" => ("close".into(), 3, false),
            "toThrow" | "toThrowError" | "throw" | "throws" | "Throw" | "rejectedWith" => {
                ("raises".into(), if args.is_empty() { 1 } else { 3 }, false)
            }
            "toContain" | "toContainEqual" | "include" | "includes" | "contain" | "contains" => ("contains".into(), 2, false),
            "toMatch" | "match" | "matches" | "string" => ("match".into(), 2, false),
            "toMatchObject" | "members" | "keys" | "containSubset" => ("partial".into(), 2, false),
            "toHaveLength" | "lengthOf" | "length" | "empty" => ("length".into(), 2, false),
            "toHaveProperty" | "property" | "ownProperty" => ("property".into(), 2, false),
            "toBeGreaterThan" | "above" | "gt" => ("gt".into(), 2, false),
            "toBeGreaterThanOrEqual" | "least" | "gte" => ("ge".into(), 2, false),
            "toBeLessThan" | "below" | "lt" => ("lt".into(), 2, false),
            "toBeLessThanOrEqual" | "most" | "lte" => ("le".into(), 2, false),
            "toHaveBeenCalledTimes" | "toBeCalledTimes" | "toHaveReturnedTimes" | "toHaveBeenCalledOnce" | "calledOnce"
            | "callCount" => ("called_times".into(), 2, false),
            "toBeInstanceOf" | "toBeTypeOf" | "instanceOf" | "instanceof" | "a" | "an" => ("instance".into(), 2, false),
            "toBeDefined" | "exist" | "toBeInTheDocument" | "toBeVisible" | "toExist" => ("defined".into(), 1, false),
            "toBeTruthy" | "ok" => ("truthy".into(), 1, false),
            "toBeFalsy" => ("falsy".into(), 1, false),
            "toHaveBeenCalled" | "toBeCalled" | "toHaveReturned" | "toReturn" | "called" | "toHaveResolved" => {
                ("called".into(), 1, false)
            }
            other => (other.to_string(), 2, false),
        };
        let (family, level, symmetric) = frameworks::family(m, &ch.props).unwrap_or((family, level, symmetric));
        let (family, mut level) = if neg {
            let lvl = if family == "called" { 2 } else { 1 };
            (format!("not_{family}"), lvl)
        } else {
            (family, level)
        };
        let sym = symmetric && !neg;
        if let Some(first) = args.first() {
            let t = lang::tokens(*first, self.src(), js.lang);
            if t.len() >= 3 && t[0] == "expect" && t[1] == "." {
                level = level.min(if t[2] == "anything" { 1 } else { 2 });
            }
        }
        let mut a = js.mk(&family, level, subject, args, sym, at);
        if matches!(m, "true" | "false") && !ch.called {
            a.expected = vec![m.to_string()];
        }
        if is_async && !self.awaited(at) {
            a.level = 0;
            a.note = Some("async assertion is not awaited or returned".into());
        }
        a
    }

    fn call(&self, call: Node<'t>, ctx: Ctx) -> Option<Vec<Assertion>> {
        let js = self.js;
        let src = self.src();
        let func = call.child_by_field_name("function")?;
        let args = args_of(call);
        let one = |mut a: Assertion| {
            a.apply_ctx(&ctx);
            Some(vec![a])
        };
        if func.kind() == "member_expression" {
            if let Some(v) = frameworks::context_call(self, call, ctx).or_else(|| frameworks::chai_chain(self, call, ctx)) {
                return Some(v);
            }
            if let Some(mut ch) = self.chain(func) {
                ch.called = true;
                // Calls further out (`.toBe(1).and...`) are rare; treat this call as the assertion.
                if ch.props.last().map(String::as_str) != Some(ch.matcher.as_str()) {
                    return one(self.chain_assertion(call, ch, &args));
                }
            }
            let ft = frameworks::assert_alias(nospace(text(func, src)), self.params);
            if ft == "expect.assertions" {
                let zero = args.first().is_some_and(|a| text(*a, src) == "0");
                let mut a = js.mk("expect_assertions", if zero { 0 } else { 3 }, None, &args, false, call);
                if zero {
                    a.note = Some("expects zero assertions".into());
                }
                return one(a);
            }
            if ft == "expect.hasAssertions" {
                return one(js.mk("expect_assertions", 2, None, &args, false, call));
            }
            if let Some(rest) = ft.strip_prefix("assert.") {
                if let Some(a) = frameworks::chai_assert(self, rest, &args, call) {
                    return one(a);
                }
                let a0 = args.first().copied();
                let tail = args.get(1..2).unwrap_or(&[]);
                let a = match rest {
                    "equal" | "strictEqual" | "deepEqual" | "deepStrictEqual" | "sameMembers" => js.mk("eq", 3, a0, tail, true, call),
                    "notEqual" | "notStrictEqual" | "notDeepEqual" | "notDeepStrictEqual" => js.mk("not_eq", 1, a0, tail, true, call),
                    "ok" | "isOk" => match a0 {
                        Some(c) => self.condition(c, false, call),
                        None => js.mk("truthy", 1, a0, &[], false, call),
                    },
                    "doesNotThrow" | "doesNotReject" => js.mk("not_raises", 1, a0, &[], false, call),
                    "isNull" => js.mk("null", 3, a0, &[], false, call),
                    "isUndefined" => js.mk("undefined", 3, a0, &[], false, call),
                    "exists" | "isDefined" | "isNotNull" => js.mk("defined", 1, a0, &[], false, call),
                    "throws" | "rejects" | "throw" => js.mk("raises", if args.len() > 1 { 3 } else { 1 }, a0, args.get(1..).unwrap_or(&[]), false, call),
                    "match" | "include" | "includes" => js.mk("contains", 2, a0, tail, false, call),
                    "lengthOf" => js.mk("length", 2, a0, tail, false, call),
                    "instanceOf" => js.mk("instance", 2, a0, tail, false, call),
                    "fail" => js.mk("fail", 3, None, &args, false, call),
                    other => js.mk(other, 2, a0, args.get(1..).unwrap_or(&[]), false, call),
                };
                return one(a);
            }
            return None;
        }
        if func.kind() == "identifier" {
            let name = text(func, src);
            if name == "expect" {
                if js.parents.of(call).is_some_and(|p| p.kind() == "expression_statement") {
                    let mut a = js.mk("expect", 0, args.first().copied(), &[], false, call);
                    a.note = Some("expect() without a matcher".into());
                    return one(a);
                }
                return None;
            }
            if name == "assert" {
                return match args.first() {
                    Some(c) => one(self.condition(*c, false, call)),
                    None => one(js.mk("truthy", 1, None, &[], false, call)),
                };
            }
            if let Some((params, body)) = js.helpers.get(name) {
                if ctx.depth >= 3 || *body == self.test_body {
                    return None;
                }
                let mut inner = Vec::new();
                let sub = Walker { js, test_body: *body, params };
                sub.walk(*body, Ctx { depth: ctx.depth + 1, ..Ctx::default() }, &mut inner);
                if inner.is_empty() {
                    return None;
                }
                let binds: Vec<(String, Vec<String>)> =
                    params.iter().zip(args.iter()).map(|(p, a)| (p.clone(), js.toks(*a))).collect();
                for a in &mut inner {
                    a.subject = substitute(&a.subject, &binds);
                    a.expected = substitute(&a.expected, &binds);
                    a.text = format!("{} (in {name})", a.text);
                    a.line = line(call);
                    a.apply_ctx(&ctx);
                }
                return Some(inner);
            }
            // A helper that is not defined in this file counts only when its name says
            // it asserts. `validateX(...)` or `checkX(...)` is usually the code under test.
            let helper_like = ["assert", "expect"].iter().any(|p| {
                name.strip_prefix(p).is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_uppercase() || c == '_'))
            });
            if helper_like {
                // First argument is the value checked, the rest is what it should be,
                // so `assertCounts(page, { fail: 2 })` -> `{ fail: 4 }` is a changed value.
                return one(js.mk(name, 2, args.first().copied(), args.get(1..).unwrap_or(&[]), false, call));
            }
        }
        None
    }
}
