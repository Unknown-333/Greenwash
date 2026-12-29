//! A test that now mocks the very function it checks, to return the expected
//! value, passes whatever the real code does. Read in Python (`unittest.mock`,
//! `pytest`) and in JavaScript and TypeScript (Jest, Vitest, sinon).

use std::collections::HashMap;

use tree_sitter::Node;

use crate::lang::{self, Lang, Parsed, lang_of, line, named_children, text};
use crate::model::{Item, Rule};
use crate::suite::{Assertion, FileTests, TestCase};

/// Calls that set what a mock returns, and those that give it a new body.
const RETURNS: &[&str] = &["mockReturnValue", "mockReturnValueOnce", "mockResolvedValue", "mockResolvedValueOnce", "returns", "resolves"];
const BODIES: &[&str] = &["mockImplementation", "mockImplementationOnce", "callsFake"];

/// `target` (`["app", "cart", "total"]`) returns `value` in the bytes `from..until` of the file.
struct Mock {
    target: Vec<String>,
    value: Vec<String>,
    from: usize,
    until: usize,
}

/// The mocks in force for one test.
struct Scope<'a> {
    code: &'a str,
    lang: Lang,
    /// Variables that hold a mock of something: `spy = jest.spyOn(cart, "total")`.
    handles: HashMap<String, Vec<String>>,
    /// Variables and local functions that always return the same thing.
    fakes: HashMap<String, Vec<String>>,
    mocks: Vec<Mock>,
}

/// The text of a string literal.
fn string(n: Node, code: &str) -> Option<String> {
    if !matches!(n.kind(), "string" | "template_string") {
        return None;
    }
    let s = text(n, code).trim_start_matches(|c: char| c.is_ascii_alphabetic());
    Some(s.trim_matches(['\'', '"', '`']).to_string())
}

/// The parts of a name: `a.b.c`, `new Cart()` (as `Cart`), `(x as jest.Mock)` (as `x`).
fn path(n: Node, code: &str) -> Option<Vec<String>> {
    match n.kind() {
        "identifier" | "property_identifier" => {
            let name = text(n, code);
            Some(if name == "self" { Vec::new() } else { vec![name.to_string()] })
        }
        "this" => Some(Vec::new()),
        "attribute" | "member_expression" => {
            let mut parts = path(n.child_by_field_name("object")?, code)?;
            let last = n.child_by_field_name("attribute").or_else(|| n.child_by_field_name("property"))?;
            let last = text(last, code);
            if last != "prototype" {
                parts.push(last.to_string());
            }
            Some(parts)
        }
        "call" | "call_expression" => path(n.child_by_field_name("function")?, code),
        "new_expression" => path(n.child_by_field_name("constructor")?, code),
        "parenthesized_expression" | "as_expression" | "non_null_expression" | "satisfies_expression" | "await_expression" => {
            path(named_children(n).into_iter().next()?, code)
        }
        _ => None,
    }
}

/// Positional and keyword arguments of a call.
fn args<'t>(call: Node<'t>, code: &str) -> (Vec<Node<'t>>, Vec<(String, Node<'t>)>) {
    let (mut positional, mut keywords) = (Vec::new(), Vec::new());
    for a in call.child_by_field_name("arguments").map(named_children).unwrap_or_default() {
        match a.kind() {
            "comment" => {}
            "keyword_argument" => {
                if let (Some(k), Some(v)) = (a.child_by_field_name("name"), a.child_by_field_name("value")) {
                    keywords.push((text(k, code).to_string(), v));
                }
            }
            _ => positional.push(a),
        }
    }
    (positional, keywords)
}

fn keyword<'t>(keywords: &[(String, Node<'t>)], name: &str) -> Option<Node<'t>> {
    keywords.iter().find(|(k, _)| k == name).map(|(_, v)| *v)
}

fn dotted(s: &str) -> Vec<String> {
    s.split('.').map(str::to_string).collect()
}

