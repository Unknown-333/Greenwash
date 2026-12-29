//! Tests and assertions in pytest and unittest files.

use std::collections::{HashMap, HashSet};

use tree_sitter::Node;

use crate::lang::{self, Lang, line, named_children, snippet, text};
use crate::suite::{Assertion, Ctx, FileTests, Param, Row, TestCase, Uncollected};

const LANG: Lang = Lang::Py;
/// The rows of a table, whether each is marked skip or xfail, and the line and
/// one-line text of each.
type Table = (Vec<Row>, Vec<bool>, Vec<(usize, String)>);

#[derive(Clone, Copy)]
struct Helper<'t> {
    params: &'t [String],
    body: Node<'t>,
}

struct Py<'a, 't> {
    src: &'a str,
    path: &'a str,
    helpers: HashMap<String, (Vec<String>, Node<'t>)>,
    assigns: HashMap<String, Node<'t>>,
    /// For each test body (by node id), read once: per name, how often it is followed by
    /// `(` and how often it occurs. A test with thousands of local functions asked for each.
    body_names: std::cell::RefCell<HashMap<usize, NameCounts>>,
    /// The source without spaces (see `squeeze`), read once, and for each module-level name
    /// a loop ran over, whether it is a list no code changes: a file of thousands of tests
    /// looping over one list asked for it in each test.
    flat: std::cell::OnceCell<String>,
    module_fixed: std::cell::RefCell<HashMap<String, bool>>,
    /// The names module-level imports bind from pytest (see `pytest_names`).
    from_pytest: HashSet<String>,
}

/// Per name: how often it is followed by `(`, and how often it occurs.
type NameCounts = HashMap<String, (usize, usize)>;

fn nospace(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect()
}

pub fn extract(path: &str, src: &str, root: Node, error_line: Option<usize>) -> FileTests {
    let mut out = FileTests::empty(path, LANG);
    out.error_line = error_line;
    collect_comments(root, src, &mut out.comments);

    let mut py = Py {
        src,
        path,
        helpers: HashMap::new(),
        assigns: HashMap::new(),
        body_names: Default::default(),
        flat: Default::default(),
        module_fixed: Default::default(),
        from_pytest: HashSet::new(),
    };
    let top = named_children(root);
    py.from_pytest = pytest_names(&top, src);
    let mut module_skip: Option<String> = None;
    let mut unittest_bases: HashSet<String> = HashSet::new();

    for st in &top {
        let (def, decorators) = unwrap_decorated(*st);
        // `pytest.importorskip(...)` or `pytest.skip(..., allow_module_level=True)` run
        // at import time, bare, assigned (`np = pytest.importorskip("numpy")`) or
        // inside a module-level `if` or `try`.
        if !matches!(def.kind(), "function_definition" | "class_definition")
            && let Some(s) = module_level_skip(def, src)
        {
            module_skip = Some(s);
        }
        match def.kind() {
            "expression_statement" => {
                for ch in named_children(def) {
                    if ch.kind() == "assignment"
                        && let (Some(l), Some(r)) =
                            (ch.child_by_field_name("left"), ch.child_by_field_name("right"))
                        {
                            let name = text(l, src).to_string();
                            if name == "pytestmark" && py.is_skip_mark(r) {
                                module_skip = Some(snippet(ch, src));
                            }
                            if name == "__test__" && text(r, src) == "False" {
                                module_skip = Some(NOT_COLLECTED.to_string());
                            }
                            py.assigns.insert(name, r);
                        }
                }
            }
            "function_definition" => {
                let name = field_text(def, "name", src);
                if !name.starts_with("test")
                    && let Some(body) = def.child_by_field_name("body") {
                        // Skipping in `setUpModule` or in an autouse fixture skips every test of the module.
                        if (matches!(name.as_str(), "setUpModule" | "setup_module")
                            || decorators.iter().any(|d| is_autouse_fixture(*d, src)))
                            && let Some(s) = py.body_skip(body)
                        {
                            module_skip = Some(s);
                        }
                        py.helpers.insert(name, (param_names(def, src), body));
                    }
            }
            "class_definition" => {
                let name = field_text(def, "name", src);
                if class_is_unittest(def, src, &unittest_bases) {
                    unittest_bases.insert(name);
                }
            }
            "import_statement" | "import_from_statement" => {
                collect_imports(def, src, &mut out.imports, &mut out.import_names)
            }
            _ => {}
        }
    }

    let live = last_definitions(&top, src);
    let removals = py.removals(&top);
    for (i, st) in top.iter().enumerate() {
        if !live[i] {
            continue;
        }
        let (def, decorators) = unwrap_decorated(*st);
        match def.kind() {
            "function_definition" => {
                let name = field_text(def, "name", src);
                if name.starts_with("test") {
                    let mut t = py.test(def, &decorators, &[], module_skip.clone(), &HashMap::new());
                    apply_removals(&mut t, i, &removals);
                    out.tests.push(t);
                } else if name.to_ascii_lowercase().contains("test") {
                    out.uncollected.push(py.uncollected(def, &name));
                }
            }
            "class_definition" => {
                py.class(def, &decorators, &[], module_skip.clone(), &unittest_bases, &mut out);
            }
            _ => {}
        }
    }
    out
}

fn collect_comments(node: Node, src: &str, out: &mut Vec<String>) {
    let mut stack = vec![node];
    while let Some(n) = stack.pop() {
        if n.kind() == "comment" {
            out.push(text(n, src).to_string());
            continue;
        }
        let mut c = n.walk();
        for ch in n.children(&mut c) {
            stack.push(ch);
        }
    }
}

/// The imported name of an `import` item and the local name it binds (`b` in `a as b`).
fn import_item<'s>(item: Node, src: &'s str) -> (&'s str, Option<&'s str>) {
    if item.kind() == "aliased_import" {
        let name = item.child_by_field_name("name").map(|n| text(n, src)).unwrap_or("");
        return (name, item.child_by_field_name("alias").map(|a| text(a, src)));
    }
    (text(item, src), None)
}

/// `imports` gets the modules and `module.name` targets; `names` gets each module
/// with the local names it binds: `from M import a, b as c` gives `(M, [a, c])`,
/// `import a.b` gives `(a.b, [a])`, `import a.b as n` gives `(a.b, [n])`.
fn collect_imports(node: Node, src: &str, out: &mut Vec<String>, names: &mut Vec<(String, Vec<String>)>) {
    if node.kind() == "import_statement" {
        for ch in named_children(node) {
            if !matches!(ch.kind(), "dotted_name" | "aliased_import") {
                continue;
            }
            let (module, alias) = import_item(ch, src);
            let local = alias.unwrap_or_else(|| module.split('.').next().unwrap_or(module));
            out.push(module.to_string());
            names.push((module.to_string(), vec![local.to_string()]));
        }
        return;
    }
    let module = node.child_by_field_name("module_name").map(|m| text(m, src).to_string()).unwrap_or_default();
    out.push(module.clone());
    let mut bound = Vec::new();
    let mut c = node.walk();
    for ch in node.children_by_field_name("name", &mut c) {
        let (name, alias) = import_item(ch, src);
        bound.push(alias.unwrap_or(name).to_string());
        if module.ends_with('.') {
            out.push(format!("{module}{name}"));
        } else {
            out.push(format!("{module}.{name}"));
        }
    }
    // `from M import *` binds names nobody listed: an empty list means "unknown".
    names.push((module, bound));
}

/// The names module-level imports bind from pytest or its parts: `pytest` (`import pytest`),
/// `raises` (`from pytest import raises`), `Skipped` (`from _pytest.outcomes import Skipped`).
fn pytest_names(top: &[Node], src: &str) -> HashSet<String> {
    let (mut modules, mut names) = (Vec::new(), Vec::new());
    for st in top.iter().filter(|s| matches!(s.kind(), "import_statement" | "import_from_statement")) {
        collect_imports(*st, src, &mut modules, &mut names);
    }
    let pytest = |m: &str| matches!(m.split('.').next(), Some("pytest" | "_pytest"));
    names.into_iter().filter(|(m, _)| pytest(m)).flat_map(|(_, bound)| bound).collect()
}

/// For each statement of one scope: is it not shadowed by a later `def` or
/// `class` of the same name? Python keeps only the last definition. A later
/// `name = None` or `del name` in the same scope takes it away too.
fn last_definitions(stmts: &[Node], src: &str) -> Vec<bool> {
    let name_of = |st: &Node| {
        let (def, _) = unwrap_decorated(*st);
        matches!(def.kind(), "function_definition" | "class_definition").then(|| field_text(def, "name", src))
    };
    let mut last: HashMap<String, usize> = HashMap::new();
    for (i, st) in stmts.iter().enumerate() {
        if let Some(n) = name_of(st) {
            last.insert(n, i);
        }
        for n in taken_away(*st, src) {
            last.insert(n.to_string(), usize::MAX);
        }
    }
    stmts.iter().enumerate().map(|(i, st)| name_of(st).is_none_or(|n| last.get(&n) == Some(&i))).collect()
}

