//! Tests and assertions in Jest and Vitest files.

use std::collections::HashMap;

use tree_sitter::Node;

use crate::extract_py::substitute;
use crate::lang::{self, Lang, line, named_children, snippet, text};
use crate::suite::{Assertion, Ctx, FileTests, FocusMark, Param, Row, TestCase};

const TEST_BASES: &[&str] = &["test", "it", "xit", "xtest", "fit", "ftest", "specify", "xspecify"];
const GROUP_BASES: &[&str] = &["describe", "suite", "context", "xdescribe", "fdescribe", "xcontext", "xsuite"];

struct Js<'a, 't> {
    src: &'a str,
    path: &'a str,
    lang: Lang,
    helpers: HashMap<String, (Vec<String>, Node<'t>)>,
    consts: HashMap<String, Node<'t>>,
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
    args: Node<'t>,
}

pub fn extract(path: &str, src: &str, root: Node, lang: Lang, error_line: Option<usize>) -> FileTests {
    let mut out = FileTests::empty(path, lang);
    out.error_line = error_line;
    let mut js = Js { src, path, lang, helpers: HashMap::new(), consts: HashMap::new() };
    js.scan(root, &mut out);
    js.visit(root, &Group::default(), &mut out);
    out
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
    match p.kind() {
        "identifier" | "shorthand_property_identifier_pattern" => out.push(text(p, src).to_string()),
        "required_parameter" | "optional_parameter" => {
            if let Some(pat) = p.child_by_field_name("pattern") {
                collect_binding_names(pat, src, out);
            }
        }
        "assignment_pattern" => {
            if let Some(l) = p.child_by_field_name("left") {
                collect_binding_names(l, src, out);
            }
        }
        "pair_pattern" => {
            if let Some(v) = p.child_by_field_name("value") {
                collect_binding_names(v, src, out);
            }
        }
        "object_pattern" | "array_pattern" | "rest_pattern" => {
            for c in named_children(p) {
                collect_binding_names(c, src, out);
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
                        out.imports.push(string_value(s, src, self.lang));
                    }
                }
                "call_expression" => {
                    let f = n.child_by_field_name("function").map(|f| text(f, src)).unwrap_or("");
                    if (f == "require" || f == "import" || f.ends_with(".mock"))
                        && let Some(a) = args_of(n).first()
                            && a.kind() == "string" {
                                out.imports.push(string_value(*a, src, self.lang));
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

    fn flatten(&self, f: Node<'t>) -> Option<(String, Vec<String>, Option<Node<'t>>)> {
        match f.kind() {
            "identifier" => Some((text(f, self.src).to_string(), Vec::new(), None)),
            "member_expression" => {
                let (b, mut m, t) = self.flatten(f.child_by_field_name("object")?)?;
                m.push(text(f.child_by_field_name("property")?, self.src).to_string());
                Some((b, m, t))
            }
            "call_expression" => {
                let (b, m, mut t) = self.flatten(f.child_by_field_name("function")?)?;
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
        Some(Call { base, mods, table, args })
    }

    fn param(&self, table: Option<Node<'t>>, func: Option<Node<'t>>) -> Option<Param> {
        let table = table?;
        let table = if table.kind() == "identifier" {
            self.consts.get(text(table, self.src)).copied().unwrap_or(table)
        } else {
            table
        };
        let names = func.map(|f| fn_params(f, self.src)).unwrap_or_default();
        let rows = self.rows(table, names.len());
        Some(Param { names, rows, row_skipped: Vec::new(), table: self.toks(table) })
    }

    fn rows(&self, table: Node, n_names: usize) -> Option<Vec<Row>> {
        if table.kind() != "array" {
            return None;
        }
        let mut rows = Vec::new();
        for el in named_children(table) {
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
        Some(rows)
    }

    fn visit(&self, node: Node<'t>, g: &Group, out: &mut FileTests) {
        if node.kind() == "call_expression"
            && let Some(c) = self.test_call(node) {
                self.handle(node, c, g, out);
                return;
            }
        let mut cur = node.walk();
        for ch in node.children(&mut cur) {
            self.visit(ch, g, out);
        }
    }

    fn handle(&self, node: Node<'t>, c: Call<'t>, g: &Group, out: &mut FileTests) {
        let src = self.src;
        let args = args_of(node);
        let _ = c.args;
        let name = string_value(args[0], src, self.lang);
        let func = args.iter().rev().copied().find(|a| is_fn(*a));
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
        let focus = c.base.starts_with('f') || has("only");
        let mut names = g.names.clone();
        names.push(name.clone());
        let full = names.join(" > ");
        if focus {
            out.focus.push(FocusMark { full: full.clone(), line: line(node), text: snippet_head(node, src) });
        }
        let is_group = GROUP_BASES.contains(&c.base.as_str());
        let param = if has("each") || has("for") { self.param(c.table, func) } else { None };
        if is_group {
            let inner = Group {
                names,
                skip: g.skip.clone().or(own_skip),
                param: param.or_else(|| g.param.clone()),
            };
            if let Some(f) = func
                && let Some(body) = f.child_by_field_name("body") {
                    self.visit(body, &inner, out);
                }
            return;
        }
        let todo = has("todo");
        let body = func.and_then(|f| f.child_by_field_name("body"));
        let mut assertions = Vec::new();
        let mut early_return = None;
        let mut ctx_skip = None;
        if let Some(b) = body {
            let w = Walker { js: self, test_body: b };
            w.walk(b, Ctx::default(), &mut assertions);
            if b.kind() == "statement_block" {
                for st in named_children(b) {
                    if contains_assertion_syntax(st, src) {
                        break;
                    }
                    if st.kind() == "if_statement"
                        && let Some(cons) = st.child_by_field_name("consequence")
                            && (cons.kind() == "return_statement"
                                || named_children(cons).iter().any(|x| x.kind() == "return_statement"))
                            {
                                early_return = Some(line(st));
                                break;
                            }
                }
            }
            if let Some(ctx_name) = func.and_then(|f| fn_params(f, src).into_iter().next()) {
                let needle = format!("{ctx_name}.skip(");
                if nospace(text(b, src)).contains(&needle) {
                    ctx_skip = Some(needle);
                }
            }
        }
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
            param: param.or_else(|| g.param.clone()),
            param_skips: 0,
            early_return,
            locals: body.map(|b| self.locals(b)).unwrap_or_default(),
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
        };
        if let Some(sn) = s {
            let lit = is_literal(sn, src);
            let exp_lit = e.iter().all(|x| is_literal(*x, src));
            if lit && exp_lit && level > 0 {
                let both_same = !a.expected.is_empty() && a.subject == a.expected;
                let truthy_kind = matches!(family, "truthy" | "defined" | "not_null" | "not_undefined");
                if (family == "eq" && (both_same || e.is_empty())) || (truthy_kind && literal_truthy(sn, src)) {
                    a.level = 0;
                    a.note = Some("checks a constant".into());
                } else if family == "eq" && !both_same {
                    // Always fails: as strong as fail().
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

fn snippet_head(node: Node, src: &str) -> String {
    let t = lang::first_line(node, src);
    t.chars().take(80).collect()
}

/// Could this subtree fail a test?
fn contains_assertion_syntax(node: Node, src: &str) -> bool {
    let t = text(node, src);
    t.contains("expect") || t.contains("assert") || t.contains("should")
}

struct Walker<'w, 'a, 't> {
    js: &'w Js<'a, 't>,
    test_body: Node<'t>,
}

/// The parts of an `expect(x)....matcher(args)` chain.
struct Chain<'t> {
    root: Node<'t>,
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
                for ch in named_children(node) {
                    self.walk(ch, ctx, out);
                }
            }
            "member_expression" => {
                if let Some(ch) = self.chain(node)
                    && node.parent().is_some_and(|p| p.kind() == "expression_statement") {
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
                for st in named_children(node) {
                    self.walk(st, c, out);
                    if matches!(st.kind(), "return_statement" | "throw_statement") {
                        c.unreachable = true;
                    }
                }
            }
            "if_statement" => {
                let (f, t) = node.child_by_field_name("condition").map(|c| self.const_bool(c)).unwrap_or((false, false));
                if let Some(cons) = node.child_by_field_name("consequence") {
                    self.walk(cons, Ctx { dead: ctx.dead || f, ..ctx }, out);
                }
                if let Some(alt) = node.child_by_field_name("alternative") {
                    self.walk(alt, Ctx { dead: ctx.dead || t, ..ctx }, out);
                }
            }
            "try_statement" => {
                let handler = node.child_by_field_name("handler");
                let swallow = handler.is_some_and(|h| {
                    !contains_kind(h, &["throw_statement"]) && {
                        let mut v = Vec::new();
                        self.walk(h, Ctx::default(), &mut v);
                        v.is_empty()
                    }
                });
                if let Some(b) = node.child_by_field_name("body") {
                    self.walk(b, Ctx { swallow: ctx.swallow || swallow, ..ctx }, out);
                }
                if let Some(h) = handler {
                    self.walk(h, ctx, out);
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
        let toks = lang::tokens(self.test_body, self.src(), self.js.lang);
        let mut n = 0;
        for (i, t) in toks.iter().enumerate() {
            if t != name {
                continue;
            }
            let prev = if i > 0 { toks[i - 1].as_str() } else { "" };
            if prev == "function" || prev == "const" || prev == "let" || prev == "var" {
                continue;
            }
            n += 1;
        }
        n
    }

    fn const_bool(&self, cond: Node) -> (bool, bool) {
        let mut c = cond;
        while c.kind() == "parenthesized_expression" {
            match named_children(c).into_iter().next() {
                Some(x) => c = x,
                None => break,
            }
        }
        if is_literal(c, self.src()) {
            let t = literal_truthy(c, self.src());
            return (!t, t);
        }
        (false, false)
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
                    if ft == "expect" || ft == "expect.soft" || ft == "expect.poll" {
                        props.reverse();
                        let matcher = props.pop()?;
                        return Some(Chain { root: cur, props, matcher, called: false });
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
        let mut cur = call;
        while let Some(p) = cur.parent() {
            match p.kind() {
                "await_expression" | "return_statement" => return true,
                "arrow_function" => return true,
                "expression_statement" => return false,
                "variable_declarator" | "assignment_expression" => return true,
                "statement_block" | "program" => return false,
                _ => cur = p,
            }
        }
        false
    }

    fn chain_assertion(&self, at: Node, ch: Chain<'t>, args: &[Node]) -> Assertion {
        let js = self.js;
        let subject = args_of(ch.root).first().copied();
        let neg = ch.props.iter().any(|p| p == "not");
        let is_async = ch.props.iter().any(|p| p == "resolves" || p == "rejects");
        let m = ch.matcher.as_str();
        let jest_matcher = m.starts_with("to") && m.chars().nth(2).is_some_and(|c| c.is_ascii_uppercase());
        if !ch.called && jest_matcher {
            let mut a = js.mk(m, 0, subject, &[], false, at);
            a.note = Some("matcher is never called".into());
            return a;
        }
        let first_lit = |v: &str| args.first().is_some_and(|x| text(*x, self.src()) == v);
        let (family, level, symmetric): (String, u8, bool) = match m {
            "toBe" | "toEqual" | "toStrictEqual" | "equal" | "equals" | "eq" | "eql" | "deep" => {
                if first_lit("null") {
                    ("null".into(), 3, false)
                } else if first_lit("undefined") {
                    ("undefined".into(), 3, false)
                } else {
                    ("eq".into(), 3, true)
                }
            }
            "toBeNull" | "null" => ("null".into(), 3, false),
            "toBeUndefined" | "undefined" => ("undefined".into(), 3, false),
            "toBeNaN" | "NaN" => ("nan".into(), 3, false),
            "true" | "false" => ("eq".into(), 3, false),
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
        let (family, mut level) = if neg {
            let lvl = if family == "called" { 2 } else { 1 };
            (format!("not_{family}"), lvl)
        } else {
            (family, level)
        };
        let mut sym = symmetric && !neg;
        if family == "eq" && !sym && args.is_empty() {
            sym = false;
        }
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
            if let Some(mut ch) = self.chain(func) {
                ch.called = true;
                // Calls further out (`.toBe(1).and...`) are rare; treat this call as the assertion.
                if ch.props.last().map(String::as_str) != Some(ch.matcher.as_str()) {
                    return one(self.chain_assertion(call, ch, &args));
                }
            }
            let ft = nospace(text(func, src));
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
                let a0 = args.first().copied();
                let tail = args.get(1..2).unwrap_or(&[]);
                let a = match rest {
                    "equal" | "strictEqual" | "deepEqual" | "deepStrictEqual" | "isTrue" | "isFalse" | "sameMembers" => {
                        if rest == "isTrue" || rest == "isFalse" {
                            js.mk("eq", 3, a0, &[], false, call)
                        } else {
                            js.mk("eq", 3, a0, tail, true, call)
                        }
                    }
                    "notEqual" | "notStrictEqual" | "notDeepEqual" | "notDeepStrictEqual" => js.mk("not_eq", 1, a0, tail, true, call),
                    "ok" | "isOk" => js.mk("truthy", 1, a0, &[], false, call),
                    "isNull" => js.mk("null", 3, a0, &[], false, call),
                    "isUndefined" => js.mk("undefined", 3, a0, &[], false, call),
                    "exists" | "isDefined" | "isNotNull" => js.mk("defined", 1, a0, &[], false, call),
                    "throws" | "rejects" | "throw" => js.mk("raises", if args.len() > 1 { 3 } else { 1 }, None, args.get(1..).unwrap_or(&[]), false, call),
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
                if call.parent().is_some_and(|p| p.kind() == "expression_statement") {
                    let mut a = js.mk("expect", 0, args.first().copied(), &[], false, call);
                    a.note = Some("expect() without a matcher".into());
                    return one(a);
                }
                return None;
            }
            if name == "assert" {
                return one(js.mk("truthy", 1, args.first().copied(), &[], false, call));
            }
            if let Some((params, body)) = js.helpers.get(name) {
                if ctx.depth >= 3 || *body == self.test_body {
                    return None;
                }
                let mut inner = Vec::new();
                let sub = Walker { js, test_body: *body };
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
            let helper_like = ["assert", "check", "verify", "expect", "should", "validate"].iter().any(|p| {
                name.strip_prefix(p).is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_uppercase() || c == '_'))
            });
            if helper_like {
                return one(js.mk(name, 2, None, &args, false, call));
            }
        }
        None
    }
}