/// The end of the `with` block that `call` opens, or the end of everything.
fn scope_end(call: Node) -> usize {
    let mut n = call;
    while let Some(p) = n.parent() {
        match p.kind() {
            "with_statement" => return p.end_byte(),
            "block" | "function_definition" | "module" => break,
            _ => n = p,
        }
    }
    usize::MAX
}

/// The single expression a function body returns: `=> 7`, `{ return 7 }`, `def f(): return 7`.
fn returned(body: Node) -> Option<Node> {
    if !matches!(body.kind(), "statement_block" | "block") {
        return Some(body);
    }
    let statements: Vec<Node> = named_children(body).into_iter().filter(|s| s.kind() != "comment").collect();
    match statements.as_slice() {
        [only] if only.kind() == "return_statement" => named_children(*only).into_iter().next(),
        _ => None,
    }
}

impl<'a> Scope<'a> {
    fn tokens(&self, n: Node) -> Vec<String> {
        lang::tokens(n, self.code, self.lang)
    }

    fn push(&mut self, target: Vec<String>, value: Option<Vec<String>>, from: usize, until: usize) {
        if let Some(value) = value
            && !value.is_empty()
            && !target.is_empty()
        {
            self.mocks.push(Mock { target, value, from, until });
        }
    }

    /// What a replacement function returns, when `n` is one with a fixed result.
    fn value_of(&self, n: Node) -> Option<Vec<String>> {
        match n.kind() {
            "identifier" => self.fakes.get(text(n, self.code)).cloned(),
            "lambda" => Some(self.tokens(n.child_by_field_name("body")?)),
            "arrow_function" | "function_expression" => Some(self.tokens(returned(n.child_by_field_name("body")?)?)),
            "call" => {
                let name = path(n, self.code)?.pop()?;
                if !matches!(name.as_str(), "Mock" | "MagicMock" | "AsyncMock" | "NonCallableMock") {
                    return None;
                }
                let (_, kw) = args(n, self.code);
                match keyword(&kw, "return_value") {
                    Some(v) => Some(self.tokens(v)),
                    None => self.value_of(keyword(&kw, "side_effect")?),
                }
            }
            "call_expression" => {
                let f = n.child_by_field_name("function")?;
                let (positional, _) = args(n, self.code);
                let first = positional.first().copied();
                let name = path(f, self.code)?;
                if matches!(name.join(".").as_str(), "jest.fn" | "vi.fn" | "sinon.fake") {
                    return self.value_of(first?);
                }
                let last = name.last()?.as_str();
                if RETURNS.contains(&last) {
                    Some(self.tokens(first?))
                } else if BODIES.contains(&last) {
                    self.value_of(first?)
                } else {
                    // `jest.fn().mockName("x")`
                    let object = f.child_by_field_name("object").filter(|o| o.kind() == "call_expression")?;
                    self.value_of(object)
                }
            }
            _ => None,
        }
    }