/// The names a statement takes away: `name = None` or `del name, other`.
fn taken_away<'s>(st: Node, src: &'s str) -> Vec<&'s str> {
    match st.kind() {
        "delete_statement" => {
            let target = named_children(st).into_iter().next();
            let names = match target {
                Some(t) if t.kind() == "expression_list" => named_children(t),
                Some(t) => vec![t],
                None => Vec::new(),
            };
            names.into_iter().filter(|n| n.kind() == "identifier").map(|n| text(n, src)).collect()
        }
        "expression_statement" => named_children(st)
            .into_iter()
            .filter(|a| a.kind() == "assignment")
            .filter_map(|a| {
                let (l, r) = (a.child_by_field_name("left")?, a.child_by_field_name("right")?);
                (l.kind() == "identifier" && r.kind() == "none").then(|| text(l, src))
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// A statement of a module or class body that takes a test away under a condition:
/// `test_x = None` or `del test_x` inside an `if` or a `try`.
struct Removal {
    /// The index of the `if` or `try` in its body: it only takes away a `def` above it.
    at: usize,
    /// Its first line, as written.
    text: String,
    /// The condition it runs on (see `Py::skip_when`) when that is the `if` condition alone:
    /// an `if` with no `elif` or `else` that holds the statement directly.
    cond: Option<Vec<String>>,
}

/// Apply the conditional removals of `t`, the test defined at index `i` of its body: it is
/// then removed under a condition (`TestCase::removed_if`), and when that is its only
/// condition, it is skipped on it (`TestCase::skip_if`).
fn apply_removals(t: &mut TestCase, i: usize, removals: &HashMap<String, Vec<Removal>>) {
    let later: Vec<&Removal> = removals.get(&t.name).map(|rs| rs.iter().filter(|r| r.at > i).collect()).unwrap_or_default();
    let Some(first) = later.first() else { return };
    t.removed_if = Some(first.text.clone());
    t.skip_if = match later.as_slice() {
        [r] if t.skip.is_none() && t.early_return.is_none() => r.cond.clone(),
        _ => None,
    };
}

const NOT_COLLECTED: &str = "not collected: __test__ = False";

/// A call that skips the whole module when the module is imported:
/// `pytest.importorskip(...)` or `pytest.skip(..., allow_module_level=True)`,
/// anywhere in a module-level statement outside function and class bodies.
fn module_level_skip(node: Node, src: &str) -> Option<String> {
    let mut stack = vec![node];
    while let Some(n) = stack.pop() {
        match n.kind() {
            "function_definition" | "class_definition" | "lambda" => continue,
            "call" => {
                let f = n.child_by_field_name("function").map(|f| nospace(text(f, src))).unwrap_or_default();
                if f == "pytest.importorskip" || (f == "pytest.skip" && text(n, src).contains("allow_module_level")) {
                    return Some(snippet(n, src));
                }
            }
            _ => {}
        }
        let mut c = n.walk();
        for ch in n.children(&mut c) {
            stack.push(ch);
        }
    }
    None
}

/// `@pytest.fixture(autouse=True)` (or `@fixture(..., autouse=True)`).
fn is_autouse_fixture(dec: Node, src: &str) -> bool {
    let Some(expr) = named_children(dec).into_iter().next() else { return false };
    if expr.kind() != "call" {
        return false;
    }
    let callee = expr.child_by_field_name("function").map(|f| nospace(text(f, src))).unwrap_or_default();
    (callee == "fixture" || callee.ends_with(".fixture"))
        && split_args(expr, src).1.iter().any(|(k, v)| k == "autouse" && text(*v, src) == "True")
}

fn unwrap_decorated(node: Node) -> (Node, Vec<Node>) {
    if node.kind() == "decorated_definition" {
        let decorators: Vec<Node> = named_children(node).into_iter().filter(|c| c.kind() == "decorator").collect();
        if let Some(def) = node.child_by_field_name("definition") {
            return (def, decorators);
        }
    }
    (node, Vec::new())
}

fn field_text(node: Node, field: &str, src: &str) -> String {
    node.child_by_field_name(field).map(|n| text(n, src).to_string()).unwrap_or_default()
}

fn param_names(def: Node, src: &str) -> Vec<String> {
    let mut names = Vec::new();
    if let Some(params) = def.child_by_field_name("parameters") {
        for p in named_children(params) {
            let n = match p.kind() {
                "identifier" => Some(p),
                "default_parameter" | "typed_parameter" | "typed_default_parameter" => {
                    p.child_by_field_name("name").or_else(|| named_children(p).into_iter().next())
                }
                _ => None,
            };
            if let Some(n) = n {
                let s = text(n, src).to_string();
                if s != "self" && s != "cls" {
                    names.push(s);
                }
            }
        }
    }
    names
}

fn class_is_unittest(class: Node, src: &str, local_bases: &HashSet<String>) -> bool {
    let Some(sup) = class.child_by_field_name("superclasses") else {
        return false;
    };
    named_children(sup).iter().any(|a| {
        let t = nospace(text(*a, src));
        let last = t.rsplit('.').next().unwrap_or(&t);
        last.ends_with("TestCase") || local_bases.contains(&t)
    })
}

/// A class with a base other than `object` and a `test*` method. In a test file
/// this is a test case built on a base class from elsewhere (`class CartTests(BaseTest)`).
fn has_base_and_tests(class: Node, src: &str) -> bool {
    let Some(sup) = class.child_by_field_name("superclasses") else {
        return false;
    };
    let has_base = named_children(sup)
        .iter()
        .any(|a| !matches!(a.kind(), "keyword_argument" | "comment") && nospace(text(*a, src)) != "object");
    has_base
        && class.child_by_field_name("body").is_some_and(|b| {
            named_children(b).iter().any(|st| {
                let (def, _) = unwrap_decorated(*st);
                def.kind() == "function_definition" && field_text(def, "name", src).starts_with("test")
            })
        })
}

fn is_skip_marker_text(callee: &str) -> bool {
    callee.contains("mark.skip") || callee.contains("mark.xfail")
}

/// Is this callee a skip, skipif, xfail or unittest skip marker?
fn is_skip_callee(c: &str) -> bool {
    c.ends_with("mark.skip")
        || c.ends_with("mark.skipif")
        || c.ends_with("mark.xfail")
        || matches!(
            c,
            "unittest.skip"
                | "skip"
                | "unittest.skipIf"
                | "skipIf"
                | "unittest.skipUnless"
                | "skipUnless"
                | "unittest.expectedFailure"
                | "expectedFailure"
        )
}

/// A string with `{...}` substitutions (an f-string) is computed, not constant.
fn is_fstring(n: Node) -> bool {
    n.kind() == "string" && named_children(n).iter().any(|c| c.kind() == "interpolation")
}

/// `ANY`, `mock.ANY` or `unittest.mock.ANY`: equal to everything.
fn is_any(n: Node, src: &str) -> bool {
    matches!(nospace(text(unparen(n), src)).as_str(), "ANY" | "mock.ANY" | "unittest.mock.ANY")
}

const ANY_NOTE: &str = "compares with mock.ANY, which equals anything";

/// The numeric value of a one-token constant (`True` is 1, `False` is 0).
fn const_number(toks: &[String]) -> Option<f64> {
    match toks {
        [t] => match t.as_str() {
            "True" => Some(1.0),
            "False" => Some(0.0),
            s => s.replace('_', "").parse().ok(),
        },
        _ => None,
    }
}

fn is_literal(n: Node) -> bool {
    match n.kind() {
        "string" => !is_fstring(n),
        "concatenated_string" => named_children(n).iter().all(|c| c.kind() == "comment" || is_literal(*c)),
        "integer" | "float" | "true" | "false" | "none" => true,
        "unary_operator" => n.child_by_field_name("argument").is_some_and(is_literal),
        "parenthesized_expression" => named_children(n).first().is_some_and(|c| is_literal(*c)),
        "list" | "tuple" | "set" | "dictionary" => named_children(n).iter().all(|c| is_literal(*c)),
        "pair" => named_children(n).iter().all(|c| is_literal(*c)),
        _ => false,
    }
}

fn literal_truthy(n: Node, src: &str) -> bool {
    match n.kind() {
        "false" | "none" => false,
        "integer" | "float" => {
            let t = text(n, src).replace('_', "");
            t.parse::<f64>().map(|v| v != 0.0).unwrap_or(true)
        }
        "string" => {
            let t = lang::tokens(n, src, LANG);
            t.first().is_some_and(|s| s.len() > 2)
        }
        "list" | "tuple" | "set" | "dictionary" => !named_children(n).is_empty(),
        "parenthesized_expression" => named_children(n).first().is_none_or(|c| literal_truthy(*c, src)),
        _ => true,
    }
}

fn unparen(mut n: Node) -> Node {
    while n.kind() == "parenthesized_expression" {
        match named_children(n).into_iter().find(|c| c.kind() != "comment") {
            Some(c) => n = c,
            None => break,
        }
    }
    n
}

/// Positional and keyword arguments of a call.
fn split_args<'t>(call: Node<'t>, src: &str) -> (Vec<Node<'t>>, Vec<(String, Node<'t>)>) {
    let mut pos = Vec::new();
    let mut kw = Vec::new();
    if let Some(args) = call.child_by_field_name("arguments") {
        for a in named_children(args) {
            match a.kind() {
                "keyword_argument" => {
                    if let (Some(k), Some(v)) = (a.child_by_field_name("name"), a.child_by_field_name("value")) {
                        kw.push((text(k, src).to_string(), v));
                    }
                }
                "comment" => {}
                _ => pos.push(a),
            }
        }
    }
    (pos, kw)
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

/// A cheap syntactic check: could this subtree fail a test?
fn has_assertion_syntax(node: Node, src: &str) -> bool {
    if contains_kind(node, &["assert_statement"]) {
        return true;
    }
    let t = text(node, src);
    t.contains(".assert") || t.contains("assert_") || t.contains("pytest.raises") || t.contains("pytest.fail")
        || t.contains("AssertionError") || t.contains(".fail(")
        // Playwright: `expect(x).to_have_text(...)`, `self.expect(x).not_to_be_visible()`.
        || (t.contains("expect(") && (t.contains(").to_") || t.contains(").not_to_")))
}

/// Is this call made in an `async def` with no `await` around it? Playwright's async
/// `expect(x).to_have_text("a")` then only makes a coroutine, and the check never runs.
fn never_awaited(call: Node) -> bool {
    let mut n = call;
    while let Some(p) = n.parent() {
        match p.kind() {
            "await" | "lambda" => return false,
            "function_definition" => return p.child(0).is_some_and(|c| c.kind() == "async"),
            _ => n = p,
        }
    }
    false
}

impl<'a, 't> Py<'a, 't> {
    fn toks(&self, n: Node) -> Vec<String> {
        lang::tokens(n, self.src, LANG)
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

    fn uncollected(&self, def: Node, name: &str) -> Uncollected {
        let body = def.child_by_field_name("body").map(|b| self.toks(b)).unwrap_or_default();
        Uncollected { name: name.to_string(), body, line: line(def) }
    }

    fn class(
        &mut self,
        class: Node<'t>,
        decorators: &[Node<'t>],
        groups: &[String],
        inherited: Option<String>,
        unittest_bases: &HashSet<String>,
        out: &mut FileTests,
    ) {
        let src = self.src;
        let name = field_text(class, "name", src);
        let is_test_class = name.starts_with("Test")
            || class_is_unittest(class, src, unittest_bases)
            || has_base_and_tests(class, src);
        let Some(body) = class.child_by_field_name("body") else {
            return;
        };
        let mut skip = inherited.or_else(|| decorators.iter().find_map(|d| self.decorator_skip(*d)));
        // Skips that reach every test of the class from inside its body.
        let mut body_level: Option<String> = None;
        let mut methods: HashMap<String, (Vec<String>, Node<'t>)> = HashMap::new();
        let stmts = named_children(body);
        for st in &stmts {
            let (def, decs) = unwrap_decorated(*st);
            if def.kind() == "function_definition" {
                let m = field_text(def, "name", src);
                if !m.starts_with("test")
                    && let Some(b) = def.child_by_field_name("body") {
                        if body_level.is_none()
                            && (matches!(
                                m.as_str(),
                                "setUp" | "setUpClass" | "asyncSetUp" | "setup_method" | "setup_class"
                            ) || decs.iter().any(|d| is_autouse_fixture(*d, src)))
                        {
                            body_level = self.body_skip(b);
                        }
                        methods.insert(m, (param_names(def, src), b));
                    }
            }
            if def.kind() == "expression_statement" {
                for ch in named_children(def) {
                    if ch.kind() == "assignment"
                        && let (Some(l), Some(r)) = (ch.child_by_field_name("left"), ch.child_by_field_name("right"))
                    {
                        if text(l, src) == "pytestmark" && self.is_skip_mark(r) {
                            skip = Some(snippet(ch, src));
                        }
                        if text(l, src) == "__test__" && text(r, src) == "False" {
                            body_level = Some(NOT_COLLECTED.to_string());
                        }
                    }
                }
            }
        }
        let skip = skip.or(body_level);
        let mut path = groups.to_vec();
        path.push(name.clone());
        let live = last_definitions(&stmts, src);
        let removals = self.removals(&stmts);
        for (i, st) in stmts.iter().enumerate() {
            if !live[i] {
                continue;
            }
            let (def, decs) = unwrap_decorated(*st);
            match def.kind() {
                "function_definition" => {
                    let m = field_text(def, "name", src);
                    if m.starts_with("test") && is_test_class {
                        let mut t = self.test(def, &decs, &path, skip.clone(), &methods);
                        apply_removals(&mut t, i, &removals);
                        out.tests.push(t);
                    } else if m.to_ascii_lowercase().contains("test") {
                        let mut u = self.uncollected(def, &m);
                        u.name = format!("{}::{}", path.join("::"), m);
                        out.uncollected.push(u);
                    }
                }
                "class_definition" => {
                    self.class(def, &decs, &path, skip.clone(), unittest_bases, out);
                }
                _ => {}
            }
        }
    }

    fn test(
        &self,
        def: Node<'t>,
        decorators: &[Node<'t>],
        groups: &[String],
        inherited: Option<String>,
        methods: &HashMap<String, (Vec<String>, Node<'t>)>,
    ) -> TestCase {
        let src = self.src;
        let name = field_text(def, "name", src);
        let body = def.child_by_field_name("body").unwrap_or(def);
        let mut full = groups.join("::");
        if !full.is_empty() {
            full.push_str("::");
        }
        full.push_str(&name);

        let from_outside = inherited.is_some();
        let skip = inherited
            .or_else(|| decorators.iter().find_map(|d| self.decorator_skip(*d)))
            .or_else(|| self.body_skip(body));

        let (mut param, param_skips) = self.parametrize(decorators);

        let walker = Walker {
            py: self,
            methods,
            test_body: body,
            exc_vars: Default::default(),
            helper_locals: Default::default(),
        };
        let mut assertions = Vec::new();
        walker.walk(body, Ctx::default(), &mut assertions);
        let binds = plain_binds(body, src, |n| self.toks(n));
        crate::suite::flag_constant_subjects(&mut assertions, &binds, &|name| crate::suite::name_lines(body, src, name, &["identifier"]));
        if param.is_none() {
            param = self.loop_param(body, &mut assertions);
        }
        // The test's own locals come first, so they win over a helper's local of
        // the same name; a fixture parameter is never replaced by a helper's local.
        let mut locals = self.locals(body);
        let test_params = param_names(def, src);
        for (n, v) in walker.helper_locals.take() {
            if !test_params.contains(&n) && !locals.iter().any(|(k, _)| *k == n) {
                locals.push((n, v));
            }
        }

        // An `if` that can leave the test, placed before its first real check,
        // is a runtime skip. Decided by position, not by what earlier lines say.
        let first_check = assertions.iter().filter(|a| a.level >= 1).map(|a| a.line).min().unwrap_or(usize::MAX);
        let early = named_children(body).into_iter().find(|st| {
            st.kind() == "if_statement"
                && line(*st) < first_check
                && st.child_by_field_name("consequence").is_some_and(|c| self.leaves_test(c))
        });
        let early_return = early.map(line);
        // The one condition the test is skipped on, when nothing else skips it.
        let skip_decs: Vec<Node> = decorators.iter().copied().filter(|d| self.decorator_skip(*d).is_some()).collect();
        let skip_if = match (skip_decs.as_slice(), early) {
            _ if from_outside => None,
            ([d], None) => self.decorator_cond(*d).filter(|_| self.body_skip(body).is_none()),
            ([], Some(st)) => {
                // A condition on the test's own values (`if not rv.ok: return`) is not one a
                // marker could have: a marker reads module names before the test runs.
                let own: HashSet<String> = test_params.iter().cloned().chain(locals.iter().map(|(n, _)| n.clone())).collect();
                self.guard_cond(st, &own).filter(|_| self.body_skip_but(body, Some(st)).is_none())
            }
            _ => None,
        };

        let guarded = crate::suite::first_check_is_guarded(body, &assertions.iter().filter(|a| a.level > 0).map(|a| a.line).collect::<Vec<_>>());
        TestCase {
            file: self.path.to_string(),
            groups: groups.to_vec(),
            name,
            full,
            line: line(def),
            header: lang::first_line(def, src),
            body: self.toks(body),
            assertions,
            skip,
            todo: false,
            param,
            param_skips,
            early_return,
            locals,
            guarded,
            skip_if,
            removed_if: None,
        }
    }

    /// The condition a `skipif` / `skipIf` / `skipUnless` decorator skips the test on (see
    /// `skip_when`), written directly or through a module-level alias.
    fn decorator_cond(&self, dec: Node<'t>) -> Option<Vec<String>> {
        let expr = self.alias(named_children(dec).into_iter().next()?);
        if expr.kind() != "call" {
            return None;
        }
        let callee = nospace(text(self.alias(expr.child_by_field_name("function")?), self.src));
        // How many positional arguments the marker takes besides the condition: pytest's
        // `skipif(a, b)` skips when either holds, so it must have one condition only.
        let (negate, extra) = match callee.as_str() {
            c if c.ends_with("mark.skipif") => (false, 0),
            "unittest.skipIf" | "skipIf" => (false, 1),
            "unittest.skipUnless" | "skipUnless" => (true, 1),
            _ => return None,
        };
        let (pos, kw) = split_args(expr, self.src);
        if pos.len() > 1 + extra {
            return None;
        }
        let cond = pos.first().copied().or_else(|| kw.iter().find(|(k, _)| k == "condition").map(|(_, v)| *v))?;
        Some(self.skip_when(cond, negate))
    }

    /// The condition of `if cond: return` or `if cond: pytest.skip(...)`, an `if` with nothing
    /// else in it and no `elif` or `else`, when `cond` reads none of the names in `own`.
    fn guard_cond(&self, st: Node<'t>, own: &HashSet<String>) -> Option<Vec<String>> {
        if named_children(st).iter().any(|c| matches!(c.kind(), "elif_clause" | "else_clause")) {
            return None;
        }
        let cond = st.child_by_field_name("condition")?;
        if self.reads_any(cond, own) {
            return None;
        }
        let cons = st.child_by_field_name("consequence")?;
        let inner: Vec<Node> = named_children(cons).into_iter().filter(|c| c.kind() != "comment").collect();
        let leaves = match inner.as_slice() {
            [s] if s.kind() == "return_statement" => true,
            [s] if s.kind() == "expression_statement" => named_children(*s).first().is_some_and(|c| {
                c.kind() == "call"
                    && c.child_by_field_name("function").is_some_and(|f| nospace(text(f, self.src)) == "pytest.skip")
            }),
            _ => false,
        };
        if !leaves {
            return None;
        }
        Some(self.skip_when(cond, false))
    }

    /// Does the expression `n` read a variable named in `names` (not an attribute `x.name`)?
    fn reads_any(&self, n: Node, names: &HashSet<String>) -> bool {
        let mut stack = vec![n];
        while let Some(x) = stack.pop() {
            if x.kind() == "identifier" && names.contains(text(x, self.src)) {
                return true;
            }
            match x.kind() {
                "attribute" => stack.extend(x.child_by_field_name("object")),
                "keyword_argument" => stack.extend(x.child_by_field_name("value")),
                _ => stack.extend(named_children(x)),
            }
        }
        false
    }

    /// The tokens of the condition a test is skipped on: `cond`, or with `negate` its negation.
    /// A leading `not` is folded into one `not` token or none, so `skipUnless(x)`, `if not x:`
    /// and `skipif(not (x))` read alike.
    fn skip_when(&self, cond: Node, negate: bool) -> Vec<String> {
        let mut negate = negate;
        let mut n = unparen(cond);
        while n.kind() == "not_operator"
            && let Some(arg) = n.child_by_field_name("argument")
        {
            negate = !negate;
            n = unparen(arg);
        }
        let mut out = if negate { vec!["not".to_string()] } else { Vec::new() };
        out.extend(self.toks(n));
        out
    }

    /// The conditional removals among `stmts`, the statements of a module or a class, by the
    /// name they take away: `if cond: test_x = None` collects `test_x` only when `cond` is false.
    fn removals(&self, stmts: &[Node<'t>]) -> HashMap<String, Vec<Removal>> {
        let mut out: HashMap<String, Vec<Removal>> = HashMap::new();
        for (at, st) in stmts.iter().enumerate().filter(|(_, s)| matches!(s.kind(), "if_statement" | "try_statement")) {
            let plain_if = st.kind() == "if_statement"
                && !named_children(*st).iter().any(|c| matches!(c.kind(), "elif_clause" | "else_clause"));
            let direct: Vec<Node> = st.child_by_field_name("consequence").filter(|_| plain_if).map(named_children).unwrap_or_default();
            let cond = st.child_by_field_name("condition").map(|c| self.skip_when(c, false));
            // Every statement in its blocks, at any depth outside functions and classes.
            let mut stack = lang::children(*st);
            while let Some(n) = stack.pop() {
                if matches!(n.kind(), "function_definition" | "class_definition" | "decorated_definition") {
                    continue;
                }
                for name in taken_away(n, self.src).into_iter().filter(|n| n.starts_with("test")) {
                    let cond = cond.clone().filter(|_| direct.contains(&n));
                    out.entry(name.to_string()).or_default().push(Removal { at, text: lang::first_line(*st, self.src), cond });
                }
                stack.extend(lang::children(n));
            }
        }
        out
    }

    /// `name = value` assignments in a test body, outside nested functions.
    fn locals(&self, body: Node) -> Vec<(String, Vec<String>)> {
        let mut out: Vec<(String, Vec<String>)> = Vec::new();
        let mut stack = vec![body];
        while let Some(n) = stack.pop() {
            if n.kind() == "assignment"
                && let (Some(l), Some(r)) = (n.child_by_field_name("left"), n.child_by_field_name("right"))
                    && l.kind() == "identifier" {
                        let name = text(l, self.src).to_string();
                        if !out.iter().any(|(k, _)| *k == name) {
                            out.push((name, self.toks(r)));
                        }
                    }
            if matches!(n.kind(), "function_definition" | "class_definition" | "lambda") && n != body {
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

    /// Can running this block end the test: a `return` or a `pytest.skip(...)`,
    /// outside nested functions?
    fn leaves_test(&self, block: Node) -> bool {
        let mut stack = vec![block];
        while let Some(n) = stack.pop() {
            match n.kind() {
                "return_statement" => return true,
                "call" if n.child_by_field_name("function").is_some_and(|f| nospace(text(f, self.src)) == "pytest.skip") => {
                    return true;
                }
                "function_definition" | "class_definition" | "lambda" => continue,
                _ => {}
            }
            let mut c = n.walk();
            for ch in n.children(&mut c) {
                stack.push(ch);
            }
        }
        false
    }

    /// A module-level name bound to this identifier (`requires_db = pytest.mark.skipif(...)`).
    fn alias(&self, n: Node<'t>) -> Node<'t> {
        if n.kind() == "identifier" { self.assigns.get(text(n, self.src)).copied().unwrap_or(n) } else { n }
    }

    /// Is this decorator a skip, skipif, xfail or unittest skip marker, written
    /// directly or through a module-level alias?
    fn decorator_skip(&self, dec: Node<'t>) -> Option<String> {
        let src = self.src;
        let expr = self.alias(named_children(dec).into_iter().next()?);
        let callee = if expr.kind() == "call" { self.alias(expr.child_by_field_name("function")?) } else { expr };
        let callee = if callee.kind() == "call" { callee.child_by_field_name("function")? } else { callee };
        if is_skip_callee(&nospace(text(callee, src))) { Some(snippet(dec, src)) } else { None }
    }

    /// A `pytestmark` or `marks=` value that holds a skip or xfail mark, directly,
    /// in a list, or through a module-level alias.
    fn is_skip_mark(&self, n: Node<'t>) -> bool {
        let n = self.alias(unparen(n));
        if matches!(n.kind(), "list" | "tuple") {
            return named_children(n).iter().any(|c| c.kind() != "comment" && self.is_skip_mark(*c));
        }
        is_skip_marker_text(&nospace(text(n, self.src)))
    }

    fn body_skip(&self, body: Node) -> Option<String> {
        self.body_skip_but(body, None)
    }

    /// `body_skip`, leaving out the statement `but` (a guard read on its own).
    fn body_skip_but(&self, body: Node, but: Option<Node>) -> Option<String> {
        let mut stack = vec![body];
        let mut tested: Vec<Node> = Vec::new();
        while let Some(n) = stack.pop() {
            if Some(n) == but || tested.contains(&n) {
                continue;
            }
            // `with pytest.raises(pytest.skip.Exception): pytest.skip("x")` tests the skip
            // call: what it raises is caught, so the test runs on.
            if n.kind() == "with_statement" {
                tested.extend(self.outcome_under_test(n, true));
            }
            match n.kind() {
                "call" => {
                    if let Some(f) = n.child_by_field_name("function") {
                        let f = nospace(text(f, self.src));
                        if matches!(
                            f.as_str(),
                            "pytest.skip" | "pytest.xfail" | "self.skipTest" | "pytest.importorskip"
                        ) {
                            return Some(snippet(n, self.src));
                        }
                    }
                }
                "raise_statement" => {
                    let t = nospace(text(n, self.src));
                    if t.starts_with("raiseSkipTest") || t.contains(".SkipTest") {
                        return Some(snippet(n, self.src));
                    }
                }
                "function_definition" | "class_definition" => continue,
                _ => {}
            }
            let mut c = n.walk();
            for ch in n.children(&mut c) {
                stack.push(ch);
            }
        }
        None
    }

    /// The exceptions `with pytest.raises(E):` (or `self.assertRaises(E)`) expects, as written
    /// without spaces: pytest's or unittest's own helper only.
    fn raises_expected(&self, with: Node<'t>) -> Vec<String> {
        let mut items = Vec::new();
        let mut stack = vec![with];
        while let Some(n) = stack.pop() {
            match n.kind() {
                "with_item" => items.extend(n.child_by_field_name("value")),
                "block" => {}
                _ => stack.extend(lang::children(n)),
            }
        }
        let mut caught = Vec::new();
        for v in items {
            let v = if v.kind() == "as_pattern" { named_children(v).into_iter().next().unwrap_or(v) } else { v };
            if v.kind() == "call" && self.real_raises(v) && self.raises(v, None, v).is_some_and(|a| a.family == "raises") {
                caught.extend(split_args(v, self.src).0.first().map(|e| nospace(text(*e, self.src))));
            }
        }
        caught
    }

    /// Is this `raises` call pytest's or unittest's own (`pytest.raises`, `raises` imported
    /// from pytest, `self.assertRaises`)? A stand-in of the same name may catch nothing.
    fn real_raises(&self, call: Node) -> bool {
        let Some(f) = call.child_by_field_name("function").map(|f| nospace(text(f, self.src))) else { return false };
        f.starts_with("self.assert") || f.split('.').next().is_some_and(|root| self.from_pytest.contains(root))
    }

    /// The last statement of the block of `with pytest.raises(E):`, when it only calls
    /// `pytest.skip`, `pytest.xfail` or `pytest.fail` and `E` is a pytest outcome: the code
    /// under test, not a skip or a check. With `exact`, `E` must catch what that call raises
    /// (else the test still stops there); without, any pytest outcome will do. Only the last
    /// statement: what follows the call in the block never runs.
    fn outcome_under_test(&self, with: Node<'t>, exact: bool) -> Option<Node<'t>> {
        let st = named_children(with.child_by_field_name("body")?).into_iter().rfind(|c| c.kind() != "comment")?;
        let kids: Vec<Node> = named_children(st).into_iter().filter(|c| c.kind() != "comment").collect();
        let [call] = kids.as_slice() else { return None };
        if st.kind() != "expression_statement" || call.kind() != "call" {
            return None;
        }
        let f = nospace(text(call.child_by_field_name("function")?, self.src));
        let outcome = f.strip_prefix("pytest.").filter(|o| matches!(*o, "skip" | "xfail" | "fail"))?;
        self.raises_expected(with).iter().any(|e| self.catches_outcome(e, exact.then_some(outcome))).then_some(st)
    }

    /// Does the expected exception `e` (a name, a dotted path or a tuple, without spaces) catch
    /// what `pytest.<outcome>(...)` raises, for `outcome` `skip`, `xfail` or `fail`, or for any
    /// of them when `None`? Only pytest's own classes count (see `from_pytest`), and
    /// `BaseException`: a local class named `Skipped` catches nothing pytest raises.
    fn catches_outcome(&self, e: &str, outcome: Option<&str>) -> bool {
        e.trim_matches(|c| c == '(' || c == ')').split(',').filter(|p| !p.is_empty()).any(|p| {
            if p == "BaseException" {
                return true;
            }
            let parts: Vec<&str> = p.split('.').collect();
            if !parts.first().is_some_and(|root| self.from_pytest.contains(*root)) {
                return false;
            }
            let class = match parts.as_slice() {
                [.., "skip", "Exception"] => "Skipped",
                [.., "xfail", "Exception"] => "XFailed",
                [.., "fail", "Exception"] => "Failed",
                [.., last] => *last,
                [] => return false,
            };
            // `XFailed` is a subclass of `Failed`, so `Failed` also catches `pytest.xfail`.
            match (class, outcome) {
                ("OutcomeException", _) => true,
                (_, None) => matches!(class, "Skipped" | "XFailed" | "Failed"),
                ("Skipped", Some("skip")) | ("XFailed", Some("xfail")) | ("Failed", Some("xfail" | "fail")) => true,
                _ => false,
            }
        })
    }

    fn resolve(&self, n: Node<'t>, scope: Option<Node<'t>>) -> Node<'t> {
        if n.kind() != "identifier" {
            return n;
        }
        let name = text(n, self.src);
        if let Some(scope) = scope {
            let mut stack = vec![scope];
            while let Some(s) = stack.pop() {
                if s.kind() == "assignment"
                    && s.child_by_field_name("left").is_some_and(|l| text(l, self.src) == name)
                    && let Some(r) = s.child_by_field_name("right") {
                        return r;
                    }
                if s.kind() == "function_definition" && s != scope {
                    continue;
                }
                let mut c = s.walk();
                for ch in s.children(&mut c) {
                    stack.push(ch);
                }
            }
        }
        self.assigns.get(name).copied().unwrap_or(n)
    }

    /// The rows of a literal table, and for each row whether it is marked skip or
    /// xfail: `pytest.param(..., marks=pytest.mark.skip)`, or the old
    /// `pytest.mark.xfail(...)(case)`, whose values are those of `case`.
    fn rows(&self, table: Node<'t>, n_names: usize) -> Option<Table> {
        let table = unparen(table);
        if !matches!(table.kind(), "list" | "tuple" | "set") {
            return None;
        }
        let mut rows = Vec::new();
        let mut skipped = Vec::new();
        let mut src = Vec::new();
        for el in named_children(table) {
            if el.kind() == "comment" {
                continue;
            }
            src.push((line(el), snippet(el, self.src)));
            let (el, mut skip) = match self.old_style_mark(el) {
                Some(case) => (case, true),
                None => (el, false),
            };
            let is_param = el.kind() == "call"
                && el.child_by_field_name("function").is_some_and(|f| nospace(text(f, self.src)).ends_with("param"));
            let vals: Vec<Node> = if is_param {
                let (pos, kw) = split_args(el, self.src);
                skip |= kw.iter().any(|(k, v)| k == "marks" && self.is_skip_mark(*v));
                pos
            } else if n_names > 1 && matches!(el.kind(), "tuple" | "list") {
                named_children(el).into_iter().filter(|c| c.kind() != "comment").collect()
            } else if n_names == 1 {
                vec![el]
            } else {
                return None;
            };
            if n_names == 1 && is_param {
                rows.push(Row::Positional(vals.first().map(|v| vec![self.toks(*v)]).unwrap_or_default()));
            } else {
                rows.push(Row::Positional(vals.iter().map(|v| self.toks(*v)).collect()));
            }
            skipped.push(skip);
        }
        Some((rows, skipped, src))
    }

    /// `pytest.mark.skipif(...)(case)` or `pytest.mark.xfail(...)(case)`: the case.
    fn old_style_mark(&self, el: Node<'t>) -> Option<Node<'t>> {
        let mark = el.child_by_field_name("function").filter(|f| el.kind() == "call" && f.kind() == "call")?;
        let callee = nospace(text(mark.child_by_field_name("function")?, self.src));
        if !is_skip_marker_text(&callee) {
            return None;
        }
        match split_args(el, self.src).0.as_slice() {
            [case] => Some(*case),
            _ => None,
        }
    }

    fn parametrize(&self, decorators: &[Node<'t>]) -> (Option<Param>, usize) {
        let mut marks: Vec<Param> = Vec::new();
        let mut skips = 0;
        for d in decorators {
            let Some(expr) = named_children(*d).into_iter().next() else { continue };
            if expr.kind() != "call" {
                continue;
            }
            let Some(f) = expr.child_by_field_name("function") else { continue };
            if !nospace(text(f, self.src)).ends_with("mark.parametrize") {
                continue;
            }
            let (pos, kw) = split_args(expr, self.src);
            let argnames = pos.first().copied().or_else(|| kw.iter().find(|(k, _)| k == "argnames").map(|(_, v)| *v));
            let argvalues = pos.get(1).copied().or_else(|| kw.iter().find(|(k, _)| k == "argvalues").map(|(_, v)| *v));
            let (Some(an), Some(av)) = (argnames, argvalues) else { continue };
            let mut these = Vec::new();
            if an.kind() == "string" {
                let raw = lang::tokens(an, self.src, LANG).concat();
                let raw = raw.trim_start_matches("S:");
                these.extend(raw.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()));
            } else {
                for s in named_children(an) {
                    if s.kind() == "string" {
                        let t = lang::tokens(s, self.src, LANG).concat();
                        these.push(t.trim_start_matches("S:").to_string());
                    }
                }
            }
            let av = self.resolve(av, None);
            let t = nospace(text(av, self.src));
            // Count every skip or xfail mark in the table, in any syntax: the old
            // `pytest.mark.skipif(...)(case)` and `pytest.param(..., marks=...)` alike.
            skips += t.matches("mark.skip").count() + t.matches("mark.xfail").count();
            let rows = self.rows(av, these.len());
            let (rows, row_skipped, row_src) = rows.map_or((None, Vec::new(), Vec::new()), |(r, s, l)| (Some(r), s, l));
            marks.push(Param { names: these, rows, row_skipped, row_src, table: self.toks(av), axes: Vec::new() });
        }
        if marks.len() <= 1 {
            return (marks.pop(), skips);
        }
        // Stacked marks run every combination of their values.
        let names = marks.iter().flat_map(|m| m.names.clone()).collect();
        let table = marks.iter().flat_map(|m| m.table.clone()).collect();
        let (rows, row_skipped) = match combinations(&marks) {
            Some((r, s)) => (Some(r), s),
            None => (None, Vec::new()),
        };
        (Some(Param { names, rows, row_skipped, row_src: Vec::new(), table, axes: marks }), skips)
    }

    /// The first `for` loop of the test that holds a check, as a parameter table. Not one when
    /// the rows written are not the rows that run: a list cut by code (`cases[:1]`, `filter`,
    /// an `if` in a comprehension), a named literal list that code changes, or a loop that
    /// assigns to its own names (`want = total(items)`). A `break` or `return` that every pass
    /// reaches leaves the first row only; a check that a conditional `break`, `continue` or
    /// `return` can skip is marked as such (`Guard::Skip`).
    fn loop_param(&self, body: Node<'t>, assertions: &mut [Assertion]) -> Option<Param> {
        // Every `for` loop that holds a check; the first one met is the table.
        let mut loops = Vec::new();
        let mut stack = vec![body];
        while let Some(n) = stack.pop() {
            if n.kind() == "for_statement" && n.child_by_field_name("body").is_some_and(|b| has_assertion_syntax(b, self.src)) {
                loops.push(n);
            }
            if matches!(n.kind(), "function_definition" | "class_definition") && n != body {
                continue;
            }
            let mut c = n.walk();
            for ch in n.children(&mut c) {
                stack.push(ch);
            }
        }
        let n = *loops.first()?;
        let left = n.child_by_field_name("left")?;
        let right = n.child_by_field_name("right")?;
        let mut names = Vec::new();
        let mut st = vec![left];
        while let Some(x) = st.pop() {
            if x.kind() == "identifier" {
                names.push(text(x, self.src).to_string());
            }
            let mut c = x.walk();
            for ch in x.children(&mut c) {
                st.push(ch);
            }
        }
        names.reverse();
        let table = self.resolve(right, Some(body));
        let pass = n.child_by_field_name("body")?;
        let fixed = self.fixed_list(right, body);
        let named_literal = unparen(right).kind() == "identifier" && matches!(unparen(table).kind(), "list" | "tuple" | "set");
        // A parameter of the test (a fixture) of that name is not the module's list.
        let fixture = named_literal && body.parent().is_some_and(|d| param_names(d, self.src).iter().any(|p| p == text(unparen(right), self.src)));
        if (named_literal && !fixed) || fixture || cuts_rows(table, self.src) || rebinds(pass, &names, self.src) {
            return None;
        }
        let (mut rows, mut row_skipped, row_src) =
            self.rows(table, names.len()).map_or((None, Vec::new(), Vec::new()), |(r, s, l)| (Some(r), s, l));
        // The rows are compared one by one only for the one loop of the test, over a
        // literal list written in the test or once at module level and never changed.
        let row_src = if loops.len() == 1 && fixed { row_src } else { Vec::new() };
        let lines = line(n)..=n.end_position().row + 1;
        // Over data that is not a literal list, a `continue` filters it as the test means to.
        let exits = if rows.is_some() { exits(pass, self.src) } else { Vec::new() };
        for (exit, stops, always) in exits {
            let at = line(exit);
            if stops && always {
                // Only the first row runs; `row_src` keeps every row written (see
                // `analyze::stops_after_first_row`).
                if let Some(r) = rows.as_mut() {
                    r.truncate(1);
                }
                row_skipped.truncate(1);
            } else if !always {
                let skipped = assertions.iter_mut().filter(|a| a.guard.is_none() && lines.contains(&a.line) && (stops || a.line > at));
                for a in skipped {
                    a.guard = Some((crate::suite::Guard::Skip, at));
                }
            }
        }
        Some(Param { names, rows, row_skipped, row_src, table: self.toks(table), axes: Vec::new() })
    }

    /// Is the iterable of a loop in the test `body` a literal list, or a name
    /// assigned once (in the test, or else in the file) that no code changes?
    fn fixed_list(&self, right: Node<'t>, body: Node<'t>) -> bool {
        let r = unparen(right);
        if matches!(r.kind(), "list" | "tuple" | "set") {
            return true;
        }
        if r.kind() != "identifier" {
            return false;
        }
        let name = text(r, self.src);
        let fixed = |scope: &str| assignments(scope, name) == 1 && !mutated(scope, name) && !aliased(scope, name, self.helpers.keys());
        let in_test = squeeze(text(body, self.src));
        if assignments(&in_test, name) > 0 {
            return fixed(&in_test);
        }
        let mut known = self.module_fixed.borrow_mut();
        *known.entry(name.to_string()).or_insert_with(|| fixed(self.flat.get_or_init(|| squeeze(self.src))))
    }

    /// Build an assertion. For symmetric checks the literal side becomes `expected`.
    fn mk(&self, family: &str, level: u8, subject: Option<Node>, expected: &[Node], symmetric: bool, at: Node) -> Assertion {
        let (mut s, mut e) = (subject, expected.to_vec());
        if symmetric && e.len() == 1
            && let Some(sn) = s
                && is_literal(sn) && !is_literal(e[0]) {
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
            text: snippet(at, self.src),
            line: line(at),
            loose_subject: false,
            guard: None,
        };
        if family == "eq" || family == "not_eq" {
            if !a.subject.is_empty() && a.subject == a.expected {
                a.level = 0;
                a.note = Some("compares a value with itself".into());
            } else if let (Some(sn), Some(en)) = (s, e.first())
                && is_literal(sn) && is_literal(*en) {
                    // Equal constants (`1 == 1.0`) always pass `==`; different ones
                    // (`"a" == "b"`) always fail it, so that check keeps its level.
                    let same = const_number(&a.subject).is_some_and(|x| const_number(&a.expected) == Some(x));
                    if same == (family == "eq") {
                        a.level = 0;
                        a.note = Some("compares two constants".into());
                    }
                }
            if family == "eq" && a.level > 2
                && let Some(sn) = s {
                    let sn = unparen(sn);
                    if sn.kind() == "call" {
                        let f = sn.child_by_field_name("function").map(|f| text(f, self.src)).unwrap_or("");
                        if matches!(f, "len" | "type" | "bool") {
                            a.level = 2;
                            a.note = Some(format!("checks only {f}() of the value"));
                        }
                    }
                }
        }
        a
    }

    fn constant(&self, n: Node, at: Node, negate: bool) -> Assertion {
        let truthy = literal_truthy(n, self.src) != negate;
        let mut a = self.mk(if truthy { "always" } else { "fail" }, if truthy { 0 } else { 3 }, Some(n), &[], false, at);
        if truthy {
            a.note = Some("always true".into());
        }
        a
    }

    /// The checks inside one `assert <cond>` statement.
    fn condition(&self, cond: Node, at: Node) -> Vec<Assertion> {
        let cond = unparen(cond);
        let src = self.src;
        match cond.kind() {
            "boolean_operator" => {
                let op = cond.child_by_field_name("operator").map(|o| text(o, src)).unwrap_or("");
                let l = cond.child_by_field_name("left");
                let r = cond.child_by_field_name("right");
                if op == "and" {
                    // `a and b and c ...` nests one level per term: take the terms left to
                    // right with a loop, so the checks found so far are not copied once per level.
                    let mut v = Vec::new();
                    let mut sides: Vec<Node> = [r, l].into_iter().flatten().collect();
                    while let Some(side) = sides.pop() {
                        let s = unparen(side);
                        if s.kind() == "boolean_operator"
                            && s.child_by_field_name("operator").is_some_and(|o| text(o, src) == "and")
                        {
                            sides.extend([s.child_by_field_name("right"), s.child_by_field_name("left")].into_iter().flatten());
                            continue;
                        }
                        v.extend(self.condition(side, at));
                    }
                    return v;
                }
                let always = [l, r].into_iter().flatten().any(|s| is_literal(unparen(s)) && literal_truthy(unparen(s), src));
                if always {
                    let mut a = self.mk("always", 0, Some(cond), &[], false, at);
                    a.note = Some("`or` with a true constant is always true".into());
                    return vec![a];
                }
                vec![self.mk("truthy", 1, Some(cond), &[], false, at)]
            }
            "not_operator" => {
                let arg = cond.child_by_field_name("argument").map(unparen).unwrap_or(cond);
                if is_literal(arg) {
                    return vec![self.constant(arg, at, true)];
                }
                vec![self.mk("falsy", 1, Some(arg), &[], false, at)]
            }
            "comparison_operator" => self.comparison(cond, at),
            "call" => {
                let f = cond.child_by_field_name("function").map(|f| nospace(text(f, src))).unwrap_or_default();
                let (pos, _) = split_args(cond, src);
                match f.as_str() {
                    "isinstance" => vec![self.mk("instance", 2, pos.first().copied(), &pos[1.min(pos.len())..], false, at)],
                    "re.match" | "re.search" | "re.fullmatch" if pos.len() >= 2 => {
                        vec![self.mk("match", 2, Some(pos[1]), &pos[..1], false, at)]
                    }
                    "all" | "any" => vec![self.mk(&f, 2, Some(cond), &[], false, at)],
                    _ if f.ends_with(".startswith") || f.ends_with(".endswith") => {
                        let obj = cond
                            .child_by_field_name("function")
                            .and_then(|fx| fx.child_by_field_name("object"));
                        vec![self.mk("match", 2, obj, &pos, false, at)]
                    }
                    _ => vec![self.mk("truthy", 1, Some(cond), &[], false, at)],
                }
            }
            "tuple" if !named_children(cond).is_empty() => {
                let mut a = self.mk("always", 0, Some(cond), &[], false, at);
                a.note = Some("a non-empty tuple is always true".into());
                vec![a]
            }
            _ if is_literal(cond) => vec![self.constant(cond, at, false)],
            _ => vec![self.mk("truthy", 1, Some(cond), &[], false, at)],
        }
    }

    fn comparison(&self, cond: Node, at: Node) -> Vec<Assertion> {
        let src = self.src;
        let mut operands = Vec::new();
        let mut ops = Vec::new();
        for ch in lang::children(cond) {
            let k = ch.kind();
            if matches!(k, "==" | "!=" | "<" | "<=" | ">" | ">=" | "in" | "not in" | "is" | "is not" | "<>") {
                ops.push(k.to_string());
            } else if ch.is_named() && k != "comment" {
                operands.push(ch);
            }
        }
        if operands.len() < 2 || ops.is_empty() {
            return vec![self.mk("truthy", 1, Some(cond), &[], false, at)];
        }
        let (l, r) = (operands[0], operands[1]);
        // `assert (total > 0) == True` checks only what the predicate checks.
        if ops.len() == 1 && matches!(ops[0].as_str(), "==" | "is") {
            let is_bool = |n: Node| matches!(unparen(n).kind(), "true" | "false");
            let is_pred =
                |n: Node| matches!(unparen(n).kind(), "comparison_operator" | "not_operator" | "boolean_operator");
            let pair = if is_bool(r) && is_pred(l) {
                Some((r, l))
            } else if is_bool(l) && is_pred(r) {
                Some((l, r))
            } else {
                None
            };
            if let Some((b, pred)) = pair {
                let pred = unparen(pred);
                if unparen(b).kind() == "true" {
                    return self.condition(pred, at);
                }
                // `== False`: the predicate must not hold, as in `assert not (...)`.
                if pred.kind() == "not_operator"
                    && let Some(arg) = pred.child_by_field_name("argument")
                {
                    return self.condition(arg, at);
                }
                return vec![self.mk("falsy", 1, Some(pred), &[], false, at)];
            }
        }
        let is_approx = |n: Node| {
            let n = unparen(n);
            n.kind() == "call"
                && n.child_by_field_name("function")
                    .is_some_and(|f| matches!(nospace(text(f, src)).as_str(), "pytest.approx" | "approx"))
        };
        let a = match ops[0].as_str() {
            "==" => {
                if is_approx(r) || is_approx(l) {
                    let (subj, ap) = if is_approx(r) { (l, r) } else { (r, l) };
                    let (pos, kw) = split_args(unparen(ap), src);
                    let mut exp: Vec<Node> = pos;
                    exp.extend(kw.iter().map(|(_, v)| *v));
                    self.mk("close", 3, Some(subj), &exp, false, at)
                } else if is_any(l, src) || is_any(r, src) {
                    let (subj, any) = if is_any(r, src) { (l, r) } else { (r, l) };
                    let mut a = self.mk("eq", 3, Some(subj), &[any], true, at);
                    a.level = 0;
                    a.note = Some(ANY_NOTE.into());
                    a
                } else {
                    self.mk("eq", 3, Some(l), &[r], true, at)
                }
            }
            "!=" | "<>" => self.mk("not_eq", 1, Some(l), &[r], true, at),
            "is" => {
                if unparen(r).kind() == "none" {
                    self.mk("none", 3, Some(l), &[], false, at)
                } else {
                    self.mk("eq", 3, Some(l), &[r], true, at)
                }
            }
            "is not" => {
                if unparen(r).kind() == "none" {
                    if is_literal(l) {
                        self.constant(l, at, false)
                    } else {
                        self.mk("not_none", 1, Some(l), &[], false, at)
                    }
                } else {
                    self.mk("not_eq", 1, Some(l), &[r], true, at)
                }
            }
            "in" => self.mk("contains", 2, Some(r), &[l], false, at),
            "not in" => self.mk("not_contains", 1, Some(r), &[l], false, at),
            op => {
                let fam = match op {
                    "<" => "lt",
                    "<=" => "le",
                    ">" => "gt",
                    _ => "ge",
                };
                self.mk(fam, 2, Some(l), &[r], false, at)
            }
        };
        vec![a]
    }

    /// Exception checks: `pytest.raises`, `self.assertRaises` and friends.
    /// `block` holds the tokens of the `with` body for the block form; the call
    /// form (`assertRaises(E, f, x)`) takes the call it makes as subject.
    fn raises(&self, call: Node, block: Option<Vec<String>>, at: Node) -> Option<Assertion> {
        let f = nospace(text(call.child_by_field_name("function")?, self.src));
        let short = f.trim_start_matches("self.").trim_start_matches("pytest.");
        let (regex_variant, base) = match short {
            "raises" | "assertRaises" => (false, "raises"),
            "assertRaisesRegex" | "assertRaisesRegexp" | "assertRaisesMessage" => (true, "raises"),
            "warns" | "assertWarns" => (false, "warns"),
            "assertWarnsRegex" | "assertWarnsMessage" => (true, "warns"),
            "assertLogs" => (false, "logs"),
            _ => return None,
        };
        let (pos, kw) = split_args(call, self.src);
        let exc = pos.first().copied();
        let exc_text = exc.map(|e| nospace(text(e, self.src))).unwrap_or_default();
        // `pytest.warns(None)` was the old spelling of "any warning" (pytest 8 removed
        // it in favour of `pytest.warns()`), so it is as broad as no argument.
        let broad = matches!(exc_text.as_str(), "Exception" | "BaseException" | "builtins.Exception" | "object" | "" | "None" | "Warning");
        let has_match = regex_variant || kw.iter().any(|(k, _)| k == "match" || k == "expected_regex");
        let level = if base == "logs" {
            2
        } else {
            match (broad, has_match) {
                (false, true) => 3,
                (false, false) | (true, true) => 2,
                (true, false) => 1,
            }
        };
        let mut expected: Vec<Node> = exc.into_iter().collect();
        if regex_variant {
            expected.extend(pos.get(1).copied());
        }
        expected.extend(kw.iter().filter(|(k, _)| k == "match" || k == "expected_regex").map(|(_, v)| *v));
        let mut a = self.mk(base, level, None, &expected, false, at);
        a.subject = match block {
            Some(b) => b,
            None => self.call_form_subject(&pos, &kw, if regex_variant { 2 } else { 1 }),
        };
        Some(a)
    }

    /// `assertRaises(E, f, x)` runs `f(x)`: its subject is `f ( x )`, the tokens the
    /// block of `with pytest.raises(E): f(x)` has, so both forms compare alike.
    /// `from` is where the callable sits (after the regex of the `*Regex` variants).
    fn call_form_subject(&self, pos: &[Node], kw: &[(String, Node)], from: usize) -> Vec<String> {
        let Some(f) = pos.get(from).map(|f| unparen(*f)) else {
            return Vec::new();
        };
        let args = &pos[from + 1..];
        let kwargs: Vec<&(String, Node)> =
            kw.iter().filter(|(k, _)| !matches!(k.as_str(), "match" | "msg" | "expected_regex")).collect();
        // `lambda: f(x)` called with no arguments runs `f(x)`.
        if f.kind() == "lambda"
            && f.child_by_field_name("parameters").is_none()
            && args.is_empty()
            && kwargs.is_empty()
            && let Some(body) = f.child_by_field_name("body")
        {
            return self.toks(body);
        }
        let mut out = self.toks(f);
        out.push("(".to_string());
        out.extend(self.toks_list(args));
        for (k, v) in kwargs {
            if out.last().is_some_and(|t| t != "(") {
                out.push(",".to_string());
            }
            out.push(k.clone());
            out.push("=".to_string());
            out.extend(self.toks(*v));
        }
        out.push(")".to_string());
        out
    }
}

struct Walker<'w, 'a, 't> {
    py: &'w Py<'a, 't>,
    methods: &'w HashMap<String, (Vec<String>, Node<'t>)>,
    test_body: Node<'t>,
    /// Names bound by `with pytest.raises(E) as name`: checks on them are part
    /// of the exception check.
    exc_vars: std::cell::RefCell<Vec<String>>,
    /// Local assignments of the helpers inlined into this test, with the
    /// helper's parameters replaced by the call's arguments. Inlined checks
    /// name these locals, so they resolve the way the test's own locals do.
    helper_locals: std::cell::RefCell<Vec<(String, Vec<String>)>>,
}

impl<'w, 'a, 't> Walker<'w, 'a, 't> {
    fn src(&self) -> &'a str {
        self.py.src
    }

    /// The iterable of a loop is empty: as written (`[]`, `range(0)`), or a name bound once,
    /// in the test or at module level, to such a value that no code changes (`CASES = []`).
    fn empty_loop(&self, right: Node<'t>) -> bool {
        let src = self.src();
        if empty_iterable(right, src) {
            return true;
        }
        let right = unparen(right);
        if right.kind() != "identifier" || !empty_iterable(self.py.resolve(right, Some(self.test_body)), src) {
            return false;
        }
        let name = text(right, src);
        // A parameter of the test (a fixture) of that name is not the module's list.
        let param = self.test_body.parent().and_then(|f| f.child_by_field_name("parameters")).is_some_and(|p| {
            let mut stack = vec![p];
            while let Some(x) = stack.pop() {
                if x.kind() == "identifier" && text(x, src) == name {
                    return true;
                }
                stack.extend(named_children(x));
            }
            false
        });
        !param && self.py.fixed_list(right, self.test_body)
    }

    fn walk(&self, node: Node<'t>, ctx: Ctx, out: &mut Vec<Assertion>) {
        let src = self.src();
        match node.kind() {
            "assert_statement" => {
                if let Some(cond) = named_children(node).into_iter().find(|c| c.kind() != "comment") {
                    for mut a in self.py.condition(cond, node) {
                        self.tag_exc_detail(&mut a);
                        a.apply_ctx(&ctx);
                        out.push(a);
                    }
                }
            }
            "block" | "module" => {
                let mut c = ctx;
                let mut jumped = None;
                for st in named_children(node) {
                    let before = out.len();
                    self.walk(st, c, out);
                    if matches!(st.kind(), "return_statement" | "raise_statement") || self.always_exits(st) {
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
                // Checks that a `break` or `continue` cut off, not a `return`.
                for a in out.iter_mut().skip(jumped.unwrap_or(usize::MAX)) {
                    if a.note.as_deref() == Some("after an unconditional return") {
                        a.note = Some("after an unconditional `break` or `continue`".to_string());
                    }
                }
            }
            "if_statement" => {
                let cond = node.child_by_field_name("condition");
                let (f, t) = cond.map(|c| self.const_bool(c)).unwrap_or((false, false));
                let mut branches = Vec::new();
                if let Some(cons) = node.child_by_field_name("consequence") {
                    let mut v = Vec::new();
                    self.walk(cons, Ctx { dead: ctx.dead || f, ..ctx }, &mut v);
                    branches.push((v, contains_kind(cons, &["raise_statement"])));
                }
                for alt in named_children(node) {
                    if matches!(alt.kind(), "elif_clause" | "else_clause") {
                        let mut v = Vec::new();
                        self.walk(alt, Ctx { dead: ctx.dead || t, ..ctx }, &mut v);
                        branches.push((v, contains_kind(alt, &["raise_statement"])));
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
            "for_statement" if node.child_by_field_name("right").is_some_and(|r| self.empty_loop(r)) => {
                // `for _ in []:` never runs its body.
                for ch in named_children(node) {
                    self.walk(ch, Ctx { dead: true, ..ctx }, out);
                }
            }
            "try_statement" => {
                let parts = named_children(node);
                // `try: f() / except E: pass / else: raise AssertionError(...)` is the old
                // way to write `with pytest.raises(E): f()`: read it as that check.
                if let Some(a) = self.expected_exception(node, &parts) {
                    let mut a = a;
                    a.apply_ctx(&ctx);
                    out.push(a);
                    for p in parts {
                        if p.kind() != "else_clause" {
                            self.walk(p, Ctx { swallow: false, ..ctx }, out);
                        }
                    }
                    return;
                }
                let swallow = parts.iter().any(|p| {
                    p.kind() == "except_clause"
                        && self.catches_assertion(*p)
                        && !contains_kind(*p, &["raise_statement"])
                        && !self.handler_checks(*p)
                });
                // `finally: return` throws away whatever the rest of the `try` raised.
                let fin_returns = parts.iter().any(|p| p.kind() == "finally_clause" && returns_here(*p));
                for p in parts {
                    if p.kind() == "block" {
                        self.walk(p, Ctx { swallow: ctx.swallow || swallow || fin_returns, ..ctx }, out);
                    } else if p.kind() == "finally_clause" {
                        self.walk(p, ctx, out);
                    } else {
                        self.walk(p, Ctx { swallow: ctx.swallow || fin_returns, ..ctx }, out);
                    }
                }
            }
            "with_statement" => {
                let block = node.child_by_field_name("body");
                let block_toks = block.map(|b| self.py.toks(b)).unwrap_or_default();
                let mut inner = ctx;
                let mut items = Vec::new();
                let mut st = vec![node];
                while let Some(n) = st.pop() {
                    if n.kind() == "with_item" {
                        if let Some(v) = n.child_by_field_name("value") {
                            items.push(v);
                        }
                        continue;
                    }
                    if n.kind() == "block" {
                        continue;
                    }
                    let mut c = n.walk();
                    for ch in n.children(&mut c) {
                        st.push(ch);
                    }
                }
                for v in items {
                    // `with pytest.raises(E) as excinfo:` remembers `excinfo`.
                    let alias = if v.kind() == "as_pattern" {
                        named_children(v).into_iter().nth(1).map(|n| {
                            let t = text(n, src);
                            t.trim_start_matches("as").trim().to_string()
                        })
                    } else {
                        None
                    };
                    let v = if v.kind() == "as_pattern" { named_children(v).into_iter().next().unwrap_or(v) } else { v };
                    if v.kind() != "call" {
                        continue;
                    }
                    if let Some(mut a) = self.py.raises(v, Some(block_toks.clone()), v) {
                        a.loose_subject = true;
                        a.apply_ctx(&ctx);
                        if let Some(name) = alias.filter(|n| !n.is_empty()) {
                            self.exc_vars.borrow_mut().push(name);
                        }
                        out.push(a);
                        continue;
                    }
                    let f = v.child_by_field_name("function").map(|f| nospace(text(f, src))).unwrap_or_default();
                    if f.ends_with("suppress") {
                        let t = nospace(text(v, src));
                        if t.contains("AssertionError") || t.contains("(Exception") || t.contains("BaseException") {
                            inner.swallow = true;
                        }
                    }
                }
                if let Some(b) = block {
                    let start = out.len();
                    self.walk(b, inner, out);
                    // `pytest.fail(...)` ending a `pytest.raises` block is the code under test.
                    if let Some(st) = self.py.outcome_under_test(node, false) {
                        let new = out.split_off(start.min(out.len()));
                        out.extend(new.into_iter().filter(|a| !(a.family == "fail" && a.line == line(st))));
                    }
                }
            }
            "raise_statement" => {
                let t = nospace(text(node, src));
                if t.starts_with("raiseAssertionError") || t.starts_with("raisepytest.fail") {
                    let mut a = self.py.mk("fail", 3, None, &[], false, node);
                    a.expected = self.py.toks(node);
                    a.apply_ctx(&ctx);
                    out.push(a);
                }
            }
            "expression_statement" => {
                for ch in named_children(node) {
                    self.expr(ch, ctx, out);
                }
            }
            "function_definition" => {
                let name = field_text(node, "name", src);
                let body = node.child_by_field_name("body");
                let calls = self.call_count(&name);
                if let Some(b) = body {
                    self.walk(b, Ctx { uncalled: ctx.uncalled || calls == 0, ..ctx }, out);
                }
            }
            "decorated_definition" => {
                if let Some(d) = node.child_by_field_name("definition") {
                    self.walk(d, ctx, out);
                }
            }
            "class_definition" | "comment" => {}
            _ => {
                for ch in named_children(node) {
                    self.walk(ch, ctx, out);
                }
            }
        }
    }

    fn expr(&self, node: Node<'t>, ctx: Ctx, out: &mut Vec<Assertion>) {
        match node.kind() {
            "call" => {
                if let Some(mut v) = self.call(node, ctx) {
                    for a in &mut v {
                        self.tag_exc_detail(a);
                    }
                    out.extend(v);
                    return;
                }
                for ch in named_children(node) {
                    self.expr(ch, ctx, out);
                }
            }
            "lambda" | "string" | "identifier" => {}
            _ => {
                for ch in named_children(node) {
                    self.expr(ch, ctx, out);
                }
            }
        }
    }

    fn call_count(&self, name: &str) -> usize {
        let mut cache = self.py.body_names.borrow_mut();
        let names = cache.entry(self.test_body.id()).or_insert_with(|| {
            let toks = self.py.toks(self.test_body);
            let mut names = NameCounts::new();
            for (i, t) in toks.iter().enumerate() {
                let e = names.entry(t.clone()).or_default();
                e.0 += usize::from(toks.get(i + 1).is_some_and(|x| x == "("));
                e.1 += 1;
            }
            names
        });
        let (n, total) = names.get(name).copied().unwrap_or((0, 0));
        // The `def name(` itself is one of them.
        n.saturating_sub(1) + total.saturating_sub(n.max(1)).min(1)
    }

    fn const_bool(&self, cond: Node) -> (bool, bool) {
        let c = unparen(cond);
        if is_literal(c) {
            let t = literal_truthy(c, self.src());
            return (!t, t);
        }
        (false, false)
    }

    /// `if cond: return` in the test itself, or `if cond: continue` in a loop over
    /// a literal table: an `if` without `elif` or `else` whose block only leaves.
    /// Or `try: ... except E: return`, whose handler leaves when the `try` raises.
    /// What comes after it in the same block runs only on some paths.
    fn leaves_if(&self, st: Node<'t>) -> Option<crate::suite::Guard> {
        if st.kind() == "try_statement" {
            return named_children(st)
                .into_iter()
                .filter(|c| matches!(c.kind(), "except_clause" | "except_group_clause"))
                .find_map(|h| named_children(h).into_iter().find(|b| b.kind() == "block").and_then(|b| self.block_leaves(st, b)));
        }
        if st.kind() != "if_statement" || named_children(st).iter().any(|c| matches!(c.kind(), "elif_clause" | "else_clause")) {
            return None;
        }
        if st.child_by_field_name("condition").is_some_and(|c| self.const_bool(c) != (false, false)) {
            return None;
        }
        self.block_leaves(st, st.child_by_field_name("consequence")?)
    }

    /// Does `block`, a branch of the statement `st`, only leave the test or the
    /// pass of a literal table without failing (see `leaves_if`)?
    fn block_leaves(&self, st: Node<'t>, block: Node<'t>) -> Option<crate::suite::Guard> {
        use crate::suite::Guard;
        let kids: Vec<Node> = named_children(block).into_iter().filter(|c| c.kind() != "comment").collect();
        if kids.iter().any(|k| contains_kind(*k, &["raise_statement"])) {
            return None;
        }
        let mut up = st.parent();
        match kids.last()?.kind() {
            "return_statement" => {
                while let Some(p) = up {
                    if matches!(p.kind(), "function_definition" | "lambda" | "class_definition") {
                        return (p.child_by_field_name("body") == Some(self.test_body)).then_some(Guard::Return);
                    }
                    up = p.parent();
                }
                None
            }
            "continue_statement" | "break_statement" => {
                while let Some(p) = up {
                    match p.kind() {
                        "for_statement" => {
                            let table = p.child_by_field_name("right").is_some_and(|r| self.py.fixed_list(r, self.test_body));
                            return table.then_some(Guard::Skip);
                        }
                        "while_statement" | "function_definition" | "lambda" | "class_definition" => return None,
                        _ => up = p.parent(),
                    }
                }
                None
            }
            _ => None,
        }
    }

    /// `if True: return` (any constant-true condition whose block returns or
    /// raises): nothing after it runs.
    fn always_exits(&self, st: Node) -> bool {
        st.kind() == "if_statement"
            && st.child_by_field_name("condition").is_some_and(|c| self.const_bool(c).1)
            && st.child_by_field_name("consequence").is_some_and(|b| {
                named_children(b).iter().any(|s| matches!(s.kind(), "return_statement" | "raise_statement"))
            })
    }

    /// A check on the caught exception (`excinfo.value`, `exc_info.errisinstance(E)`)
    /// refines the `pytest.raises` it belongs to; a narrower exception class or a
    /// `match=` on the `raises` can stand in for it.
    fn tag_exc_detail(&self, a: &mut Assertion) {
        let vars = self.exc_vars.borrow();
        if vars.is_empty() {
            return;
        }
        let uses = |toks: &[String]| toks.iter().any(|t| vars.iter().any(|v| v == t));
        if uses(&a.subject) || uses(&a.expected) {
            a.family = "raises_detail".to_string();
            a.symmetric = false;
        }
    }

    /// `try: ... except E: ... else: raise AssertionError` (or `pytest.fail` /
    /// `self.fail` as the last statement of the `try` body): an expected exception.
    fn expected_exception(&self, node: Node<'t>, parts: &[Node<'t>]) -> Option<Assertion> {
        let src = self.src();
        let is_fail = |st: Node| {
            let t = nospace(text(st, src));
            t.starts_with("raiseAssertionError") || t.starts_with("pytest.fail(") || t.starts_with("self.fail(")
                || t == "assertFalse" || t.starts_with("assertFalse,") || t.starts_with("assert0")
        };
        let body = parts.iter().copied().find(|p| p.kind() == "block")?;
        let in_else = parts.iter().any(|p| {
            p.kind() == "else_clause"
                && p.child_by_field_name("body").or_else(|| named_children(*p).into_iter().find(|c| c.kind() == "block"))
                    .and_then(|b| named_children(b).into_iter().next())
                    .is_some_and(is_fail)
        });
        let last_in_body = named_children(body).last().copied().is_some_and(is_fail);
        if !in_else && !last_in_body {
            return None;
        }
        let types: Vec<Node> = parts
            .iter()
            .filter(|p| p.kind() == "except_clause")
            .filter_map(|p| named_children(*p).into_iter().find(|c| c.kind() != "block" && c.kind() != "comment"))
            .map(|t| if t.kind() == "as_pattern" { named_children(t).into_iter().next().unwrap_or(t) } else { t })
            .collect();
        if types.is_empty() {
            return None;
        }
        let names: Vec<String> = types.iter().map(|t| nospace(text(*t, src))).collect();
        let broad = names.iter().any(|n| matches!(n.as_str(), "Exception" | "BaseException"));
        let mut a = self.py.mk("raises", if broad { 1 } else { 2 }, None, &types, false, node);
        let mut subject = self.py.toks(body);
        if last_in_body {
            // The fail call is not part of what is expected to raise.
            if let Some(last) = named_children(body).last() {
                let n = self.py.toks(*last).len();
                subject.truncate(subject.len().saturating_sub(n));
            }
        }
        a.subject = subject;
        a.loose_subject = true;
        Some(a)
    }

    fn catches_assertion(&self, clause: Node) -> bool {
        let src = self.src();
        let types: Vec<Node> = named_children(clause).into_iter().filter(|c| c.kind() != "block" && c.kind() != "comment").collect();
        if types.is_empty() {
            return true;
        }
        types.iter().any(|t| {
            let s = nospace(text(*t, src));
            ["AssertionError", "Exception", "BaseException"].iter().any(|n| {
                s.split(|c: char| !c.is_alphanumeric() && c != '_').any(|w| w == *n)
            })
        })
    }

    fn handler_checks(&self, clause: Node) -> bool {
        let mut v = Vec::new();
        for ch in named_children(clause) {
            if ch.kind() == "block" {
                self.walk(ch, Ctx::default(), &mut v);
            }
        }
        !v.is_empty()
    }

    fn inline(&self, name: &str, h: Helper<'t>, call: Node<'t>, ctx: Ctx) -> Option<Vec<Assertion>> {
        if ctx.depth >= 3 {
            return None;
        }
        let (pos, _) = split_args(call, self.src());
        let mut inner = Vec::new();
        let sub = Walker {
            py: self.py,
            methods: self.methods,
            test_body: h.body,
            exc_vars: Default::default(),
            helper_locals: Default::default(),
        };
        sub.walk(h.body, Ctx { depth: ctx.depth + 1, ..Ctx::default() }, &mut inner);
        if inner.is_empty() {
            return None;
        }
        let binds: Vec<(String, Vec<String>)> =
            h.params.iter().zip(pos.iter()).map(|(p, a)| (p.clone(), self.py.toks(*a))).collect();
        {
            let mut mine = self.helper_locals.borrow_mut();
            let nested = sub.helper_locals.take();
            for (n, v) in self.py.locals(h.body).into_iter().chain(nested) {
                if !h.params.contains(&n) && !mine.iter().any(|(k, _)| *k == n) {
                    mine.push((n, substitute(&v, &binds)));
                }
            }
        }
        for a in &mut inner {
            a.subject = substitute(&a.subject, &binds);
            a.expected = substitute(&a.expected, &binds);
            a.text = format!("{} (in {name})", a.text);
            a.line = line(call);
            a.apply_ctx(&ctx);
        }
        Some(inner)
    }

    fn call(&self, call: Node<'t>, ctx: Ctx) -> Option<Vec<Assertion>> {
        let src = self.src();
        let py = self.py;
        let func = call.child_by_field_name("function")?;
        let ftext = nospace(text(func, src));
        let (pos, kw) = split_args(call, src);
        let one = |mut a: Assertion| {
            a.apply_ctx(&ctx);
            Some(vec![a])
        };
        if func.kind() == "attribute" {
            let obj = func.child_by_field_name("object")?;
            let attr = field_text(func, "attribute", src);
            let obj_t = text(obj, src);
            if let Some(a) = self.playwright(obj, &attr, &pos, &kw, call) {
                return one(a);
            }
            if obj_t == "self" || obj_t == "cls" {
                if let Some((params, body)) = self.methods.get(&attr) {
                    let h = Helper { params, body: *body };
                    if let Some(v) = self.inline(&attr, h, call, ctx) {
                        return Some(v);
                    }
                }
                if attr.starts_with("assert") || attr == "fail" || attr.starts_with("fail") {
                    return one(self.unittest(&attr, &pos, &kw, call));
                }
                return None;
            }
            if let Some(a) = py.raises(call, None, call) {
                return one(a);
            }
            if ftext == "pytest.fail" {
                let mut a = py.mk("fail", 3, None, &pos, false, call);
                a.apply_ctx(&ctx);
                return Some(vec![a]);
            }
            if attr.starts_with("assert_") || attr.starts_with("assert") && attr.len() > 6 && obj_t != "self" {
                let fam_level = match attr.as_str() {
                    "assert_called_with" | "assert_called_once_with" | "assert_any_call" | "assert_has_calls"
                    | "assert_awaited_with" | "assert_awaited_once_with" | "assert_any_await" | "assert_has_awaits" => {
                        Some(("called_with", 3))
                    }
                    "assert_called_once" | "assert_awaited_once" | "assert_not_called" | "assert_not_awaited" => {
                        Some(("called_times", 2))
                    }
                    "assert_called" | "assert_awaited" => Some(("called", 1)),
                    _ => None,
                };
                if let Some((fam, level)) = fam_level {
                    let mut exp = pos.clone();
                    exp.extend(kw.iter().map(|(_, v)| *v));
                    let mut a = py.mk(fam, level, Some(obj), &exp, false, call);
                    if fam == "called_with" && exp.len() == 1 && is_any(exp[0], src) {
                        a.level = 0;
                        a.note = Some(ANY_NOTE.into());
                    }
                    return one(a);
                }
                if attr.contains("equal") && pos.len() >= 2 {
                    return one(py.mk("eq", 3, Some(pos[0]), &pos[1..2], true, call));
                }
                return one(py.mk(&attr, 2, pos.first().copied(), pos.get(1..).unwrap_or(&[]), false, call));
            }
            return None;
        }
        if func.kind() == "identifier" {
            if let Some((params, body)) = py.helpers.get(&ftext) {
                let h = Helper { params, body: *body };
                if let Some(v) = self.inline(&ftext, h, call, ctx) {
                    return Some(v);
                }
                return None;
            }
            if let Some(a) = py.raises(call, None, call) {
                return one(a);
            }
            let lower = ftext.to_ascii_lowercase();
            if lower.starts_with("assert") {
                if lower.contains("equal") && pos.len() >= 2 {
                    return one(py.mk("eq", 3, Some(pos[0]), &pos[1..2], true, call));
                }
                return one(py.mk(&ftext, 2, pos.first().copied(), pos.get(1..).unwrap_or(&[]), false, call));
            }

        }
        None
    }

    /// Playwright's web-first assertions, `expect(x).to_have_text("a")` and
    /// `self.expect(x).not_to_be_checked()` (a test class that binds `expect`), read
    /// as the check on the value they wait for, written as Selenium reads that value:
    /// `to_have_text("a")` is `x.text == "a"`, `to_be_visible()` is
    /// `x.is_displayed()` `== True`, `to_have_count(3)` is `len(x) == 3`. Exact values
    /// are level 3. Each on/off state (visible, checked, attached, ...) is its own kind
    /// of check on its own value, with `True` or `False` as the expected value, so
    /// `to_be_visible()` that became `to_be_attached()` checks something else, and one
    /// that became `to_be_hidden()` expects the opposite. The count and partial
    /// matches (`to_contain_text`, a pattern, `ignore_case`) are level 2.
    /// `None` when the call is not one of these matchers on `expect(...)`.
    fn playwright(&self, obj: Node<'t>, attr: &str, pos: &[Node<'t>], kw: &[(String, Node<'t>)], call: Node<'t>) -> Option<Assertion> {
        let (neg, stem) = match attr.strip_prefix("not_to_") {
            Some(s) => (true, s),
            None => (false, attr.strip_prefix("to_")?),
        };
        if obj.kind() != "call" {
            return None;
        }
        let src = self.src();
        let f = obj.child_by_field_name("function")?;
        let is_expect = match f.kind() {
            "identifier" => text(f, src) == "expect",
            "attribute" => {
                field_text(f, "attribute", src) == "expect"
                    && f.child_by_field_name("object").is_some_and(|o| matches!(text(o, src), "self" | "cls"))
            }
            _ => false,
        };
        if !is_expect {
            return None;
        }
        let mut a = self.playwright_check(obj, neg, stem, pos, kw, call)?;
        if never_awaited(call) {
            a.level = 0;
            a.note = Some("an async check that is not awaited never runs".into());
        }
        Some(a)
    }

    /// The check `expect(...).to_<stem>(...)` (`not_to_<stem>` when `neg`) makes.
    fn playwright_check(
        &self,
        obj: Node<'t>,
        neg: bool,
        stem: &str,
        pos: &[Node<'t>],
        kw: &[(String, Node<'t>)],
        call: Node<'t>,
    ) -> Option<Assertion> {
        let src = self.src();
        let py = self.py;
        let (expect_args, _) = split_args(obj, src);
        let target = py.toks(*expect_args.first()?);
        let on = |tail: &[&str]| -> Vec<String> {
            let mut t = target.clone();
            t.extend(tail.iter().map(|s| s.to_string()));
            t
        };
        let on_call = |method: &str, arg: Vec<String>| -> Vec<String> {
            let mut t = on(&[".", method, "("]);
            t.extend(arg);
            t.push(")".to_string());
            t
        };
        let arg = |i: usize, key: &str| pos.get(i).copied().or_else(|| kw.iter().find(|(k, _)| k == key).map(|(_, v)| *v));
        let kwarg = |key: &str| kw.iter().find(|(k, _)| k == key).map(|(_, v)| unparen(*v));
        let mk = |family: &str, level: u8, subject: Vec<String>, expected: Vec<String>, symmetric: bool| Assertion {
            family: family.to_string(),
            level,
            subject,
            expected,
            symmetric,
            note: None,
            text: snippet(call, src),
            line: line(call),
            loose_subject: false,
            guard: None,
        };
        let py_bool = |b: bool| if b { "True" } else { "False" }.to_string();

        // On/off state, on the value Selenium reads it from (`x.is_displayed()`; a name
        // of Playwright's where Selenium has none), with `visible=False` and `not_`
        // turning the expected value around.
        // (kind of check, the value it reads, the state it wants, the keyword that turns it around)
        let state: Option<(&str, &[&str], bool, &str)> = match stem {
            "be_checked" if kwarg("indeterminate").is_some() => {
                Some(("indeterminate", &[".", "is_indeterminate", "(", ")"], true, "indeterminate"))
            }
            "be_visible" => Some(("visible", &[".", "is_displayed", "(", ")"], true, "visible")),
            "be_hidden" => Some(("visible", &[".", "is_displayed", "(", ")"], false, "")),
            "be_checked" => Some(("checked", &[".", "is_selected", "(", ")"], true, "checked")),
            "be_enabled" => Some(("enabled", &[".", "is_enabled", "(", ")"], true, "enabled")),
            "be_disabled" => Some(("enabled", &[".", "is_enabled", "(", ")"], false, "")),
            "be_editable" => Some(("editable", &[".", "is_editable", "(", ")"], true, "editable")),
            "be_focused" => Some(("focused", &[".", "is_focused", "(", ")"], true, "")),
            "be_attached" => Some(("attached", &[".", "is_attached", "(", ")"], true, "attached")),
            "be_in_viewport" => Some(("in_viewport", &[".", "is_in_viewport", "(", ")"], true, "")),
            // `response.ok`, a property.
            "be_ok" => Some(("ok", &[".", "ok"], true, "")),
            _ => None,
        };
        if let Some((family, tail, base, key)) = state {
            let subject = on(tail);
            let flag = if key.is_empty() { None } else { kwarg(key) };
            let mut expected = match flag {
                None => vec![py_bool(base != neg)],
                Some(v) if matches!(v.kind(), "true" | "false") => vec![py_bool(((v.kind() == "true") == base) != neg)],
                // `to_be_visible(visible=shown)`: whatever the test passes.
                Some(v) if base != neg => py.toks(v),
                Some(v) => {
                    let mut t = vec!["not".to_string()];
                    t.extend(py.toks(v));
                    t
                }
            };
            // `to_be_in_viewport()` passes once any part of the element shows; a
            // `ratio=` asks for more, so dropping it is a weaker check.
            let mut level = 3;
            if family == "in_viewport" {
                match kwarg("ratio") {
                    Some(r) => {
                        expected.extend([",".to_string(), "ratio".to_string(), "=".to_string()]);
                        expected.extend(py.toks(r));
                    }
                    None => level = 2,
                }
            }
            return Some(mk(family, level, subject, expected, false));
        }
        if stem == "be_empty" {
            // `to_have_text("")`: no text (or, in a form field, no value). Not empty
            // accepts almost anything.
            let (subject, empty) = (on(&[".", "text"]), vec!["S:".to_string()]);
            return Some(if neg { mk("not_eq", 1, subject, empty, true) } else { mk("eq", 3, subject, empty, true) });
        }
        let attr_of = |name: &str| on_call("get_attribute", vec![format!("S:{name}")]);
        let named = |method: &str| -> Option<Vec<String>> { Some(on_call(method, py.toks(arg(0, "name")?))) };
        let (subject, value, family, level) = match stem {
            "have_text" => (on(&[".", "text"]), arg(0, "expected"), "eq", 3),
            "contain_text" => (on(&[".", "text"]), arg(0, "expected"), "contains", 2),
            "have_value" => (attr_of("value"), arg(0, "value"), "eq", 3),
            "have_values" => (on(&[".", "values"]), arg(0, "values"), "eq", 3),
            "have_class" => (attr_of("class"), arg(0, "expected"), "eq", 3),
            "contain_class" => (attr_of("class"), arg(0, "expected"), "contains", 2),
            "have_id" => (attr_of("id"), arg(0, "id"), "eq", 3),
            "have_count" => {
                let mut t = vec!["len".to_string(), "(".to_string()];
                t.extend(target.iter().cloned());
                t.push(")".to_string());
                (t, arg(0, "count"), "eq", 2)
            }
            "have_attribute" => {
                let subject = named("get_attribute")?;
                let Some(v) = arg(1, "value") else {
                    // `to_have_attribute("open")`: `get_attribute("open") is not None`;
                    // `not_to_have_attribute("open")`: exactly `is None`.
                    return Some(if neg { mk("none", 3, subject, Vec::new(), false) } else { mk("not_none", 1, subject, Vec::new(), false) });
                };
                (subject, Some(v), "eq", 3)
            }
            "have_css" => (named("value_of_css_property")?, arg(1, "value"), "eq", 3),
            "have_js_property" => (named("get_property")?, arg(1, "value"), "eq", 3),
            "have_accessible_name" => (on(&[".", "accessible_name"]), arg(0, "name"), "eq", 3),
            "have_accessible_description" => (on(&[".", "accessible_description"]), arg(0, "description"), "eq", 3),
            "have_accessible_error_message" => (on(&[".", "accessible_error_message"]), arg(0, "error_message"), "eq", 3),
            "have_role" => (on(&[".", "aria_role"]), arg(0, "role"), "eq", 3),
            "have_title" => (on(&[".", "title"]), arg(0, "title_or_reg_exp"), "eq", 3),
            "have_url" => (on(&[".", "url"]), arg(0, "url_or_reg_exp"), "eq", 3),
            // An ARIA snapshot is a template: it may leave out children and use patterns.
            "match_aria_snapshot" => (on(&[".", "aria_snapshot", "(", ")"]), arg(0, "expected"), "match", 2),
            _ => return None,
        };
        let v = value?;
        let pattern = unparen(v).kind() == "call"
            && unparen(v).child_by_field_name("function").is_some_and(|f| matches!(nospace(text(f, src)).as_str(), "re.compile" | "compile"));
        let (family, mut level) = if pattern { ("match", 2) } else { (family, level) };
        if kwarg("ignore_case").is_some_and(|c| !matches!(c.kind(), "false" | "none")) {
            level = level.min(2);
        }
        let mut a = if neg {
            mk(&format!("not_{family}"), 1, subject, py.toks_list(&[v]), family == "eq")
        } else {
            mk(family, level, subject, py.toks_list(&[v]), family == "eq")
        };
        if stem == "have_count" {
            a.note = Some("checks only len() of the value".into());
        }
        Some(a)
    }

    fn unittest(&self, attr: &str, pos: &[Node], kw: &[(String, Node)], call: Node) -> Assertion {
        let py = self.py;
        let a0 = pos.first().copied();
        let rest = |from: usize| -> Vec<Node> { pos.get(from..from + 1).map(|s| s.to_vec()).unwrap_or_default() };
        match attr {
            "assertEqual" | "assertEquals" | "failUnlessEqual" | "assertListEqual" | "assertTupleEqual"
            | "assertDictEqual" | "assertSetEqual" | "assertSequenceEqual" | "assertMultiLineEqual"
            | "assertCountEqual" | "assertItemsEqual" => {
                let mut a = py.mk("eq", 3, a0, &rest(1), true, call);
                if pos.iter().take(2).any(|n| is_any(*n, py.src)) {
                    a.level = 0;
                    a.note = Some(ANY_NOTE.into());
                }
                a
            }
            "assertIs" => py.mk("eq", 3, a0, &rest(1), true, call),
            "assertAlmostEqual" | "assertAlmostEquals" | "failUnlessAlmostEqual" => {
                let mut exp = rest(1);
                exp.extend(pos.get(2..).unwrap_or(&[]).iter().copied());
                exp.extend(kw.iter().filter(|(k, _)| k == "places" || k == "delta").map(|(_, v)| *v));
                py.mk("close", 3, a0, &exp, false, call)
            }
            "assertIsNone" => py.mk("none", 3, a0, &[], false, call),
            "assertIsNotNone" => match a0 {
                Some(n) if is_literal(n) => py.constant(n, call, false),
                _ => py.mk("not_none", 1, a0, &[], false, call),
            },
            "assertTrue" | "assert_" | "failUnless" => match a0 {
                Some(n) if is_literal(n) => py.constant(n, call, false),
                _ => py.mk("truthy", 1, a0, &[], false, call),
            },
            "assertFalse" | "failIf" => match a0 {
                Some(n) if is_literal(n) => py.constant(n, call, true),
                _ => py.mk("falsy", 1, a0, &[], false, call),
            },
            "assertNotEqual" | "assertNotEquals" | "assertIsNot" | "failIfEqual" | "assertNotAlmostEqual" => {
                py.mk("not_eq", 1, a0, &rest(1), true, call)
            }
            "assertIn" => py.mk("contains", 2, pos.get(1).copied(), &pos[..1.min(pos.len())], false, call),
            "assertNotIn" => py.mk("not_contains", 1, pos.get(1).copied(), &pos[..1.min(pos.len())], false, call),
            "assertGreater" => py.mk("gt", 2, a0, &rest(1), false, call),
            "assertGreaterEqual" => py.mk("ge", 2, a0, &rest(1), false, call),
            "assertLess" => py.mk("lt", 2, a0, &rest(1), false, call),
            "assertLessEqual" => py.mk("le", 2, a0, &rest(1), false, call),
            "assertRegex" | "assertRegexpMatches" => py.mk("match", 2, a0, &rest(1), false, call),
            "assertNotRegex" | "assertNotRegexpMatches" => py.mk("not_match", 1, a0, &rest(1), false, call),
            "assertIsInstance" => py.mk("instance", 2, a0, &rest(1), false, call),
            "assertNotIsInstance" => py.mk("not_instance", 1, a0, &rest(1), false, call),
            "assertDictContainsSubset" => py.mk("partial", 2, pos.get(1).copied(), &pos[..1.min(pos.len())], false, call),
            "fail" => py.mk("fail", 3, None, pos, false, call),
            _ => {
                if let Some(a) = py.raises(call, None, call) {
                    return a;
                }
                py.mk(attr, 2, a0, pos.get(1..).unwrap_or(&[]), false, call)
            }
        }
    }
}

/// Every combination of the rows of stacked `parametrize` marks, as rows of their
/// names joined in order, and whether each is marked skip or xfail (one of its
/// parts is). `None` when a mark's table is not a literal or there are too many.
fn combinations(marks: &[Param]) -> Option<(Vec<Row>, Vec<bool>)> {
    const MAX: usize = 256;
    let mut out: Vec<(Vec<Vec<String>>, bool)> = vec![(Vec::new(), false)];
    for m in marks {
        let rows = m.rows.as_ref()?;
        let mut next = Vec::new();
        for (vals, skip) in &out {
            for (i, r) in rows.iter().enumerate() {
                let Row::Positional(v) = r else { return None };
                if v.len() != m.names.len() || next.len() >= MAX {
                    return None;
                }
                let mut joined = vals.clone();
                joined.extend(v.iter().cloned());
                next.push((joined, *skip || m.row_skipped.get(i).copied().unwrap_or(false)));
            }
        }
        out = next;
    }
    let skipped = out.iter().map(|(_, s)| *s).collect();
    Some((out.into_iter().map(|(v, _)| Row::Positional(v)).collect(), skipped))
}

/// Source text without spaces and tabs; line breaks are kept.
fn squeeze(s: &str) -> String {
    s.chars().filter(|c| !matches!(c, ' ' | '\t' | '\r')).collect()
}

/// `name = ...` assignments in `squeeze`d source text (not `==`, and not a
/// keyword argument or attribute of the same name).
fn assignments(flat: &str, name: &str) -> usize {
    let b = flat.as_bytes();
    let pat = format!("{name}=");
    flat.match_indices(&pat)
        .filter(|(i, _)| {
            let before = if *i == 0 { b'\n' } else { b[i - 1] };
            let after = b.get(i + pat.len()).copied().unwrap_or(b' ');
            !(before.is_ascii_alphanumeric() || matches!(before, b'_' | b'.' | b'(' | b',' | b'=' | b'!' | b'<' | b'>'))
                && after != b'='
        })
        .count()
}

/// Does `squeeze`d source text change the list `name` in place (or index it)?
fn mutated(flat: &str, name: &str) -> bool {
    [".append(", ".extend(", ".insert(", ".remove(", ".pop(", ".clear(", ".add(", ".update(", ".discard(", ".sort(", ".reverse(", "+=", "-=", "|=", "*=", "["]
        .iter()
        .any(|m| flat.contains(&format!("{name}{m}")))
        || flat.contains(&format!("del{name}"))
}

/// Is `name` bound in `squeeze`d source text to a second name (`alias = cases`), or handed to
/// one of `helpers` as its first argument (`drop(cases)`)? Code can then change the list
/// through that name.
fn aliased<'h>(flat: &str, name: &str, helpers: impl IntoIterator<Item = &'h String>) -> bool {
    let b = flat.as_bytes();
    let pat = format!("={name}");
    let bound = flat.match_indices(&pat).any(|(i, _)| {
        let before = if i == 0 { b'\n' } else { b[i - 1] };
        let after = b.get(i + pat.len()).copied().unwrap_or(b'\n');
        (before.is_ascii_alphanumeric() || matches!(before, b'_' | b']' | b')')) && matches!(after, b'\n' | b';')
    });
    bound || helpers.into_iter().any(|h| flat.contains(&format!("{h}({name})")) || flat.contains(&format!("{h}({name},")))
}

/// Does the loop's iterable cut down the rows it is written with: a slice or index
/// (`cases[:1]`), `filter(...)` and its kin, an `if` in a comprehension, a conditional
/// (`[] if x else cases`), `and` / `or`, or `*` / `-`? The rows themselves are not looked into.
fn cuts_rows(table: Node, src: &str) -> bool {
    const CUTS: &[&str] = &["filter", "filterfalse", "islice", "takewhile", "dropwhile", "compress"];
    let mut stack = vec![table];
    while let Some(n) = stack.pop() {
        match n.kind() {
            "subscript" | "conditional_expression" | "boolean_operator" | "if_clause" => return true,
            "binary_operator" if n.child_by_field_name("operator").is_some_and(|o| matches!(text(o, src), "*" | "-")) => return true,
            "call" if n
                .child_by_field_name("function")
                .is_some_and(|f| CUTS.contains(&text(f, src).rsplit('.').next().unwrap_or_default())) =>
            {
                return true;
            }
            "list" | "tuple" | "set" | "dictionary" => continue,
            _ => stack.extend(named_children(n)),
        }
    }
    false
}

/// Does the loop's pass bind one of the loop's names again (`want = total(items)`, `want += 1`,
/// `for want in ...`, `with f() as want`), outside nested functions and classes? A check on
/// that name then no longer checks the row's value.
fn rebinds(pass: Node, names: &[String], src: &str) -> bool {
    let mut stack = vec![pass];
    while let Some(n) = stack.pop() {
        let target = match n.kind() {
            "assignment" | "augmented_assignment" | "for_statement" => n.child_by_field_name("left"),
            "named_expression" => n.child_by_field_name("name"),
            "as_pattern" => n.child_by_field_name("alias"),
            "function_definition" | "class_definition" | "lambda" => continue,
            _ => None,
        };
        let mut st: Vec<Node> = target.into_iter().collect();
        while let Some(t) = st.pop() {
            match t.kind() {
                "identifier" if names.iter().any(|x| x == text(t, src)) => return true,
                "pattern_list" | "tuple_pattern" | "list_pattern" | "list_splat_pattern" | "as_pattern_target" | "tuple" | "list" | "expression_list" => {
                    st.extend(named_children(t));
                }
                _ => {}
            }
        }
        stack.extend(named_children(n));
    }
    false
}

/// The statements that end a pass of a loop early, outside nested loops (for `break` and
/// `continue`) and nested functions: `break`, `continue` and `return`. For each: whether it
/// ends the whole loop (`break`, `return`), and whether every pass reaches it (not under an
/// `if`, an `except`, a `case` or an inner loop).
fn exits<'t>(pass: Node<'t>, src: &str) -> Vec<(Node<'t>, bool, bool)> {
    let mut out = Vec::new();
    // (node, under a condition, inside an inner loop)
    let mut stack = vec![(pass, false, false)];
    while let Some((n, cond, in_loop)) = stack.pop() {
        match n.kind() {
            "break_statement" | "continue_statement" => {
                if !in_loop {
                    out.push((n, n.kind() == "break_statement", !cond));
                }
                continue;
            }
            "return_statement" => {
                out.push((n, true, !cond));
                continue;
            }
            "function_definition" | "class_definition" | "lambda" => continue,
            _ => {}
        }
        let looping = matches!(n.kind(), "for_statement" | "while_statement");
        // `if True:` always runs its block, `if False:` its `else`.
        let always = n
            .child_by_field_name("condition")
            .map(unparen)
            .filter(|c| n.kind() == "if_statement" && is_literal(*c))
            .map(|c| literal_truthy(c, src));
        for ch in named_children(n) {
            let branch = match n.kind() {
                "if_statement" if n.child_by_field_name("consequence") == Some(ch) => always != Some(true),
                "if_statement" => ch.kind() == "elif_clause" || (ch.kind() == "else_clause" && always != Some(false)),
                "try_statement" => matches!(ch.kind(), "except_clause" | "except_group_clause" | "else_clause"),
                "match_statement" => true,
                _ => looping,
            };
            stack.push((ch, cond || branch, in_loop || looping));
        }
    }
    out
}

/// An iterable that is empty as written: `[]`, `()`, `{}`, `""`, `range(0)`.
fn empty_iterable(n: Node, src: &str) -> bool {
    let n = unparen(n);
    match n.kind() {
        "list" | "tuple" | "set" | "dictionary" => named_children(n).iter().all(|c| c.kind() == "comment"),
        "string" => named_children(n).iter().all(|c| matches!(c.kind(), "string_start" | "string_end")),
        "call" => nospace(text(n, src)) == "range(0)",
        _ => false,
    }
}

/// Does this code hold a `return`, outside nested functions and classes?
fn returns_here(node: Node) -> bool {
    let mut stack = vec![node];
    while let Some(n) = stack.pop() {
        match n.kind() {
            "return_statement" => return true,
            "function_definition" | "lambda" | "class_definition" => continue,
            _ => stack.extend(named_children(n)),
        }
    }
    false
}

/// Plain assignments that are statements of the test body itself: `t = 36`.
fn plain_binds(body: Node, src: &str, toks: impl Fn(Node) -> Vec<String>) -> Vec<crate::suite::Bind> {
    let mut out = Vec::new();
    for st in named_children(body).into_iter().filter(|s| s.kind() == "expression_statement") {
        let Some(a) = named_children(st).into_iter().find(|c| c.kind() == "assignment") else { continue };
        let Some(l) = a.child_by_field_name("left").filter(|l| l.kind() == "identifier") else { continue };
        let value = a.child_by_field_name("right").filter(|r| r.kind() != "assignment").and_then(|r| {
            let t = toks(r);
            match t.as_slice() {
                [one] if crate::suite::const_token(one) => Some(one.clone()),
                _ => None,
            }
        });
        out.push(crate::suite::Bind { name: text(l, src).to_string(), line: line(a), value });
    }
    out
}

pub fn substitute(toks: &[String], binds: &[(String, Vec<String>)]) -> Vec<String> {
    let mut out = Vec::with_capacity(toks.len());
    for t in toks {
        match binds.iter().find(|(p, _)| p == t) {
            Some((_, v)) => out.extend(v.iter().cloned()),
            None => out.push(t.clone()),
        }
    }
    out
}