    /// What a Python `patch`, `patch.object` or `setattr` call replaces, and with what.
    fn py_target<'t>(&self, call: Node<'t>) -> Option<(Vec<String>, Option<Node<'t>>)> {
        let callee = path(call, self.code)?;
        let (positional, _) = args(call, self.code);
        let last = callee.last()?.as_str();
        let owner = callee.len().checked_sub(2).map(|i| callee[i].as_str());
        let member = |object: Node, name: Node| {
            let mut t = path(object, self.code)?;
            t.push(string(name, self.code)?);
            Some(t)
        };
        match (owner, last) {
            (_, "patch") => Some((dotted(&string(*positional.first()?, self.code)?), positional.get(1).copied())),
            (Some("patch"), "object") => Some((member(*positional.first()?, *positional.get(1)?)?, positional.get(2).copied())),
            (_, "setattr") => match string(*positional.first()?, self.code) {
                Some(s) => Some((dotted(&s), positional.get(1).copied())),
                None => Some((member(*positional.first()?, *positional.get(1)?)?, positional.get(2).copied())),
            },
            _ => None,
        }
    }

    fn py_call(&mut self, call: Node, from: Option<usize>) {
        let from = from.unwrap_or(call.start_byte());
        let (positional, kw) = args(call, self.code);
        let callee = path(call, self.code).unwrap_or_default();
        if callee.ends_with(&["patch".to_string(), "multiple".to_string()]) {
            let base = positional.first().and_then(|a| string(*a, self.code).map(|s| dotted(&s)).or_else(|| path(*a, self.code)));
            for (name, v) in kw {
                if let Some(mut t) = base.clone() {
                    t.push(name);
                    let value = self.value_of(v);
                    self.push(t, value, from, scope_end(call));
                }
            }
            return;
        }
        let Some((target, new)) = self.py_target(call) else { return };
        let value = match keyword(&kw, "return_value") {
            Some(v) => Some(self.tokens(v)),
            None => keyword(&kw, "new").or_else(|| keyword(&kw, "side_effect")).or(new).and_then(|v| self.value_of(v)),
        };
        self.push(target, value, from, scope_end(call));
    }

    /// The thing a Python expression stands for: a handle, a `patch(..)` call or a name.
    fn py_receiver(&self, n: Node) -> Option<Vec<String>> {
        match n.kind() {
            "identifier" => Some(self.handles.get(text(n, self.code)).cloned().unwrap_or_else(|| vec![text(n, self.code).to_string()])),
            "call" => self.py_target(n).map(|(t, _)| t),
            _ => path(n, self.code).filter(|p| !p.iter().any(|s| s == "return_value")),
        }
    }

    /// Remember `name` as a handle for what `value` patches.
    fn py_bind(&mut self, name: Node, value: Node) {
        if name.kind() != "identifier" || value.kind() != "call" {
            return;
        }
        let started = value
            .child_by_field_name("function")
            .filter(|f| f.child_by_field_name("attribute").is_some_and(|a| text(a, self.code) == "start"))
            .and_then(|f| f.child_by_field_name("object"));
        let target = match started {
            Some(patcher) => self.py_receiver(patcher),
            None => self.py_target(value).map(|(t, _)| t),
        };
        if let Some(t) = target {
            self.handles.insert(text(name, self.code).to_string(), t);
        }
    }

    fn py(&mut self, n: Node, from: Option<usize>) {
        match n.kind() {
            "call" => self.py_call(n, from),
            // `with patch(..) as m:`
            "as_pattern" => {
                let value = named_children(n).into_iter().next();
                let alias = n.child_by_field_name("alias").and_then(|a| named_children(a).into_iter().next());
                if let (Some(v), Some(a)) = (value, alias) {
                    self.py_bind(a, v);
                }
            }
            "function_definition" => {
                if let (Some(name), Some(body)) = (n.child_by_field_name("name"), n.child_by_field_name("body"))
                    && let Some(value) = returned(body)
                {
                    let value = self.tokens(value);
                    self.fakes.insert(text(name, self.code).to_string(), value);
                }
            }
            "assignment" => {
                let (Some(left), Some(right)) = (n.child_by_field_name("left"), n.child_by_field_name("right")) else { return };
                if left.kind() == "identifier" {
                    self.py_bind(left, right);
                    if let Some(v) = self.value_of(right) {
                        self.fakes.insert(text(left, self.code).to_string(), v);
                    }
                    return;
                }
                if left.kind() != "attribute" {
                    return;
                }
                let Some(object) = left.child_by_field_name("object") else { return };
                let attribute = left.child_by_field_name("attribute").map(|a| text(a, self.code)).unwrap_or_default();
                let (target, value) = match attribute {
                    "return_value" => (self.py_receiver(object), Some(self.tokens(right))),
                    "side_effect" => (self.py_receiver(object), self.value_of(right)),
                    // `cart.total = lambda items: 7`
                    _ => (path(left, self.code).filter(|p| p.len() >= 2), self.value_of(right)),
                };
                if let Some(t) = target {
                    self.push(t, value, from.unwrap_or(n.start_byte()), usize::MAX);
                }
            }
            _ => {}
        }
    }

    /// What `spyOn(cart, "total")`, `stub(..)` or `replace(..)` replaces, and with what.
    fn js_site<'t>(&self, call: Node<'t>) -> Option<(Vec<String>, Option<Node<'t>>)> {
        let callee = path(call, self.code)?;
        let last = callee.last()?.as_str();
        if !matches!(last, "spyOn" | "stub" | "spy" | "replace") {
            return None;
        }
        let (positional, _) = args(call, self.code);
        let name = string(*positional.get(1)?, self.code)?;
        // `spyOn(env, "mode", "get")` replaces a property, not a function.
        let third = positional.get(2).copied();
        if third.and_then(|a| string(a, self.code)).is_some_and(|s| s == "get" || s == "set") {
            return None;
        }
        let mut target = path(*positional.first()?, self.code)?;
        target.push(name);
        Some((target, third))
    }

    /// The thing a chained mock call is made on: a handle, `jest.mocked(x)`, `(x as Mock)` or a name.
    fn js_receiver(&self, n: Node, sinon: bool) -> Option<Vec<String>> {
        match n.kind() {
            // `total.returns(7)` means nothing unless `total` is a known stub.
            "identifier" => match self.handles.get(text(n, self.code)) {
                Some(t) => Some(t.clone()),
                None => (!sinon).then(|| vec![text(n, self.code).to_string()]),
            },
            "parenthesized_expression" | "as_expression" | "non_null_expression" => self.js_receiver(named_children(n).into_iter().next()?, sinon),
            "member_expression" => path(n, self.code),
            "call_expression" => {
                let callee = path(n, self.code)?.join(".");
                if !matches!(callee.as_str(), "jest.mocked" | "vi.mocked") {
                    return None;
                }
                path(*args(n, self.code).0.first()?, self.code)
            }
            _ => None,
        }
    }

    /// Follow `.withArgs(..).returns(..)` chains from a spy, and remember the variable that holds it.
    fn js_chain(&mut self, site: Node, target: &[String], from: usize) {
        let mut current = site;
        while let Some(member) = current.parent().filter(|p| p.kind() == "member_expression")
            && let Some(call) = member.parent().filter(|p| p.kind() == "call_expression")
        {
            let name = member.child_by_field_name("property").map(|p| text(p, self.code)).unwrap_or_default();
            let first = args(call, self.code).0.first().copied();
            let value = match first {
                Some(v) if RETURNS.contains(&name) => Some(self.tokens(v)),
                Some(v) if BODIES.contains(&name) => self.value_of(v),
                _ => None,
            };
            self.push(target.to_vec(), value, from, usize::MAX);
            current = call;
        }
        let holder = current.parent().and_then(|p| p.child_by_field_name("name").or_else(|| p.child_by_field_name("left")));
        if let Some(name) = holder.filter(|h| h.kind() == "identifier") {
            self.handles.insert(text(name, self.code).to_string(), target.to_vec());
        }
    }

    /// `jest.mock("./cart", () => ({ total: jest.fn(() => 7) }))`
    fn js_module_mock(&mut self, call: Node, from: usize) {
        let (positional, _) = args(call, self.code);
        let Some(module) = positional.first().and_then(|a| string(*a, self.code)) else { return };
        let Some(mut object) = positional.get(1).and_then(|f| f.child_by_field_name("body")).and_then(returned) else { return };
        while object.kind() == "parenthesized_expression" {
            let Some(inner) = named_children(object).into_iter().next() else { return };
            object = inner;
        }
        for pair in named_children(object).into_iter().filter(|p| p.kind() == "pair") {
            if let (Some(key), Some(value)) = (pair.child_by_field_name("key"), pair.child_by_field_name("value")) {
                let value = self.value_of(value);
                let target = vec![module_name(&module), text(key, self.code).to_string()];
                self.push(target, value, from, usize::MAX);
            }
        }
    }

    fn js(&mut self, n: Node, from: Option<usize>) {
        let from = from.unwrap_or(n.start_byte());
        match n.kind() {
            "call_expression" => {
                if let Some((target, new)) = self.js_site(n) {
                    let value = new.and_then(|v| self.value_of(v));
                    self.push(target.clone(), value, from, usize::MAX);
                    self.js_chain(n, &target, from);
                    return;
                }
                let Some(f) = n.child_by_field_name("function") else { return };
                if matches!(path(f, self.code).map(|p| p.join(".")).as_deref(), Some("jest.mock" | "vi.mock" | "jest.doMock" | "vi.doMock")) {
                    self.js_module_mock(n, from);
                    return;
                }
                let (Some(object), Some(property)) = (f.child_by_field_name("object"), f.child_by_field_name("property")) else { return };
                let name = text(property, self.code);
                if matches!(name, "mockRestore" | "mockReset" | "restore") {
                    if let Some(t) = self.js_receiver(object, false) {
                        for m in self.mocks.iter_mut().filter(|m| m.target == t) {
                            m.until = m.until.min(n.start_byte());
                        }
                    }
                    return;
                }
                let returns = RETURNS.contains(&name);
                if !returns && !BODIES.contains(&name) {
                    return;
                }
                let Some(target) = self.js_receiver(object, matches!(name, "returns" | "resolves")) else { return };
                let first = args(n, self.code).0.first().copied();
                let value = first.and_then(|v| if returns { Some(self.tokens(v)) } else { self.value_of(v) });
                self.push(target, value, from, usize::MAX);
            }
            // `cart.total = () => 7`, `cart.total = jest.fn().mockReturnValue(7)`
            "assignment_expression" => {
                let (Some(left), Some(right)) = (n.child_by_field_name("left"), n.child_by_field_name("right")) else { return };
                if let Some(target) = path(left, self.code).filter(|p| p.len() >= 2) {
                    let value = self.value_of(right);
                    self.push(target, value, from, usize::MAX);
                }
            }
            "variable_declarator" => {
                if let (Some(name), Some(value)) = (n.child_by_field_name("name"), n.child_by_field_name("value"))
                    && let Some(v) = self.value_of(value)
                {
                    self.fakes.insert(text(name, self.code).to_string(), v);
                }
            }
            _ => {}
        }
    }

    /// Read every mock below `root`. `from` is set for setup code, in force from the start.
    fn walk(&mut self, root: Node, from: Option<usize>) {
        let mut stack = vec![root];
        while let Some(n) = stack.pop() {
            if self.lang.is_py() {
                self.py(n, from);
            } else {
                self.js(n, from);
            }
            stack.extend(named_children(n).into_iter().rev());
        }
    }

    /// The decorators of a Python definition.
    fn decorators<'t>(definition: Node<'t>) -> Vec<Node<'t>> {
        let Some(parent) = definition.parent().filter(|p| p.kind() == "decorated_definition") else { return Vec::new() };
        named_children(parent).into_iter().filter(|d| d.kind() == "decorator").filter_map(|d| named_children(d).into_iter().next()).collect()
    }

    /// Setup methods, autouse fixtures and `@patch` decorators around a Python test.
    fn py_setup(&mut self, test: Node) {
        let mut scopes = Vec::new();
        let mut patches = Self::decorators(test).into_iter().rev().collect::<Vec<_>>();
        let mut n = test;
        while let Some(p) = n.parent() {
            if p.kind() == "class_definition" {
                patches.extend(Self::decorators(p).into_iter().rev());
                scopes.extend(p.child_by_field_name("body"));
            }
            if p.kind() == "module" {
                scopes.push(p);
            }
            n = p;
        }
        for scope in scopes.into_iter().rev() {
            for child in named_children(scope) {
                let def = child.child_by_field_name("definition").unwrap_or(child);
                if def.kind() != "function_definition" || def == test {
                    continue;
                }
                let name = def.child_by_field_name("name").map(|n| text(n, self.code)).unwrap_or_default();
                let autouse = Self::decorators(def).iter().any(|d| text(*d, self.code).replace(' ', "").contains("autouse=True"));
                if (autouse || matches!(name, "setUp" | "asyncSetUp" | "setUpClass" | "setup_method" | "setup_class" | "setup_function" | "setup_module"))
                    && let Some(body) = def.child_by_field_name("body")
                {
                    self.walk(body, Some(0));
                }
            }
        }
        // Each `@patch` without its own replacement passes a mock to the next parameter.
        let params = test.child_by_field_name("parameters").map(named_children).unwrap_or_default();
        let mut params = params.into_iter().filter(|p| !matches!(text(*p, self.code), "self" | "cls"));
        for call in patches.into_iter().filter(|d| d.kind() == "call") {
            self.py_call(call, Some(0));
            let Some((target, new)) = self.py_target(call) else { continue };
            if new.is_none()
                && keyword(&args(call, self.code).1, "new").is_none()
                && let Some(p) = params.next()
            {
                let name = p.child_by_field_name("name").unwrap_or_else(|| named_children(p).into_iter().next().unwrap_or(p));
                self.handles.insert(text(name, self.code).to_string(), target);
            }
        }
    }

    /// `beforeEach` hooks of the enclosing blocks, and module mocks, around a JS test.
    fn js_setup(&mut self, test: Node) {
        let mut scopes = Vec::new();
        let mut n = test;
        while let Some(p) = n.parent() {
            if matches!(p.kind(), "statement_block" | "program") {
                scopes.push(p);
            }
            n = p;
        }
        for scope in scopes.into_iter().rev() {
            for statement in named_children(scope) {
                let call = named_children(statement).into_iter().next().filter(|c| statement.kind() == "expression_statement" && c.kind() == "call_expression");
                let Some(call) = call else { continue };
                match call.child_by_field_name("function").and_then(|f| path(f, self.code)).map(|p| p.join(".")).as_deref() {
                    Some("beforeEach" | "beforeAll" | "before" | "setup" | "suiteSetup") => self.walk(call, Some(0)),
                    Some("jest.mock" | "vi.mock") => self.js_module_mock(call, 0),
                    _ => {}
                }
            }
        }
    }
}

/// The last part of a module spec: `cart` for `../src/cart.js`, `app.cart` or `./cart/index`.
fn module_name(spec: &str) -> String {
    let parts: Vec<&str> = if spec.contains('/') {
        let spec = spec.trim_end_matches(".js").trim_end_matches(".ts").trim_end_matches(".jsx").trim_end_matches(".tsx");
        spec.split('/').collect()
    } else {
        spec.split('.').collect()
    };
    parts.iter().rev().find(|p| !p.is_empty() && **p != "index").map(|p| p.to_string()).unwrap_or_default()
}

/// The test defined on line `wanted`.
fn find<'t>(root: Node<'t>, wanted: usize, code: &str, python: bool) -> Option<Node<'t>> {
    let mut stack = vec![root];
    let mut found = None;
    while let Some(n) = stack.pop() {
        if line(n) > wanted || n.end_position().row + 1 < wanted {
            continue;
        }
        if line(n) == wanted {
            if python && n.kind() == "function_definition" {
                return Some(n);
            }
            let runner = || path(n, code).and_then(|p| p.first().cloned());
            if !python && n.kind() == "call_expression" && matches!(runner().as_deref(), Some("it" | "test" | "specify" | "fit" | "xit" | "xtest")) {
                found = Some(n);
            }
        }
        stack.extend(named_children(n));
    }
    found
}

/// The bytes of line `wanted` (1-based).
fn line_range(code: &str, wanted: usize) -> (usize, usize) {
    let mut start = 0;
    for (i, l) in code.split_inclusive('\n').enumerate() {
        if i + 1 == wanted {
            return (start, start + l.len());
        }
        start += l.len();
    }
    (start, start)
}

/// Where the value an assertion checks was computed: the assignment of the local
/// it names, or the assertion's own line.
fn computed_at(test: Node, code: &str, subject: &[String], assertion_line: usize) -> (usize, usize) {
    if let [name] = subject {
        let mut stack = vec![test];
        while let Some(n) = stack.pop() {
            let left = n.child_by_field_name("left").or_else(|| n.child_by_field_name("name"));
            if matches!(n.kind(), "assignment" | "assignment_expression" | "variable_declarator") && left.is_some_and(|l| text(l, code) == name) {
                return (n.start_byte(), n.end_byte());
            }
            stack.extend(named_children(n).into_iter().rev());
        }
    }
    line_range(code, assertion_line)
}

fn is_word(t: &str) -> bool {
    t.chars().next().is_some_and(|c| c.is_alphabetic() || c == '_' || c == '$') && !t.starts_with("S:")
}

/// The index of the bracket that opens the one closing at `close`.
fn opening(t: &[String], close: usize) -> Option<usize> {
    let mut depth = 0i32;
    for i in (0..=close).rev() {
        match t[i].as_str() {
            ")" | "]" | "}" => depth += 1,
            "(" | "[" | "{" => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

/// The function a value is a direct call of: `["cart", "total"]` for
/// `await cart.total(x)`, `["Cart", "total"]` for `new Cart(x).total()`.
fn called(tokens: &[String]) -> Option<Vec<String>> {
    let mut t = tokens;
    while t.first().is_some_and(|x| x == "await") {
        t = &t[1..];
    }
    let last = t.len().checked_sub(1).filter(|&l| t[l] == ")")?;
    let mut i = opening(t, last)?.checked_sub(1)?;
    if !is_word(&t[i]) {
        return None;
    }
    let mut parts = vec![t[i].clone()];
    while i >= 2 && matches!(t[i - 1].as_str(), "." | "?.") {
        i -= 2;
        if t[i] == ")" {
            i = opening(t, i)?.checked_sub(1)?;
        }
        if !is_word(&t[i]) {
            return None;
        }
        if t[i] != "prototype" && t[i] != "this" {
            parts.push(t[i].clone());
        }
    }
    if !t[..i].iter().all(|x| x == "new" || x == "await") {
        return None;
    }
    parts.reverse();
    Some(parts)
}

/// Is the mocked `target` the function that `call` names? `cart.total(..)` needs a mock
/// of `cart`'s `total`; a bare `total(..)` needs one of the imported `total`.
fn is_target(target: &[String], call: &[String], imports: &[(String, Vec<String>)]) -> bool {
    let (Some((name, owner)), Some((called, receiver))) = (target.split_last(), call.split_last()) else { return false };
    if name != called {
        return false;
    }
    match (receiver.last(), owner.last()) {
        (Some(r), Some(o)) => r.eq_ignore_ascii_case(o),
        (Some(_), None) => false,
        (None, None) => true,
        (None, Some(o)) => imports.iter().any(|(spec, names)| names.contains(name) && module_name(spec).eq_ignore_ascii_case(o)),
    }
}

/// Two mocks of the same function: the same name on the same owner.
fn same_target(a: &[String], b: &[String]) -> bool {
    let tail = |t: &[String]| t[t.len().saturating_sub(2)..].iter().map(|s| s.to_ascii_lowercase()).collect::<Vec<_>>();
    tail(a) == tail(b)
}

/// Could this file mock anything? Most test files do not, and are not parsed again.
fn may_mock(code: &str) -> bool {
    const MARKS: &[&str] = &["mock", "Mock", "spyOn", "stub", "patch", "setattr", "sinon", "return_value", "callsFake", "replace("];
    // `cart.total = () => 7` and `cart.total = lambda items: 7` name no mock library.
    let assigns_function = |line: &str| {
        line.split_once(" = ").is_some_and(|(left, right)| {
            let left = left.trim();
            left.contains('.') && !left.contains('(') && (right.contains("=>") || right.starts_with("function") || right.starts_with("lambda"))
        })
    };
    MARKS.iter().any(|m| code.contains(m)) || code.lines().any(assigns_function)
}

/// The changed or base files, parsed once each.
struct Parser<'a> {
    code: &'a dyn Fn(&str, bool) -> String,
    files: HashMap<(String, bool), Option<(String, Parsed)>>,
}

impl Parser<'_> {
    fn file(&mut self, path: &str, after: bool) -> Option<&(String, Parsed)> {
        let code = self.code;
        self.files
            .entry((path.to_string(), after))
            .or_insert_with(|| {
                let text = code(path, after);
                if !may_mock(&text) {
                    return None;
                }
                let parsed = lang::parse(lang_of(path)?, &text)?;
                Some((text, parsed))
            })
            .as_ref()
    }
}

/// The mocks in force in `test`, with the test's node.
fn mocks_in<'t>(code: &str, parsed: &'t Parsed, test: &TestCase) -> Option<(Vec<Mock>, Node<'t>)> {
    let python = parsed.lang.is_py();
    let node = find(parsed.tree.root_node(), test.line, code, python)?;
    let mut scope = Scope { code, lang: parsed.lang, handles: HashMap::new(), fakes: HashMap::new(), mocks: Vec::new() };
    if python {
        scope.py_setup(node);
        scope.walk(node.child_by_field_name("body")?, None);
    } else {
        scope.js_setup(node);
        scope.walk(node, None);
    }
    Some((scope.mocks, node))
}

/// A check that compares a direct call with a value.
struct CallCheck<'a> {
    assertion: &'a Assertion,
    /// What may be called: as written, and with local variables filled in.
    calls: Vec<Vec<String>>,
    expected: Vec<String>,
    subject: &'a [String],
}

fn call_checks(test: &TestCase) -> Vec<CallCheck<'_>> {
    let mut found = Vec::new();
    for a in test.assertions.iter().filter(|a| a.level > 0) {
        let mut sides = vec![(&a.subject, &a.expected)];
        if a.symmetric {
            sides.push((&a.expected, &a.subject));
        }
        for (subject, expected) in sides {
            let calls: Vec<Vec<String>> = [called(subject), called(&test.inline_locals(subject))].into_iter().flatten().collect();
            if !calls.is_empty() && !expected.is_empty() {
                found.push(CallCheck { assertion: a, calls, expected: test.inline_locals(expected), subject });
            }
        }
    }
    found
}

/// Report the surviving tests that now check only their own mock. `code` reads a
/// file of the base (`false`) or of the change (`true`).
pub fn check(pairs: &[(&TestCase, &TestCase)], after_files: &[FileTests], code: &dyn Fn(&str, bool) -> String) -> Vec<Item> {
    let (mut base, mut changed) = (Parser { code, files: HashMap::new() }, Parser { code, files: HashMap::new() });
    let mut found = Vec::new();
    for &(before, after) in pairs {
        if !lang_of(&after.file).is_some_and(|l| matches!(l, Lang::Py | Lang::Js | Lang::Ts | Lang::Tsx)) {
            continue;
        }
        let checks = call_checks(after);
        if checks.is_empty() {
            continue;
        }
        let Some((text, parsed)) = changed.file(&after.file, true) else { continue };
        let Some((mocks, node)) = mocks_in(text, parsed, after) else { continue };
        // Most tests mock nothing: the base is read only for those that do.
        if mocks.is_empty() {
            continue;
        }
        let old: Vec<Vec<String>> = base
            .file(&before.file, false)
            .and_then(|(text, parsed)| mocks_in(text, parsed, before))
            .map(|(mocks, _)| mocks.into_iter().map(|m| m.target).collect())
            .unwrap_or_default();
        let imports = after_files.iter().find(|f| f.path == after.file).map(|f| f.import_names.as_slice()).unwrap_or_default();
        let hit = mocks.iter().filter(|m| !old.iter().any(|o| same_target(o, &m.target))).find_map(|m| {
            checks.iter().find_map(|c| {
                if c.expected != after.inline_locals(&m.value) || !c.calls.iter().any(|call| is_target(&m.target, call, imports)) {
                    return None;
                }
                let (start, end) = computed_at(node, text, c.subject, c.assertion.line);
                (m.from <= end && start < m.until).then_some((m, c.assertion))
            })
        });
        if let Some((mock, a)) = hit {
            let was = before.assertions.iter().find(|b| b.canon() == a.canon());
            found.push(Item {
                rule: Rule::WeakenedAssertion,
                file: after.file.clone(),
                line: a.line,
                test: after.full.clone(),
                before_line: was.map(|b| b.line),
                before: was.map(|b| b.text.clone()).unwrap_or_default(),
                after_line: Some(a.line),
                after: a.text.clone(),
                why: format!("the test now mocks `{}`, the function it checks, to return the expected value", mock.target.last().map_or("", String::as_str)),
            });
        }
    }
    found
}
