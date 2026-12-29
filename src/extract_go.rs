//! Tests and assertions in Go test files: `go test` and testify.
//!
//! A test is a top-level `func TestXxx(t *testing.T)` or `func FuzzXxx(f *testing.F)`,
//! an `ExampleXxx()` with an `// Output:` comment, or a testify suite method
//! `func (s *S) TestXxx()`. `t.Run("name", ...)` with a constant name, outside a
//! loop, is a subtest `TestX/name`. A `for ... range` over a literal table of
//! cases is read as a parameter table, like `test.each`.
//!
//! An `if` whose block fails the test (`t.Error`, `t.Fatal`, `panic`, ...)
//! checks the opposite of its condition: `if got != want { t.Errorf(...) }` is
//! the check `got == want`.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use tree_sitter::Node;

use crate::lang::{self, Lang, line, named_children, snippet, text};
use crate::suite::{Assertion, Ctx, FileTests, Param, Row, TestCase, Uncollected};

const LANG: Lang = Lang::Go;

/// Names and the tokens of their values.
type Locals = Vec<(String, Vec<String>)>;

const GOOS: &[&str] = &[
    "aix", "android", "darwin", "dragonfly", "freebsd", "hurd", "illumos", "ios", "js", "linux", "nacl", "netbsd",
    "openbsd", "plan9", "solaris", "wasip1", "windows", "zos",
];
const GOARCH: &[&str] = &[
    "386", "amd64", "amd64p32", "arm", "armbe", "arm64", "arm64be", "loong64", "mips", "mipsle", "mips64",
    "mips64le", "mips64p32", "mips64p32le", "ppc", "ppc64", "ppc64le", "riscv", "riscv64", "s390", "s390x",
    "sparc", "sparc64", "wasm",
];

const FAIL_METHODS: &[&str] = &["Error", "Errorf", "Fatal", "Fatalf", "Fail", "FailNow"];
const SKIP_METHODS: &[&str] = &["Skip", "Skipf", "SkipNow"];

/// True when `go test ./...` would build this file as a test file: the name ends
/// in `_test.go` and neither the file nor a folder on its path is one the go tool
/// ignores (`_x`, `.x`, `testdata`, `vendor`).
pub fn is_go_test_file(path: &str) -> bool {
    let name = lang::file_name(path);
    if !name.ends_with("_test.go") || name.starts_with('_') || name.starts_with('.') {
        return false;
    }
    let mut dirs: Vec<&str> = path.split('/').collect();
    dirs.pop();
    !dirs.iter().any(|d| *d == "testdata" || *d == "vendor" || d.starts_with('_') || d.starts_with('.'))
}

// ---------------------------------------------------------------------------
// Tokens

/// Normalized tokens of a node: comments and statement terminators dropped,
/// both string forms unified (`"a"` and `` `a` `` give `S:a`), trailing commas
/// dropped, and a struct key written `K:name` so it never looks like a variable.
pub fn tokens(node: Node, src: &str) -> Vec<String> {
    let mut out = Vec::new();
    push_tokens(node, src, &mut out);
    lang::finish_tokens(out, LANG)
}

fn push_tokens(node: Node, src: &str, out: &mut Vec<String>) {
    match node.kind() {
        "comment" => return,
        "interpreted_string_literal" | "raw_string_literal" => {
            out.push(format!("S:{}", string_value(node, src)));
            return;
        }
        "keyed_element" => {
            if let (Some(k), Some(v)) = (node.child_by_field_name("key"), node.child_by_field_name("value")) {
                match bare_ident(k, src) {
                    Some(id) => out.push(format!("K:{id}")),
                    None => push_tokens(k, src, out),
                }
                out.push(":".to_string());
                push_tokens(v, src, out);
                return;
            }
        }
        _ => {}
    }
    if node.child_count() == 0 {
        let t = text(node, src);
        if t.trim().is_empty() || t == ";" || t == "\0" {
            return;
        }
        out.push(t.to_string());
        return;
    }
    for ch in lang::children(node) {
        push_tokens(ch, src, out);
    }
}

/// The value of a string literal: raw strings as written, interpreted strings
/// with the common escapes decoded.
fn string_value(node: Node, src: &str) -> String {
    let t = text(node, src);
    if node.kind() == "raw_string_literal" {
        return t.strip_prefix('`').and_then(|s| s.strip_suffix('`')).unwrap_or(t).to_string();
    }
    let inner = t.strip_prefix('"').and_then(|s| s.strip_suffix('"')).unwrap_or(t);
    let mut out = String::new();
    let mut it = inner.chars();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match it.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('\\') => out.push('\\'),
            Some('"') => out.push('"'),
            Some('\'') => out.push('\''),
            Some(o) => {
                out.push('\\');
                out.push(o);
            }
            None => out.push('\\'),
        }
    }
    out
}

fn is_string(n: Node) -> bool {
    matches!(n.kind(), "interpreted_string_literal" | "raw_string_literal")
}

/// A composite literal key that is one identifier (`name` in `{name: "x"}`).
fn bare_ident(n: Node, src: &str) -> Option<String> {
    let mut n = n;
    while n.kind() == "literal_element" {
        n = named_children(n).into_iter().find(|c| c.kind() != "comment")?;
    }
    matches!(n.kind(), "identifier" | "field_identifier").then(|| text(n, src).to_string())
}

fn nospace(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect()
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

/// The statements of a block, a statement list or a case clause.
fn stmts(n: Node) -> Vec<Node> {
    let mut out = Vec::new();
    for ch in named_children(n) {
        match ch.kind() {
            "statement_list" => out.extend(named_children(ch).into_iter().filter(|c| c.kind() != "comment")),
            "comment" => {}
            _ if n.kind() == "statement_list" => out.push(ch),
            _ => {}
        }
    }
    out
}

fn args(call: Node) -> Vec<Node> {
    call.child_by_field_name("arguments")
        .map(|a| named_children(a).into_iter().filter(|c| c.kind() != "comment").collect())
        .unwrap_or_default()
}

/// `(operand, name)` of a call's function: `t.Errorf` gives `(t, Errorf)`,
/// `panic` gives `(None, panic)`.
fn callee<'t>(call: Node<'t>, src: &str) -> (Option<Node<'t>>, String) {
    let Some(f) = call.child_by_field_name("function") else { return (None, String::new()) };
    match f.kind() {
        "selector_expression" => (
            f.child_by_field_name("operand"),
            f.child_by_field_name("field").map(|x| text(x, src).to_string()).unwrap_or_default(),
        ),
        "identifier" => (None, text(f, src).to_string()),
        _ => (None, String::new()),
    }
}

fn func_text(call: Node, src: &str) -> String {
    call.child_by_field_name("function").map(|f| nospace(text(f, src))).unwrap_or_default()
}

/// The names declared by a parameter list, in order.
fn param_names(list: Option<Node>, src: &str) -> Vec<String> {
    let mut out = Vec::new();
    let Some(list) = list else { return out };
    for p in named_children(list) {
        if !matches!(p.kind(), "parameter_declaration" | "variadic_parameter_declaration") {
            continue;
        }
        let mut c = p.walk();
        for n in p.children_by_field_name("name", &mut c) {
            out.push(text(n, src).to_string());
        }
    }
    out
}

/// The parameter list has exactly one parameter, of type `*testing.<kind>`
/// (or the same type from an aliased or dot import).
fn single_testing_param(list: Option<Node>, src: &str, kind: &str) -> bool {
    let Some(list) = list else { return false };
    let ps: Vec<Node> = named_children(list).into_iter().filter(|p| p.kind() == "parameter_declaration").collect();
    if ps.len() != 1 {
        return false;
    }
    let mut c = ps[0].walk();
    if ps[0].children_by_field_name("name", &mut c).count() > 1 {
        return false;
    }
    let ty = ps[0].child_by_field_name("type").map(|t| nospace(text(t, src))).unwrap_or_default();
    let Some(rest) = ty.strip_prefix('*') else { return false };
    rest == kind || rest.rsplit_once('.').is_some_and(|(_, k)| k == kind)
}

/// A parameter type of the testing package: `*testing.T`, `*testing.B`,
/// `*testing.F` or `testing.TB`.
fn is_testing_type(ty: &str) -> bool {
    let t = ty.trim_start_matches('*');
    let last = t.rsplit_once('.').map(|(_, k)| k).unwrap_or(t);
    matches!(last, "T" | "B" | "F" | "TB") && (t.contains('.') || ty.starts_with('*') || last == "TB")
}

/// Go's rule for test names: the prefix, then nothing or a character that is
/// not a lower-case letter (`TestX`, `Test_x`, `Test`, but not `Testx`).
fn is_test_name(name: &str, prefix: &str) -> bool {
    match name.strip_prefix(prefix) {
        Some(rest) => rest.chars().next().is_none_or(|c| !c.is_lowercase()),
        None => false,
    }
}

/// How `go test` shows a subtest name: spaces become underscores.
fn rewrite_name(s: &str) -> String {
    s.chars().map(|c| if c.is_whitespace() { '_' } else { c }).collect()
}

fn is_literal(n: Node) -> bool {
    let n = unparen(n);
    match n.kind() {
        "interpreted_string_literal" | "raw_string_literal" | "int_literal" | "float_literal" | "imaginary_literal"
        | "rune_literal" | "true" | "false" | "nil" => true,
        "unary_expression" => {
            n.child_by_field_name("operator").is_some_and(|o| matches!(o.kind(), "-" | "+"))
                && n.child_by_field_name("operand").is_some_and(is_literal)
        }
        "composite_literal" => n.child_by_field_name("body").is_some_and(is_literal),
        "literal_value" => named_children(n).iter().all(|c| c.kind() == "comment" || is_literal(*c)),
        "literal_element" => named_children(n).iter().all(|c| c.kind() == "comment" || is_literal(*c)),
        "keyed_element" => named_children(n).iter().all(|c| c.kind() == "comment" || is_literal(*c)),
        _ => false,
    }
}

fn const_number(toks: &[String]) -> Option<f64> {
    match toks {
        [t] => t.replace('_', "").parse().ok(),
        [m, t] if m == "-" => t.replace('_', "").parse::<f64>().ok().map(|v| -v),
        _ => None,
    }
}

fn is_bool_lit(n: Node) -> bool {
    matches!(unparen(n).kind(), "true" | "false")
}

fn bin_op<'s>(n: Node, src: &'s str) -> &'s str {
    n.child_by_field_name("operator").map(|o| text(o, src)).unwrap_or("")
}

fn is_predicate(n: Node, src: &str) -> bool {
    let n = unparen(n);
    match n.kind() {
        "binary_expression" => matches!(bin_op(n, src), "==" | "!=" | "<" | "<=" | ">" | ">=" | "&&" | "||"),
        "unary_expression" => bin_op(n, src) == "!",
        _ => false,
    }
}

fn negate(op: &str) -> &'static str {
    match op {
        "==" => "!=",
        "!=" => "==",
        "<" => ">=",
        "<=" => ">",
        ">" => "<=",
        _ => "<",
    }
}

/// Is `name` written as a word (not part of a longer name) followed by `next`
/// in the space-free text `flat`?
fn word_then(flat: &str, name: &str, next: &str) -> bool {
    let pat = format!("{name}{next}");
    flat.match_indices(&pat).any(|(i, _)| {
        i == 0 || !flat.as_bytes()[i - 1].is_ascii_alphanumeric() && !matches!(flat.as_bytes()[i - 1], b'_' | b'.')
    })
}

fn substitute(toks: &[String], binds: &[(String, Vec<String>)]) -> Vec<String> {
    let mut out = Vec::with_capacity(toks.len());
    for (i, t) in toks.iter().enumerate() {
        let prop = i > 0 && toks[i - 1] == ".";
        match binds.iter().find(|(p, _)| p == t).filter(|_| !prop) {
            Some((_, v)) => out.extend(v.iter().cloned()),
            None => out.push(t.clone()),
        }
    }
    out
}

/// `tc . want` becomes `want`: inside a table loop the fields of the loop
/// variable are the parameters of the table.
fn strip_loop_var(toks: &[String], var: &str) -> Vec<String> {
    let mut out = Vec::with_capacity(toks.len());
    let mut i = 0;
    while i < toks.len() {
        if toks[i] == var
            && toks.get(i + 1).is_some_and(|t| t == ".")
            && toks.get(i + 2).is_some_and(|t| t.chars().next().is_some_and(|c| c.is_alphabetic() || c == '_'))
            && (i == 0 || toks[i - 1] != ".")
        {
            out.push(toks[i + 2].clone());
            i += 3;
            continue;
        }
        out.push(toks[i].clone());
        i += 1;
    }
    out
}

// ---------------------------------------------------------------------------
// Skips

/// Why a test does not run: always (`t.Skip()` at the top, `//go:build ignore`)
/// or only in some runs (`t.Skip()` inside an `if`, a build tag).
#[derive(Clone, Debug)]
enum Off {
    Never(String),
    Cond(String),
}

fn pick(own: Option<Off>, inherited: Option<Off>) -> Option<Off> {
    match (own, inherited) {
        (Some(o @ Off::Never(_)), _) => Some(o),
        (_, Some(i @ Off::Never(_))) => Some(i),
        (Some(o), _) => Some(o),
        (None, i) => i,
    }
}

fn off_text(o: &Off) -> String {
    match o {
        Off::Never(s) => {
            let l = s.to_ascii_lowercase();
            if ["skipif", "skipunless", "runif", "conditional", "importorskip"].iter().any(|m| l.contains(m)) {
                "skip: t.Skip".to_string()
            } else {
                s.clone()
            }
        }
        Off::Cond(s) => s.clone(),
    }
}

/// A build constraint before the package clause, or a `_GOOS` / `_GOARCH`
/// file name suffix. `//go:build ignore` means the file is never built.
fn file_off(root: Node, src: &str, path: &str) -> Option<Off> {
    let mut constraint: Option<String> = None;
    for ch in named_children(root) {
        if ch.kind() == "package_clause" {
            break;
        }
        if ch.kind() != "comment" {
            continue;
        }
        let t = text(ch, src).trim().to_string();
        if let Some(expr) = t.strip_prefix("//go:build") {
            constraint = Some(expr.trim().to_string());
        } else if let Some(expr) = t.strip_prefix("// +build").filter(|_| constraint.is_none()) {
            constraint = Some(expr.trim().to_string());
        }
    }
    if let Some(c) = constraint {
        if c == "ignore" {
            return Some(Off::Never("skip: //go:build ignore, the file is never built".to_string()));
        }
        return Some(Off::Cond(format!("conditional build constraint: //go:build {c}")));
    }
    let name = lang::file_name(path);
    let stem = name.strip_suffix("_test.go")?;
    let parts: Vec<&str> = stem.split('_').collect();
    let n = parts.len();
    if n >= 2 {
        let last = parts[n - 1];
        if GOOS.contains(&last) || GOARCH.contains(&last) {
            return Some(Off::Cond(format!("conditional: the file name builds it only for {last}")));
        }
    }
    None
}

// ---------------------------------------------------------------------------
// The file

#[derive(Clone, Copy)]
struct Func<'t> {
    decl: Node<'t>,
    body: Node<'t>,
}

struct Go<'a, 't> {
    src: &'a str,
    path: &'a str,
    helpers: HashMap<String, Func<'t>>,
    methods: HashMap<String, Func<'t>>,
    types: HashMap<String, Node<'t>>,
    vars: HashMap<String, Node<'t>>,
    var_count: HashMap<String, usize>,
    /// Local names of the testify `assert` and `require` packages.
    testify: HashSet<String>,
    /// testify assertions may be called without a package name (dot import, or
    /// the tests of testify's own `assert` and `require` packages).
    testify_bare: bool,
    own_pkg: bool,
    suite_types: HashSet<String>,
    /// Package-level constants with a literal value, written out in checks.
    consts: Vec<(String, Vec<String>)>,
}

/// What a test can see while it is read: testing variables, the suite receiver,
/// `assert.New(t)` objects, local closures and the first value of each local.
#[derive(Default)]
struct Scope<'t> {
    tvars: HashSet<String>,
    recv: Option<String>,
    objs: HashSet<String>,
    closures: HashMap<String, (Vec<String>, Node<'t>)>,
    local_nodes: HashMap<String, Node<'t>>,
    /// Variables of `for ... range` loops (the rows of a table).
    range_vars: HashSet<String>,
}

pub fn extract(path: &str, src: &str, root: Node, error_line: Option<usize>) -> FileTests {
    let mut out = FileTests::empty(path, LANG);
    out.error_line = error_line;
    collect_comments(root, src, &mut out.comments);

    let mut go = Go {
        src,
        path,
        helpers: HashMap::new(),
        methods: HashMap::new(),
        types: HashMap::new(),
        vars: HashMap::new(),
        var_count: HashMap::new(),
        testify: HashSet::new(),
        testify_bare: false,
        own_pkg: false,
        suite_types: HashSet::new(),
        consts: Vec::new(),
    };
    let top = named_children(root);
    for d in &top {
        match d.kind() {
            "package_clause" => {
                let name = named_children(*d).first().map(|n| text(*n, src)).unwrap_or("");
                go.own_pkg = matches!(name, "assert" | "require");
            }
            "import_declaration" => go.imports(*d),
            "function_declaration" => {
                let name = field_text(*d, "name", src);
                if let Some(body) = d.child_by_field_name("body")
                    && go.test_kind(*d).is_none()
                {
                    go.helpers.insert(name, Func { decl: *d, body });
                }
            }
            "method_declaration" => {
                let name = field_text(*d, "name", src);
                if name.starts_with("Test")
                    && d.child_by_field_name("parameters").is_some_and(|p| named_children(p).is_empty())
                {
                    go.suite_types.insert(receiver(*d, src).1);
                }
                if let Some(body) = d.child_by_field_name("body") {
                    go.methods.insert(name, Func { decl: *d, body });
                }
            }
            "type_declaration" => {
                for spec in named_children(*d) {
                    if matches!(spec.kind(), "type_spec" | "type_alias")
                        && let (Some(n), Some(t)) = (spec.child_by_field_name("name"), spec.child_by_field_name("type"))
                    {
                        let tname = text(n, src).to_string();
                        if t.kind() == "struct_type" && nospace(text(t, src)).contains("suite.Suite") {
                            go.suite_types.insert(tname.clone());
                        }
                        go.types.insert(tname, t);
                    }
                }
            }
            "var_declaration" | "const_declaration" => go.top_vars(*d),
            _ => {}
        }
    }
    go.testify_bare |= go.own_pkg;

    let file_skip = file_off(root, src, path);
    let suite_skips = go.suite_setup_skips(&top);
    for d in &top {
        match d.kind() {
            "function_declaration" => {
                let name = field_text(*d, "name", src);
                let Some(body) = d.child_by_field_name("body") else { continue };
                match go.test_kind(*d) {
                    Some(TestKind::Test) => {
                        let scope = go.scope(*d, None);
                        go.build(&name, &name, &[], *d, body, file_skip.clone(), &scope, &mut out.tests);
                    }
                    Some(TestKind::Example) => out.tests.push(go.example(*d, &name, body, file_skip.clone())),
                    None => {
                        let testing = go.has_testing_param(*d);
                        if name.to_ascii_lowercase().contains("test") || testing {
                            out.uncollected.push(Uncollected { name, body: go.toks(body), line: line(*d) });
                        }
                    }
                }
            }
            "method_declaration" => {
                let name = field_text(*d, "name", src);
                let Some(body) = d.child_by_field_name("body") else { continue };
                let (recv, ty) = receiver(*d, src);
                let no_params = param_names(d.child_by_field_name("parameters"), src).is_empty()
                    && d.child_by_field_name("parameters").is_some_and(|p| named_children(p).is_empty());
                if name.starts_with("Test") && no_params {
                    let scope = go.scope(*d, recv);
                    let inherited = pick(suite_skips.get(&ty).cloned(), file_skip.clone());
                    let full = format!("{ty}/{name}");
                    go.build(&name, &full, std::slice::from_ref(&ty), *d, body, inherited, &scope, &mut out.tests);
                } else if name.to_ascii_lowercase().contains("test") {
                    out.uncollected.push(Uncollected { name: format!("{ty}.{name}"), body: go.toks(body), line: line(*d) });
                }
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
        for ch in lang::children(n) {
            stack.push(ch);
        }
    }
}

fn field_text(node: Node, field: &str, src: &str) -> String {
    node.child_by_field_name(field).map(|n| text(n, src).to_string()).unwrap_or_default()
}

/// The receiver variable and the receiver type name (`*Suite[T]` gives `Suite`).
fn receiver(decl: Node, src: &str) -> (Option<String>, String) {
    let Some(list) = decl.child_by_field_name("receiver") else { return (None, String::new()) };
    let Some(p) = named_children(list).into_iter().find(|p| p.kind() == "parameter_declaration") else {
        return (None, String::new());
    };
    let name = p.child_by_field_name("name").map(|n| text(n, src).to_string());
    let ty = p.child_by_field_name("type").map(|t| nospace(text(t, src))).unwrap_or_default();
    let ty = ty.trim_start_matches('*');
    let ty = ty.split('[').next().unwrap_or(ty).to_string();
    (name, ty)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TestKind {
    Test,
    Example,
}

impl<'a, 't> Go<'a, 't> {
    fn toks(&self, n: Node) -> Vec<String> {
        tokens(n, self.src)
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

    /// The receiver variable of a method of a testify suite type: a type with
    /// `TestXxx()` methods or a struct that embeds `suite.Suite`.
    fn suite_recv(&self, decl: Node) -> Option<String> {
        let (recv, ty) = receiver(decl, self.src);
        if self.suite_types.contains(&ty) { recv } else { None }
    }

    fn test_kind(&self, decl: Node) -> Option<TestKind> {
        let name = field_text(decl, "name", self.src);
        let params = decl.child_by_field_name("parameters");
        if decl.child_by_field_name("type_parameters").is_some() {
            return None;
        }
        if (is_test_name(&name, "Test") && single_testing_param(params, self.src, "T"))
            || (is_test_name(&name, "Fuzz") && single_testing_param(params, self.src, "F"))
        {
            return Some(TestKind::Test);
        }
        if is_test_name(&name, "Example") && params.is_some_and(|p| named_children(p).is_empty()) {
            return Some(TestKind::Example);
        }
        None
    }

    fn has_testing_param(&self, decl: Node) -> bool {
        let Some(list) = decl.child_by_field_name("parameters") else { return false };
        named_children(list).iter().any(|p| {
            p.child_by_field_name("type").is_some_and(|t| is_testing_type(&nospace(text(t, self.src))))
        })
    }

    fn imports(&mut self, decl: Node) {
        let mut specs = Vec::new();
        for ch in named_children(decl) {
            match ch.kind() {
                "import_spec" => specs.push(ch),
                "import_spec_list" => specs.extend(named_children(ch).into_iter().filter(|c| c.kind() == "import_spec")),
                _ => {}
            }
        }
        for s in specs {
            let Some(p) = s.child_by_field_name("path") else { continue };
            let path = string_value(p, self.src);
            let last = path.rsplit('/').next().unwrap_or(&path).to_string();
            if !(path.contains("testify/") && matches!(last.as_str(), "assert" | "require")) {
                continue;
            }
            match s.child_by_field_name("name") {
                None => {
                    self.testify.insert(last);
                }
                Some(n) if n.kind() == "dot" => self.testify_bare = true,
                Some(n) if n.kind() == "blank_identifier" => {}
                Some(n) => {
                    self.testify.insert(text(n, self.src).to_string());
                }
            }
        }
    }

    fn top_vars(&mut self, decl: Node<'t>) {
        let mut specs = Vec::new();
        let mut stack = vec![decl];
        while let Some(n) = stack.pop() {
            if matches!(n.kind(), "var_spec" | "const_spec") {
                specs.push(n);
                continue;
            }
            stack.extend(named_children(n));
        }
        for s in specs {
            let mut c = s.walk();
            let names: Vec<String> = s.children_by_field_name("name", &mut c).map(|n| text(n, self.src).to_string()).collect();
            let values: Vec<Node> = s.child_by_field_name("value").map(|v| named_children(v)).unwrap_or_default();
            for (i, n) in names.iter().enumerate() {
                if s.kind() == "const_spec"
                    && values.len() == names.len()
                    && is_literal(values[i])
                    && !self.consts.iter().any(|(k, _)| k == n)
                {
                    self.consts.push((n.clone(), self.toks(values[i])));
                }
                *self.var_count.entry(n.clone()).or_default() += 1;
                if let Some(v) = values.get(i).filter(|_| values.len() == names.len()) {
                    self.vars.entry(n.clone()).or_insert(*v);
                }
            }
        }
    }

    /// Skips in testify `SetupSuite` / `SetupTest` methods reach every test of the suite.
    fn suite_setup_skips(&self, top: &[Node<'t>]) -> HashMap<String, Off> {
        let mut out = HashMap::new();
        for d in top {
            if d.kind() != "method_declaration" {
                continue;
            }
            let name = field_text(*d, "name", self.src);
            if !matches!(name.as_str(), "SetupSuite" | "SetupTest" | "BeforeTest") {
                continue;
            }
            let Some(body) = d.child_by_field_name("body") else { continue };
            let (recv, ty) = receiver(*d, self.src);
            let scope = self.scope(*d, recv);
            let w = Walker::new(self, &scope, HashSet::new());
            let scan = w.scan_skips(body);
            let off = match scan.top {
                Some((_, s)) => Some(Off::Never(s)),
                None => scan.cond.map(Off::Cond),
            };
            if let Some(o) = off {
                out.entry(ty).or_insert(o);
            }
        }
        out
    }

    /// The scope of a test or helper function `func`, read from its whole body.
    fn scope(&self, func: Node<'t>, recv: Option<String>) -> Scope<'t> {
        let src = self.src;
        let mut s = Scope { recv, ..Scope::default() };
        let mut calls: HashSet<String> = HashSet::new();
        let mut stack = vec![func];
        let mut order: Vec<Node> = Vec::new();
        while let Some(n) = stack.pop() {
            order.push(n);
            let mut kids = named_children(n);
            kids.reverse();
            stack.extend(kids);
        }
        for n in order {
            match n.kind() {
                "parameter_declaration" | "variadic_parameter_declaration" => {
                    if n.child_by_field_name("type").is_some_and(|t| is_testing_type(&nospace(text(t, src)))) {
                        let mut c = n.walk();
                        for nm in n.children_by_field_name("name", &mut c) {
                            s.tvars.insert(text(nm, src).to_string());
                        }
                    }
                }
                "call_expression" => {
                    if let Some(f) = n.child_by_field_name("function")
                        && f.kind() == "identifier"
                    {
                        calls.insert(text(f, src).to_string());
                    }
                }
                "range_clause" => {
                    if let Some(l) = n.child_by_field_name("left") {
                        for x in named_children(l) {
                            s.range_vars.insert(text(x, src).to_string());
                        }
                    }
                }
                "short_var_declaration" | "assignment_statement" | "var_spec" => {
                    let (left, right) = binding_sides(n);
                    if left.len() == 1 && right.len() == 1 && left[0].kind() == "identifier" {
                        let name = text(left[0], src).to_string();
                        let r = unparen(right[0]);
                        s.local_nodes.entry(name.clone()).or_insert(r);
                        if r.kind() == "call_expression"
                            && let Some(f) = r.child_by_field_name("function")
                            && f.kind() == "selector_expression"
                            && f.child_by_field_name("field").is_some_and(|x| text(x, src) == "New")
                            && f.child_by_field_name("operand").is_some_and(|o| self.testify.contains(text(o, src)))
                        {
                            s.objs.insert(name.clone());
                        }
                        if r.kind() == "func_literal"
                            && let Some(b) = r.child_by_field_name("body")
                        {
                            s.closures.entry(name).or_insert((param_names(r.child_by_field_name("parameters"), src), b));
                        }
                    }
                }
                _ => {}
            }
        }
        s.closures.retain(|k, _| calls.contains(k));
        s
    }
}

/// The left names and right values of `a, b := x, y`, `a = x` or `var a = x`.
fn binding_sides(n: Node) -> (Vec<Node>, Vec<Node>) {
    match n.kind() {
        "var_spec" => {
            let mut c = n.walk();
            let left: Vec<Node> = n.children_by_field_name("name", &mut c).collect();
            let right = n.child_by_field_name("value").map(|v| named_children(v)).unwrap_or_default();
            (left, right)
        }
        "assignment_statement" => {
            let op = n.child_by_field_name("operator").map(|o| o.kind()).unwrap_or("");
            if op != "=" {
                return (Vec::new(), Vec::new());
            }
            let l = n.child_by_field_name("left").map(|v| named_children(v)).unwrap_or_default();
            let r = n.child_by_field_name("right").map(|v| named_children(v)).unwrap_or_default();
            (l, r)
        }
        _ => {
            let l = n.child_by_field_name("left").map(|v| named_children(v)).unwrap_or_default();
            let r = n.child_by_field_name("right").map(|v| named_children(v)).unwrap_or_default();
            (l, r)
        }
    }
}

/// Plain assignments that are statements of the test body itself:
/// `got := 36.0`, `got = 36.0`, `var got = 36.0`.
fn plain_binds(body: Node, src: &str, toks: impl Fn(Node) -> Vec<String>) -> Vec<crate::suite::Bind> {
    let mut out = Vec::new();
    for st in stmts(body) {
        let specs = match st.kind() {
            "short_var_declaration" | "assignment_statement" => vec![st],
            "var_declaration" => {
                let mut v = Vec::new();
                for c in named_children(st) {
                    match c.kind() {
                        "var_spec" => v.push(c),
                        "var_spec_list" => v.extend(named_children(c).into_iter().filter(|x| x.kind() == "var_spec")),
                        _ => {}
                    }
                }
                v
            }
            _ => continue,
        };
        for s in specs {
            let (left, right) = binding_sides(s);
            for (i, l) in left.iter().enumerate() {
                if l.kind() != "identifier" {
                    continue;
                }
                let value = (right.len() == left.len()).then(|| toks(right[i])).and_then(|t| match t.as_slice() {
                    [one] if crate::suite::const_token(one) => Some(one.clone()),
                    _ => None,
                });
                out.push(crate::suite::Bind { name: text(*l, src).to_string(), line: line(s), value });
            }
        }
    }
    out
}

/// A subtest `t.Run("name", func(t *testing.T) { ... })` with a constant name.
struct Sub<'t> {
    call: Node<'t>,
    name: String,
    body: Option<Node<'t>>,
    /// A named function passed to `t.Run`: it gets its own scope.
    helper: Option<Func<'t>>,
}

/// A table-driven test: the table as a `Param`, and the loop variable whose
/// fields are the table's columns.
struct Table {
    param: Param,
    var: Option<String>,
    skips: usize,
    /// The `if tc.skip { t.Skip() }` statements (by node id) of a table read row by row:
    /// they skip the rows marked in `param.row_skipped`, not the test.
    skip_guards: Vec<usize>,
}

impl<'a, 't> Go<'a, 't> {
    #[allow(clippy::too_many_arguments)]
    fn build(
        &self,
        name: &str,
        full: &str,
        groups: &[String],
        decl: Node<'t>,
        body: Node<'t>,
        inherited: Option<Off>,
        scope: &Scope<'t>,
        out: &mut Vec<TestCase>,
    ) {
        let src = self.src;
        let subs = self.subtests(body, scope);
        let skip_ids: HashSet<usize> = subs.iter().map(|s| s.call.id()).collect();
        let w = Walker::new(self, scope, skip_ids);
        let mut assertions = Vec::new();
        w.walk(body, Ctx::default(), &mut assertions);
        let binds = plain_binds(body, src, |n| self.toks(n));
        crate::suite::flag_constant_subjects(&mut assertions, &binds, &|name| crate::suite::name_lines(body, src, name, &["identifier"]));

        let table = self.table(body, &w);
        let (mut locals, consts) = self.resolved_locals(body, &w.skip_ids);
        // A local bound once to a constant (`want := 90`) is that constant.
        if !consts.is_empty() {
            for a in &mut assertions {
                a.subject = substitute(&a.subject, &consts);
                a.expected = substitute(&a.expected, &consts);
            }
        }
        // A local bound more than once (`err = f()`) is the value it was last
        // given before the check: each `if err != nil` checks its own call.
        let binds = self.bindings(body, &w.skip_ids);
        for a in &mut assertions {
            if !binds.is_empty() {
                a.subject = latest_values(&a.subject, a.line, &binds);
                a.expected = latest_values(&a.expected, a.line, &binds);
            }
            normalize(a);
        }
        for (n, v) in w.helper_locals.take() {
            if !locals.iter().any(|(k, _)| *k == n) {
                locals.push((n, v));
            }
        }
        if let Some(var) = table.as_ref().and_then(|t| t.var.clone()) {
            for a in &mut assertions {
                a.subject = strip_loop_var(&a.subject, &var);
                a.expected = strip_loop_var(&a.expected, &var);
            }
            for (_, v) in &mut locals {
                *v = strip_loop_var(v, &var);
            }
        }

        let first_check = assertions.iter().filter(|a| a.level >= 1).map(|a| a.line).min().unwrap_or(usize::MAX);
        // A table's skip column skips its marked rows (`param.row_skipped`), not the test.
        let scan = match table.as_ref().filter(|t| !t.skip_guards.is_empty()) {
            Some(t) => {
                let ids = w.skip_ids.iter().chain(&t.skip_guards).copied().collect();
                Walker::new(self, scope, ids).scan_skips(body)
            }
            None => w.scan_skips(body),
        };
        let own = match scan.top {
            Some((l, s)) if l <= first_check => Some(Off::Never(s)),
            _ => scan.cond.map(Off::Cond),
        };
        let off = pick(own, inherited);

        let top = stmts(body);
        let early_return = top
            .iter()
            .find(|st| {
                st.kind() == "if_statement"
                    && line(**st) < first_check
                    && st.child_by_field_name("consequence").is_some_and(|c| returns(c) && !w.fails(c))
            })
            .map(|st| line(*st));
        let guarded = top.iter().any(|st| {
            let (s, e) = (st.start_position().row + 1, st.end_position().row + 1);
            st.kind() == "if_statement" && s < first_check && first_check <= e
        });
        let (param, param_skips) = match table {
            Some(t) => (Some(t.param), t.skips),
            None => (None, 0),
        };
        let path: Vec<String> = groups.iter().cloned().chain(std::iter::once(name.to_string())).collect();
        out.push(TestCase {
            file: self.path.to_string(),
            groups: groups.to_vec(),
            name: name.to_string(),
            full: full.to_string(),
            line: line(decl),
            header: lang::first_line(decl, src),
            body: self.toks(body),
            assertions,
            skip: off.as_ref().map(off_text),
            todo: false,
            param,
            param_skips,
            early_return,
            locals,
            guarded,
            skip_if: None,
            removed_if: None,
        });

        let mut seen: HashMap<String, usize> = HashMap::new();
        for s in subs {
            let base = rewrite_name(&s.name);
            let k = seen.entry(base.clone()).or_insert(0);
            let shown = if *k == 0 { base.clone() } else { format!("{base}#{:02}", *k) };
            *k += 1;
            let sub_full = format!("{full}/{shown}");
            let Some(b) = s.body else {
                out.push(self.empty_test(&s.name, &sub_full, &path, s.call, off.clone()));
                continue;
            };
            match s.helper {
                Some(h) => {
                    let hs = self.scope(h.decl, scope.recv.clone());
                    self.build(&s.name, &sub_full, &path, s.call, b, off.clone(), &hs, out);
                }
                None => self.build(&s.name, &sub_full, &path, s.call, b, off.clone(), scope, out),
            }
        }
    }

    fn empty_test(&self, name: &str, full: &str, groups: &[String], at: Node, off: Option<Off>) -> TestCase {
        TestCase {
            file: self.path.to_string(),
            groups: groups.to_vec(),
            name: name.to_string(),
            full: full.to_string(),
            line: line(at),
            header: lang::first_line(at, self.src),
            body: self.toks(at),
            assertions: Vec::new(),
            skip: off.as_ref().map(off_text),
            todo: false,
            param: None,
            param_skips: 0,
            early_return: None,
            locals: Vec::new(),
            guarded: false,
            skip_if: None,
            removed_if: None,
        }
    }

    /// `func ExampleX() { ...; // Output: 42 }`: `go test` runs it and compares
    /// what it prints with the comment. Without the comment it is only compiled.
    fn example(&self, decl: Node<'t>, name: &str, body: Node<'t>, inherited: Option<Off>) -> TestCase {
        let mut comments = Vec::new();
        let mut stack = vec![body];
        while let Some(n) = stack.pop() {
            if n.kind() == "comment" {
                comments.push(n);
                continue;
            }
            stack.extend(lang::children(n));
        }
        comments.sort_by_key(|c| c.start_byte());
        let strip = |c: &Node| text(*c, self.src).trim_start_matches("//").trim().to_string();
        let start = comments.iter().rposition(|c| {
            let l = strip(c).to_ascii_lowercase();
            l.starts_with("output:") || l.starts_with("unordered output:")
        });
        let mut t = self.empty_test(name, name, &[], decl, inherited);
        t.body = self.toks(body);
        let Some(i) = start else {
            if t.skip.is_none() {
                t.skip = Some("never runs: an example without an // Output: comment is only compiled".to_string());
            }
            return t;
        };
        let first = strip(&comments[i]);
        let unordered = first.to_ascii_lowercase().starts_with("unordered");
        let mut lines = vec![first.split_once(':').map(|(_, r)| r.trim().to_string()).unwrap_or_default()];
        for c in &comments[i + 1..] {
            lines.push(strip(c));
        }
        let want = lines.join("\n").trim().to_string();
        t.assertions.push(Assertion {
            family: "output".to_string(),
            level: if unordered { 2 } else { 3 },
            subject: vec!["stdout".to_string()],
            expected: vec![format!("S:{want}")],
            symmetric: false,
            note: unordered.then(|| "the output may come in any order".to_string()),
            text: lang::first_line(comments[i], self.src),
            line: line(comments[i]),
            loose_subject: false,
            guard: None,
        });
        t
    }

    /// Subtests with a constant name that are not inside a loop.
    fn subtests(&self, body: Node<'t>, scope: &Scope<'t>) -> Vec<Sub<'t>> {
        let mut out = Vec::new();
        self.find_subs(body, false, scope, &mut out);
        out
    }

    fn find_subs(&self, n: Node<'t>, in_loop: bool, scope: &Scope<'t>, out: &mut Vec<Sub<'t>>) {
        if n.kind() == "call_expression"
            && !in_loop
            && let Some(s) = self.subtest(n, scope)
        {
            out.push(s);
            return;
        }
        let in_loop = in_loop || n.kind() == "for_statement";
        for ch in named_children(n) {
            self.find_subs(ch, in_loop, scope, out);
        }
    }

    fn subtest(&self, call: Node<'t>, scope: &Scope<'t>) -> Option<Sub<'t>> {
        let (op, name) = callee(call, self.src);
        if name != "Run" {
            return None;
        }
        let op = unparen(op?);
        let ok = match op.kind() {
            "identifier" => {
                let o = text(op, self.src);
                scope.tvars.contains(o) || scope.recv.as_deref() == Some(o)
            }
            "call_expression" => callee(op, self.src).1 == "T" && args(op).is_empty(),
            _ => false,
        };
        let a = args(call);
        if !ok || a.len() != 2 || !is_string(a[0]) {
            return None;
        }
        let name = string_value(a[0], self.src);
        let f = unparen(a[1]);
        let (body, helper) = match f.kind() {
            "func_literal" => (f.child_by_field_name("body"), None),
            "identifier" => match self.helpers.get(text(f, self.src)) {
                Some(h) => (Some(h.body), Some(*h)),
                None => (None, None),
            },
            _ => (None, None),
        };
        Some(Sub { call, name, body, helper })
    }

    /// Every binding of a name that is bound more than once in the test: name,
    /// line and value (`a, b = f()` gives `a` the value `f() #0`).
    fn bindings(&self, body: Node<'t>, skip_ids: &HashSet<usize>) -> Vec<(String, usize, Vec<String>)> {
        let mut out: Vec<(String, usize, Vec<String>)> = Vec::new();
        let mut stack = vec![body];
        while let Some(n) = stack.pop() {
            if skip_ids.contains(&n.id()) {
                continue;
            }
            if matches!(n.kind(), "short_var_declaration" | "assignment_statement" | "var_spec") {
                let (left, right) = binding_sides(n);
                for (i, l) in left.iter().enumerate() {
                    let name = text(*l, self.src);
                    if l.kind() != "identifier" || name == "_" {
                        continue;
                    }
                    let v = if right.len() == left.len() {
                        self.toks(right[i])
                    } else if right.len() == 1 {
                        let mut v = self.toks(right[0]);
                        v.push(format!("#{i}"));
                        v
                    } else {
                        continue;
                    };
                    out.push((name.to_string(), line(n), v));
                }
            }
            stack.extend(named_children(n));
        }
        let mut count: HashMap<&str, usize> = HashMap::new();
        for (n, _, _) in &out {
            *count.entry(n.as_str()).or_default() += 1;
        }
        let multi: HashSet<String> = count.into_iter().filter(|(_, c)| *c > 1).map(|(n, _)| n.to_string()).collect();
        out.retain(|(n, _, v)| multi.contains(n) && v.len() < 200 && !v.contains(n));
        out
    }

    /// `locals`, with each value written out through the locals bound before
    /// it that are bound only once: `got := err.Error()` after `_, err := f()`
    /// gives `got` the value `f() #1 . Error ( )`.
    /// Also returns the locals bound once to a one-token constant.
    fn resolved_locals(&self, body: Node<'t>, skip_ids: &HashSet<usize>) -> (Locals, Locals) {
        let mut counts: HashMap<String, usize> = HashMap::new();
        let mut stack = vec![body];
        while let Some(n) = stack.pop() {
            if matches!(n.kind(), "short_var_declaration" | "assignment_statement" | "var_spec") {
                for l in binding_sides(n).0 {
                    *counts.entry(text(l, self.src).to_string()).or_default() += 1;
                }
            }
            if n.kind() == "range_clause"
                && let Some(l) = n.child_by_field_name("left")
            {
                for x in named_children(l) {
                    *counts.entry(text(x, self.src).to_string()).or_default() += 2;
                }
            }
            stack.extend(named_children(n));
        }
        let mut out: Vec<(String, Vec<String>)> = Vec::new();
        for (n, v) in self.locals(body, skip_ids) {
            let once: Vec<(String, Vec<String>)> =
                out.iter().filter(|(k, _)| *k != n && counts.get(k) == Some(&1)).cloned().collect();
            let r = substitute(&v, &once);
            out.push((n, if r.len() < 400 { r } else { v }));
        }
        let consts = out
            .iter()
            .filter(|(k, v)| {
                counts.get(k) == Some(&1)
                    && matches!(v.as_slice(), [t] if t.starts_with("S:") || t.parse::<f64>().is_ok() || matches!(t.as_str(), "true" | "false"))
            })
            .cloned()
            .collect();
        (out, consts)
    }

    /// `name = value` bindings in a test body, first one wins. `a, b := f()`
    /// binds `a` to `f() #0` and `b` to `f() #1`.
    fn locals(&self, body: Node<'t>, skip_ids: &HashSet<usize>) -> Vec<(String, Vec<String>)> {
        let mut out: Vec<(String, Vec<String>)> = Vec::new();
        let mut stack = vec![body];
        while let Some(n) = stack.pop() {
            if skip_ids.contains(&n.id()) {
                continue;
            }
            if matches!(n.kind(), "short_var_declaration" | "assignment_statement" | "var_spec") {
                let (left, right) = binding_sides(n);
                for (i, l) in left.iter().enumerate() {
                    if l.kind() != "identifier" {
                        continue;
                    }
                    let name = text(*l, self.src).to_string();
                    if name == "_" || out.iter().any(|(k, _)| *k == name) {
                        continue;
                    }
                    let v = if right.len() == left.len() {
                        self.toks(right[i])
                    } else if right.len() == 1 && left.len() > 1 {
                        let mut v = self.toks(right[0]);
                        v.push(format!("#{i}"));
                        v
                    } else {
                        continue;
                    };
                    out.push((name, v));
                }
            }
            let mut kids = named_children(n);
            kids.reverse();
            stack.extend(kids);
        }
        out
    }

    /// The table of a table-driven test: the first `for ... range` over a
    /// literal table whose body checks something.
    /// Other loops over tables with the same columns and loop variable (not
    /// inside the first one) add their rows; the table is then not compared row
    /// by row, and neither is a table next to another table loop.
    fn table(&self, body: Node<'t>, w: &Walker<'_, 'a, 't>) -> Option<Table> {
        let mut loops: Vec<(Node<'t>, Node<'t>, Node<'t>, bool)> = Vec::new();
        let mut stack = vec![body];
        let mut found = Vec::new();
        while let Some(n) = stack.pop() {
            if w.skip_ids.contains(&n.id()) {
                continue;
            }
            if n.kind() == "for_statement" {
                found.push(n);
            }
            let mut kids = named_children(n);
            kids.reverse();
            stack.extend(kids);
        }
        for f in found {
            let Some(rc) = named_children(f).into_iter().find(|c| c.kind() == "range_clause") else { continue };
            let Some(right) = rc.child_by_field_name("right") else { continue };
            let Some(lb) = f.child_by_field_name("body") else { continue };
            if !w.has_checks(lb) {
                continue;
            }
            if let Some((lit, fixed)) = self.resolve_table(right, body) {
                loops.push((f, rc, lit, fixed));
            }
        }
        let (first, rc, lit, fixed) = *loops.first()?;
        let inside = |n: Node| n.start_byte() >= first.start_byte() && n.end_byte() <= first.end_byte();
        let others: Vec<_> = loops[1..].iter().filter(|l| !inside(l.0)).collect();
        let mut t = self.one_table(rc, lit, fixed && others.is_empty(), body, w.scope)?;
        // A `break` or `return` that every pass reaches runs the first row only; `row_src`
        // keeps every row written (see `analyze::stops_after_first_row`).
        let stops = |s: &Node| matches!(s.kind(), "break_statement" | "return_statement");
        if first.child_by_field_name("body").is_some_and(|b| stmts(b).iter().any(stops))
            && let Some(r) = t.param.rows.as_mut()
        {
            r.truncate(1);
            t.param.row_skipped.truncate(1);
        }
        for (_, orc, olit, _) in others {
            let Some(o) = self.one_table(*orc, *olit, false, body, w.scope) else { continue };
            if o.param.names != t.param.names || o.var != t.var {
                continue;
            }
            let n = t.param.rows.as_ref().map_or(0, |r| r.len());
            t.param.rows = match (t.param.rows.take(), o.param.rows) {
                (Some(mut a), Some(b)) => {
                    a.extend(b);
                    Some(a)
                }
                _ => None,
            };
            if !t.param.row_skipped.is_empty() || !o.param.row_skipped.is_empty() {
                t.param.row_skipped.resize(n, false);
                t.param.row_skipped.extend(o.param.row_skipped);
            }
            t.param.row_src.clear();
            t.param.table.extend(o.param.table);
            t.skips += o.skips;
            t.skip_guards.extend(o.skip_guards);
        }
        Some(t)
    }

    /// The table of one loop over the literal `lit`.
    fn one_table(&self, rc: Node<'t>, lit: Node<'t>, single: bool, body: Node<'t>, scope: &Scope<'t>) -> Option<Table> {
        let fixed = true;
        let left: Vec<String> = rc
            .child_by_field_name("left")
            .map(|l| named_children(l).iter().map(|x| text(*x, self.src).to_string()).collect())
            .unwrap_or_default();
        let ty = lit.child_by_field_name("type")?;
        let lv = lit.child_by_field_name("body")?;
        let (is_map, elem) = match ty.kind() {
            "slice_type" | "array_type" | "implicit_length_array_type" => (false, ty.child_by_field_name("element")?),
            "map_type" => (true, ty.child_by_field_name("value")?),
            _ => return None,
        };
        let key_var = if is_map { left.first().cloned().filter(|k| k != "_") } else { None };
        let val_var = left.get(1).cloned().filter(|v| v != "_");
        let fields = self.struct_fields(elem, body);
        let elems: Vec<Node> = named_children(lv).into_iter().filter(|c| c.kind() != "comment").collect();
        let structish = fields.is_some()
            || elems.iter().any(|e| {
                let v = if e.kind() == "keyed_element" { e.child_by_field_name("value") } else { Some(*e) };
                v.and_then(|v| struct_body(v)).is_some()
            });
        let mut names: Vec<String> = fields.clone().unwrap_or_default();
        let mut rows: Option<Vec<Row>> = Some(Vec::new());
        let mut row_src = Vec::new();
        for e in &elems {
            row_src.push((line(*e), snippet(*e, self.src)));
            let (key, val) = if e.kind() == "keyed_element" {
                if !is_map {
                    rows = None;
                    continue;
                }
                (e.child_by_field_name("key"), e.child_by_field_name("value"))
            } else {
                (None, Some(*e))
            };
            let Some(val) = val else {
                rows = None;
                continue;
            };
            let mut pairs: Vec<(String, Vec<String>)> = Vec::new();
            if let (Some(k), Some(kv)) = (key, key_var.as_ref()) {
                pairs.push((kv.clone(), self.toks(k)));
            }
            let row = if structish {
                match struct_body(val).and_then(|b| self.struct_row(b, fields.as_deref())) {
                    Some(StructRow::Keyed(p)) => {
                        for (k, _) in &p {
                            if fields.is_none() && !names.contains(k) {
                                names.push(k.clone());
                            }
                        }
                        pairs.extend(p);
                        Some(Row::Keyed(pairs))
                    }
                    Some(StructRow::Positional(v)) if pairs.is_empty() => Some(Row::Positional(v)),
                    _ => None,
                }
            } else if is_map {
                key.map(|k| Row::Positional(vec![self.toks(k), self.toks(val)]))
            } else {
                Some(Row::Positional(vec![self.toks(val)]))
            };
            match (row, rows.as_mut()) {
                (Some(r), Some(rs)) => rs.push(r),
                _ => rows = None,
            }
        }
        if !structish {
            names = if is_map { vec![key_var.clone().unwrap_or_default(), val_var.clone().unwrap_or_default()] } else { vec![val_var.clone().unwrap_or_default()] };
        } else if let Some(k) = &key_var {
            names.insert(0, k.clone());
        }
        // Rows marked to be skipped: `if tc.skip { t.Skip() }` in the loop.
        let (skip_fields, mut skip_guards) = match (structish, &val_var) {
            (true, Some(v)) => self.skip_fields(rc.parent().unwrap_or(rc), v, scope),
            _ => (Vec::new(), Vec::new()),
        };
        let mut row_skipped = Vec::new();
        // The guard skips just the marked rows only when the rows say which ones: a table
        // read row by row, bound once, the only one of the test, its flag a literal in each.
        let mut rows_say = single && rows.is_some();
        if let Some(rs) = &rows
            && !skip_fields.is_empty()
        {
            for r in rs {
                let vals: Vec<(String, Vec<String>)> = match r {
                    Row::Keyed(p) => p.clone(),
                    Row::Positional(v) => names.iter().cloned().zip(v.iter().cloned()).collect(),
                };
                let flags: Vec<&Vec<String>> = vals.iter().filter(|(k, _)| skip_fields.contains(k)).map(|(_, v)| v).collect();
                rows_say &= flags.iter().all(|v| literal_flag(v));
                row_skipped.push(flags.iter().any(|v| sets_skip(v)));
            }
        }
        if !rows_say {
            skip_guards.clear();
        }
        let skips = row_skipped.iter().filter(|s| **s).count();
        let row_src = if single && fixed && rows.is_some() { row_src } else { Vec::new() };
        let var = if structish { val_var } else { None };
        Some(Table {
            param: Param { names, rows, row_skipped, row_src, table: self.toks(lit), axes: Vec::new() },
            var,
            skips,
            skip_guards,
        })
    }

    /// The literal table a loop ranges over, and whether it is fixed: written in
    /// the loop, or a name bound once (in the test, else at package level) and
    /// never changed.
    fn resolve_table(&self, n: Node<'t>, body: Node<'t>) -> Option<(Node<'t>, bool)> {
        let n = unparen(n);
        if n.kind() == "composite_literal" {
            return Some((n, true));
        }
        if n.kind() != "identifier" {
            return None;
        }
        let name = text(n, self.src);
        let mut first: Option<Node> = None;
        let mut count = 0usize;
        let mut stack = vec![body];
        while let Some(x) = stack.pop() {
            if matches!(x.kind(), "short_var_declaration" | "assignment_statement" | "var_spec") {
                let (left, right) = binding_sides(x);
                for (i, l) in left.iter().enumerate() {
                    if text(*l, self.src) == name {
                        count += 1;
                        if first.is_none() && right.len() == left.len() {
                            first = Some(right[i]);
                        }
                    }
                }
            }
            stack.extend(named_children(x));
        }
        let flat = nospace(text(body, self.src));
        if let Some(v) = first {
            let v = unparen(v);
            let fixed = count == 1 && !word_then(&flat, name, "[") && !word_then(&flat, name, "=append(");
            return (v.kind() == "composite_literal").then_some((v, fixed));
        }
        let v = unparen(*self.vars.get(name)?);
        let whole = nospace(self.src);
        let fixed = self.var_count.get(name) == Some(&1) && !word_then(&whole, name, "[") && !word_then(&whole, name, "=");
        (v.kind() == "composite_literal").then_some((v, fixed))
    }

    /// Field names of a struct element type: written inline, or a named type
    /// declared in the file or in the test.
    fn struct_fields(&self, ty: Node<'t>, body: Node<'t>) -> Option<Vec<String>> {
        let mut ty = ty;
        for _ in 0..4 {
            match ty.kind() {
                "pointer_type" => ty = named_children(ty).into_iter().next()?,
                "struct_type" => return Some(self.fields_of(ty)),
                "type_identifier" => {
                    let name = text(ty, self.src);
                    ty = self.local_type(body, name).or_else(|| self.types.get(name).copied())?;
                }
                _ => return None,
            }
        }
        None
    }

    fn local_type(&self, body: Node<'t>, name: &str) -> Option<Node<'t>> {
        let mut stack = vec![body];
        while let Some(n) = stack.pop() {
            if n.kind() == "type_spec"
                && n.child_by_field_name("name").is_some_and(|x| text(x, self.src) == name)
            {
                return n.child_by_field_name("type");
            }
            stack.extend(named_children(n));
        }
        None
    }

    fn fields_of(&self, st: Node) -> Vec<String> {
        let mut out = Vec::new();
        let Some(list) = named_children(st).into_iter().find(|c| c.kind() == "field_declaration_list") else {
            return out;
        };
        for fd in named_children(list) {
            if fd.kind() != "field_declaration" {
                continue;
            }
            let mut c = fd.walk();
            let names: Vec<String> = fd.children_by_field_name("name", &mut c).map(|n| text(n, self.src).to_string()).collect();
            if names.is_empty() {
                // An embedded field is named after its type.
                if let Some(t) = fd.child_by_field_name("type") {
                    let t = nospace(text(t, self.src));
                    out.push(t.rsplit('.').next().unwrap_or(&t).to_string());
                }
            } else {
                out.extend(names);
            }
        }
        out
    }

    fn struct_row(&self, lv: Node<'t>, fields: Option<&[String]>) -> Option<StructRow> {
        let els: Vec<Node> = named_children(lv).into_iter().filter(|c| c.kind() != "comment").collect();
        if els.iter().all(|e| e.kind() == "keyed_element") {
            let mut pairs = Vec::new();
            for e in els {
                let k = bare_ident(e.child_by_field_name("key")?, self.src)?;
                pairs.push((k, self.toks(e.child_by_field_name("value")?)));
            }
            return Some(StructRow::Keyed(pairs));
        }
        if els.iter().all(|e| e.kind() == "literal_element") {
            let vals: Vec<Vec<String>> = els.iter().map(|e| self.toks(*e)).collect();
            if let Some(f) = fields.filter(|f| f.len() == vals.len()) {
                return Some(StructRow::Keyed(f.iter().cloned().zip(vals).collect()));
            }
            return Some(StructRow::Positional(vals));
        }
        None
    }

    /// Fields `F` of the loop variable `v` such that the loop body skips the
    /// case when `v.F` is set: `if tc.skip { t.Skip() }`, `if tc.skip != "" {...}`.
    /// Also the ids of those `if` statements that skip just the row's subtest: inside the
    /// `t.Run` closure, doing nothing but skip, in a loop that never sets `v` or its fields.
    fn skip_fields(&self, for_stmt: Node<'t>, v: &str, scope: &Scope<'t>) -> (Vec<String>, Vec<usize>) {
        let mut out = Vec::new();
        let mut guards = Vec::new();
        let w = Walker::new(self, scope, HashSet::new());
        let mut stack = vec![for_stmt];
        while let Some(n) = stack.pop() {
            if n.kind() == "if_statement"
                && let (Some(c), Some(b)) = (n.child_by_field_name("condition"), n.child_by_field_name("consequence"))
                && w.scan_skips_any(b)
            {
                let c = unparen(c);
                let compared = c.kind() == "binary_expression" && bin_op(c, self.src) == "!=";
                let sel = if compared { c.child_by_field_name("left") } else { Some(c) };
                if let Some(s) = sel.map(unparen)
                    && s.kind() == "selector_expression"
                    && s.child_by_field_name("operand").is_some_and(|o| text(o, self.src) == v)
                    && let Some(f) = s.child_by_field_name("field")
                {
                    out.push(text(f, self.src).to_string());
                    // Exactly the rows `sets_skip` marks: a true flag or a non-empty reason.
                    let unset = !compared
                        || c.child_by_field_name("right").is_some_and(|r| matches!(text(unparen(r), self.src), "\"\"" | "``" | "false"));
                    let only_skips = stmts(b).iter().all(|st| {
                        st.kind() == "return_statement"
                            || (st.kind() == "expression_statement"
                                && named_children(*st).into_iter().all(|e| w.is_skip_call(unparen(e))))
                    });
                    if unset && only_skips && n.child_by_field_name("alternative").is_none() && in_subtest(n, for_stmt, self.src) {
                        guards.push(n.id());
                    }
                }
            }
            stack.extend(named_children(n));
        }
        if !guards.is_empty() && self.sets_var(for_stmt, v) {
            guards.clear();
        }
        (out, guards)
    }

    /// Does the loop `for_stmt` assign to its row variable `v` or to a field of it
    /// (`tc.skip = "x"`, `tc = other`)? A copy `tc := tc` does not count.
    fn sets_var(&self, for_stmt: Node<'t>, v: &str) -> bool {
        let field = format!("{v}.");
        let mut stack = vec![for_stmt];
        while let Some(n) = stack.pop() {
            let targets = match n.kind() {
                "assignment_statement" | "short_var_declaration" => n.child_by_field_name("left").map(named_children).unwrap_or_default(),
                "inc_statement" | "dec_statement" => named_children(n),
                _ => Vec::new(),
            };
            let copy = n.kind() == "short_var_declaration" && n.child_by_field_name("right").is_some_and(|r| text(r, self.src) == v);
            if targets.iter().any(|t| {
                let t = nospace(text(*t, self.src));
                (t == v && !copy) || t.starts_with(&field)
            }) {
                return true;
            }
            stack.extend(named_children(n));
        }
        false
    }
}

enum StructRow {
    Keyed(Vec<(String, Vec<String>)>),
    Positional(Vec<Vec<String>>),
}

/// The `{...}` of a table row: `{...}`, `T{...}` or `&T{...}`.
fn struct_body(n: Node) -> Option<Node> {
    let mut n = n;
    for _ in 0..4 {
        match n.kind() {
            "literal_element" => n = named_children(n).into_iter().find(|c| c.kind() != "comment")?,
            "literal_value" => return Some(n),
            "composite_literal" => return n.child_by_field_name("body"),
            "unary_expression" => n = n.child_by_field_name("operand")?,
            _ => return None,
        }
    }
    None
}

/// Does `n` sit in the closure of a `t.Run(name, func(...) {...})` inside the loop `for_stmt`?
/// A skip there ends that subtest only; one straight in the loop ends the whole test.
fn in_subtest(n: Node, for_stmt: Node, src: &str) -> bool {
    let mut cur = n.parent();
    while let Some(p) = cur.filter(|p| p.id() != for_stmt.id()) {
        if p.kind() == "func_literal"
            && let Some(call) = p.parent().and_then(|a| a.parent()).filter(|c| c.kind() == "call_expression")
            && call.child_by_field_name("function").is_some_and(|f| {
                f.kind() == "selector_expression" && f.child_by_field_name("field").is_some_and(|x| text(x, src) == "Run")
            })
        {
            return true;
        }
        cur = p.parent();
    }
    false
}

/// A skip field value written as a literal (`true`, `false`, a string), so the row says
/// itself whether it is skipped.
fn literal_flag(v: &[String]) -> bool {
    matches!(v, [t] if t == "true" || t == "false" || t.starts_with("S:"))
}

/// A skip field value that skips the row: `true` or a non-empty string.
fn sets_skip(v: &[String]) -> bool {
    match v {
        [t] => t == "true" || t.strip_prefix("S:").is_some_and(|s| !s.is_empty()),
        _ => false,
    }
}


/// Does this block hold a `return`, outside function literals?
fn returns(block: Node) -> bool {
    let mut stack = vec![block];
    while let Some(n) = stack.pop() {
        match n.kind() {
            "return_statement" => return true,
            "func_literal" => continue,
            _ => stack.extend(named_children(n)),
        }
    }
    false
}

/// Skip calls found in a test body.
#[derive(Default)]
struct SkipScan {
    /// The first skip outside any `if`, `switch` or `select`: line and text.
    top: Option<(usize, String)>,
    /// The first skip inside one, named by the first line of that statement.
    cond: Option<String>,
}

const TESTIFY: &[&str] = &[
    "Equal", "EqualValues", "Exactly", "JSONEq", "YAMLEq", "ElementsMatch", "Same", "EqualExportedValues",
    "NotEqual", "NotEqualValues", "NotSame", "NotElementsMatch", "EqualError", "ErrorContains", "InDelta",
    "InEpsilon", "WithinDuration", "InDeltaSlice", "InEpsilonSlice", "InDeltaMapValues", "WithinRange", "Nil",
    "NoError", "NotNil", "Error", "Zero", "NotZero", "Empty", "NotEmpty", "True", "False", "Len", "Contains",
    "NotContains", "Subset", "NotSubset", "Greater", "GreaterOrEqual", "Less", "LessOrEqual", "Positive",
    "Negative", "IsType", "IsNotType", "Implements", "NotImplements", "ErrorIs", "NotErrorIs", "ErrorAs",
    "NotErrorAs", "Regexp", "NotRegexp", "Panics", "PanicsWithValue", "PanicsWithError", "NotPanics",
    "Eventually", "EventuallyWithT", "Never", "Condition", "Fail", "FailNow", "FileExists", "NoFileExists",
    "DirExists", "NoDirExists", "FileEmpty", "FileNotEmpty", "IsIncreasing", "IsDecreasing", "IsNonIncreasing",
    "IsNonDecreasing", "HTTPSuccess", "HTTPRedirect", "HTTPError", "HTTPStatusCode", "HTTPBodyContains",
    "HTTPBodyNotContains",
];

/// The testify assertion a method name stands for (`Equalf` is `Equal`).
fn testify_base(name: &str) -> Option<&'static str> {
    let find = |n: &str| TESTIFY.iter().copied().find(|k| *k == n);
    find(name).or_else(|| name.strip_suffix('f').and_then(find))
}

struct Walker<'w, 'a, 't> {
    go: &'w Go<'a, 't>,
    scope: &'w Scope<'t>,
    skip_ids: HashSet<usize>,
    /// Locals of inlined helpers, with the helper's parameters replaced.
    helper_locals: RefCell<Vec<(String, Vec<String>)>>,
}

impl<'w, 'a, 't> Walker<'w, 'a, 't> {
    fn new(go: &'w Go<'a, 't>, scope: &'w Scope<'t>, skip_ids: HashSet<usize>) -> Self {
        Walker { go, scope, skip_ids, helper_locals: RefCell::new(Vec::new()) }
    }

    fn src(&self) -> &'a str {
        self.go.src
    }

    /// A testing variable: a `*testing.T` (or B, F, TB) parameter, or `s.T()`.
    fn is_tvar(&self, n: Node) -> bool {
        let n = unparen(n);
        match n.kind() {
            "identifier" => self.scope.tvars.contains(text(n, self.src())),
            "call_expression" => callee(n, self.src()).1 == "T" && args(n).is_empty(),
            _ => false,
        }
    }

    fn method_on_tvar(&self, call: Node, names: &[&str]) -> bool {
        let (op, name) = callee(call, self.src());
        names.contains(&name.as_str()) && op.is_some_and(|o| self.is_tvar(o))
    }

    /// Does this node make a check that can fail?
    fn has_checks(&self, n: Node<'t>) -> bool {
        let mut v = Vec::new();
        self.walk(n, Ctx::default(), &mut v);
        v.iter().any(|a| a.level >= 1)
    }

    fn is_skip_call(&self, call: Node) -> bool {
        call.kind() == "call_expression" && self.method_on_tvar(call, SKIP_METHODS)
    }

    // -- walking ------------------------------------------------------------

    /// A `for` that ranges over an empty literal (`[]string{}`, `map[string]int{}`, `0`), or
    /// over a name bound once to one that no code changes.
    fn ranges_over_nothing(&self, node: Node<'t>) -> bool {
        let Some(range) = named_children(node).into_iter().find(|c| c.kind() == "range_clause") else { return false };
        let Some(right) = range.child_by_field_name("right").map(unparen) else { return false };
        if right.kind() == "int_literal" {
            return text(right, self.src()).trim_start_matches('0').is_empty();
        }
        let empty = |v: Node| v.kind() == "composite_literal" && v.child_by_field_name("body").is_some_and(|b| named_children(b).iter().all(|c| c.kind() == "comment"));
        if right.kind() == "composite_literal" {
            return empty(right);
        }
        // shortcut: an empty literal written `{ }` is not looked up by name; gofmt writes `{}`.
        if right.kind() != "identifier" || !self.src().contains("{}") {
            return false;
        }
        let mut f = node.parent();
        while let Some(x) = f.filter(|x| !matches!(x.kind(), "function_declaration" | "method_declaration" | "func_literal")) {
            f = x.parent();
        }
        let Some(body) = f.and_then(|x| x.child_by_field_name("body")) else { return false };
        self.go.resolve_table(right, body).is_some_and(|(v, fixed)| fixed && empty(v))
    }

    fn walk(&self, node: Node<'t>, ctx: Ctx, out: &mut Vec<Assertion>) {
        if self.skip_ids.contains(&node.id()) {
            return;
        }
        match node.kind() {
            "block" | "statement_list" => self.walk_block(node, ctx, false, out),
            "if_statement" => self.walk_if(node, ctx, out),
            "expression_switch_statement" => self.walk_switch(node, ctx, out),
            "call_expression" => self.call(node, ctx, out),
            // `for _, in := range []string{} { ... }`: the body never runs.
            "for_statement" if self.ranges_over_nothing(node) => {
                for ch in named_children(node) {
                    self.walk(ch, Ctx { dead: true, ..ctx }, out);
                }
            }
            "func_literal" => {
                if let Some(b) = node.child_by_field_name("body") {
                    self.walk(b, ctx, out);
                }
            }
            "short_var_declaration" => {
                // A closure inlined where it is called is not read where it is defined.
                let (left, right) = binding_sides(node);
                if left.len() == 1
                    && right.len() == 1
                    && unparen(right[0]).kind() == "func_literal"
                    && self.scope.closures.contains_key(text(left[0], self.src()))
                {
                    return;
                }
                for ch in named_children(node) {
                    self.walk(ch, ctx, out);
                }
            }
            "comment" | "interpreted_string_literal" | "raw_string_literal" | "identifier" => {}
            _ => {
                for ch in named_children(node) {
                    self.walk(ch, ctx, out);
                }
            }
        }
    }

    /// Statements in order; after one that always leaves the test (`return`,
    /// `t.Skip()`, `t.FailNow()`, `panic`) nothing runs. With `skip_fails`, the
    /// failing calls are left out: they were read as the check of an `if`.
    fn walk_block(&self, block: Node<'t>, ctx: Ctx, skip_fails: bool, out: &mut Vec<Assertion>) {
        let mut c = ctx;
        for st in stmts(block) {
            let failing = skip_fails && st.kind() == "expression_statement" && self.stmt_fails(st, 0);
            let before = out.len();
            if !failing {
                self.walk(st, c, out);
            }
            if self.exits(st) {
                c.unreachable = true;
            } else if c.guard.is_none()
                && !out[before..].iter().any(|a| a.level >= 1)
                && let Some(g) = self.leaves_if(st)
            {
                c.guard = Some((g, line(st)));
            }
        }
    }

    /// `if cond { return }` in the test itself, or `if cond { continue }` in a loop
    /// over a literal table: an `if` without `else` whose block only leaves and
    /// does not fail. What comes after it in the same block runs only on some
    /// paths. `if !assert.NoError(t, err) { return }` leaves only after a failure.
    fn leaves_if(&self, st: Node<'t>) -> Option<crate::suite::Guard> {
        use crate::suite::Guard;
        if st.kind() != "if_statement" || st.child_by_field_name("alternative").is_some() {
            return None;
        }
        let cond = st.child_by_field_name("condition")?;
        if matches!(unparen(cond).kind(), "true" | "false") || self.is_check_cond(cond) {
            return None;
        }
        // The caller saw no check in it; a failing call was read as the `if`'s own check.
        let cons = st.child_by_field_name("consequence")?;
        if self.fails(cons) {
            return None;
        }
        let last = *stmts(cons).last()?;
        let mut up = st.parent();
        let is_fn = |k: &str| matches!(k, "function_declaration" | "method_declaration" | "func_literal");
        match last.kind() {
            "return_statement" => {
                while let Some(p) = up {
                    if is_fn(p.kind()) {
                        // The test, or a subtest `t.Run(name, func(t *testing.T) {...})`.
                        let subtest = p.kind() == "func_literal"
                            && p.parent().and_then(|a| a.parent()).is_some_and(|c| c.kind() == "call_expression" && callee(c, self.src()).1 == "Run");
                        return (p.kind() != "func_literal" || subtest).then_some(Guard::Return);
                    }
                    up = p.parent();
                }
                None
            }
            "continue_statement" | "break_statement" => {
                while let Some(p) = up {
                    match p.kind() {
                        "for_statement" => {
                            let range = named_children(p).into_iter().find(|c| c.kind() == "range_clause")?;
                            let right = range.child_by_field_name("right")?;
                            let mut f = p.parent();
                            while let Some(x) = f.filter(|x| !is_fn(x.kind())) {
                                f = x.parent();
                            }
                            let body = f.and_then(|x| x.child_by_field_name("body"))?;
                            return self.go.resolve_table(right, body).map(|_| Guard::Skip);
                        }
                        "expression_switch_statement" | "type_switch_statement" | "select_statement" => return None,
                        k if is_fn(k) => return None,
                        _ => up = p.parent(),
                    }
                }
                None
            }
            _ => None,
        }
    }

    fn walk_if(&self, node: Node<'t>, ctx: Ctx, out: &mut Vec<Assertion>) {
        if let Some(init) = node.child_by_field_name("initializer") {
            self.walk(init, ctx, out);
        }
        let Some(cond) = node.child_by_field_name("condition") else { return };
        // Checks used as conditions: `if !assert.NoError(t, err) { return }`.
        self.walk(cond, ctx, out);
        let is_check = self.is_check_cond(cond);
        let (never, always) = match unparen(cond).kind() {
            "false" => (true, false),
            "true" => (false, true),
            _ => (false, false),
        };
        // Per branch: the checks its condition makes (a failing branch), then the
        // checks inside it. Only the latter can depend on the condition.
        let mut made: Vec<Vec<Assertion>> = Vec::new();
        let mut branches: Vec<(Vec<Assertion>, bool)> = Vec::new();
        if let Some(cons) = node.child_by_field_name("consequence") {
            let fails = self.fails(cons);
            let mut m = Vec::new();
            if fails && !is_check {
                let v = self.cond_checks(cond, false, node);
                self.push_all(v, ctx, &mut m);
            }
            let mut v = Vec::new();
            self.walk_block(cons, Ctx { dead: ctx.dead || never, ..ctx }, fails, &mut v);
            made.push(m);
            branches.push((v, fails));
        }
        if let Some(alt) = node.child_by_field_name("alternative") {
            let actx = Ctx { dead: ctx.dead || always, ..ctx };
            let (mut m, mut v) = (Vec::new(), Vec::new());
            let mut fails = false;
            if alt.kind() == "block" {
                fails = self.fails(alt);
                if fails && !is_check {
                    let c = self.cond_checks(cond, true, node);
                    self.push_all(c, ctx, &mut m);
                }
                self.walk_block(alt, actx, fails, &mut v);
            } else {
                self.walk(alt, actx, &mut v);
            }
            made.push(m);
            branches.push((v, fails));
        }
        // A constant condition, or one that is itself a check (it fails the test
        // when the branch is skipped), guards nothing.
        if !(never || always || is_check) {
            crate::suite::guard_branches(&mut branches, line(node));
        }
        for (m, (v, _)) in made.into_iter().zip(branches) {
            out.extend(m);
            out.extend(v);
        }
    }

    /// `switch { case got != want: t.Errorf(...) }` checks like an `if`.
    fn walk_switch(&self, node: Node<'t>, ctx: Ctx, out: &mut Vec<Assertion>) {
        let tagless = node.child_by_field_name("value").is_none();
        for ch in named_children(node) {
            match ch.kind() {
                "expression_case" => {
                    let fails = self.fails(ch);
                    if tagless && fails && let Some(vals) = ch.child_by_field_name("value") {
                        for v in named_children(vals) {
                            let c = self.cond_checks(v, false, ch);
                            self.push_all(c, ctx, out);
                        }
                    }
                    self.walk_block(ch, ctx, tagless && fails, out);
                }
                "default_case" => self.walk_block(ch, ctx, false, out),
                _ => self.walk(ch, ctx, out),
            }
        }
    }

    fn call(&self, node: Node<'t>, ctx: Ctx, out: &mut Vec<Assertion>) {
        if let Some(v) = self.call_assertions(node, ctx) {
            self.push_all(v, ctx, out);
            return;
        }
        if self.is_fail_call(node, 0) {
            let mut a = self.mk_toks("fail", 3, Vec::new(), Vec::new(), false, node);
            a.apply_ctx(&ctx);
            out.push(a);
            return;
        }
        for ch in named_children(node) {
            self.walk(ch, ctx, out);
        }
    }

    /// Adds the checks of one statement. A check of `err.Error()` also checks
    /// that `err` is not nil: calling `Error()` on nil fails the test.
    fn push_all(&self, v: Vec<Assertion>, ctx: Ctx, out: &mut Vec<Assertion>) {
        let tail = [".", "Error", "(", ")"];
        let mut extra: Vec<Assertion> = Vec::new();
        for a in &v {
            if a.level == 0 || !matches!(a.family.as_str(), "eq" | "contains" | "match") {
                continue;
            }
            for side in [&a.subject, &a.expected] {
                if side.len() > 4 && side.ends_with(&tail.map(String::from)) {
                    let x = side[..side.len() - 4].to_vec();
                    if !v.iter().chain(&extra).any(|b| b.family == "not_none" && b.subject == x) {
                        let mut n = a.clone();
                        n.family = "not_none".to_string();
                        n.level = 1;
                        n.subject = x;
                        n.expected = Vec::new();
                        n.symmetric = false;
                        n.note = None;
                        extra.push(n);
                    }
                }
            }
        }
        for mut a in v.into_iter().chain(extra) {
            a.apply_ctx(&ctx);
            out.push(a);
        }
    }

    // -- what fails, exits or skips -------------------------------------------

    fn stmt_fails(&self, st: Node<'t>, depth: u8) -> bool {
        named_children(st).into_iter().any(|e| unparen(e).kind() == "call_expression" && self.is_fail_call(unparen(e), depth))
    }

    /// Does this block always fail the test when it runs?
    fn fails(&self, block: Node<'t>) -> bool {
        self.fails_d(block, 0)
    }

    fn fails_d(&self, block: Node<'t>, depth: u8) -> bool {
        stmts(block).into_iter().any(|st| match st.kind() {
            "expression_statement" => self.stmt_fails(st, depth),
            "block" => self.fails_d(st, depth),
            _ => false,
        })
    }

    fn is_fail_call(&self, call: Node<'t>, depth: u8) -> bool {
        let src = self.src();
        if self.method_on_tvar(call, FAIL_METHODS) {
            return true;
        }
        let ft = func_text(call, src);
        if matches!(
            ft.as_str(),
            "panic" | "log.Fatal" | "log.Fatalf" | "log.Fatalln" | "log.Panic" | "log.Panicf" | "log.Panicln" | "os.Exit"
        ) {
            return true;
        }
        if let Some((name, _)) = self.testify_target(call)
            && matches!(testify_base(&name), Some("Fail" | "FailNow"))
        {
            return true;
        }
        if depth >= 2 {
            return false;
        }
        let (op, name) = callee(call, src);
        let helper = match op {
            None => self.go.helpers.get(&name).copied(),
            Some(_) => self.go.methods.get(&name).copied(),
        };
        if let Some(h) = helper {
            let recv = if h.decl.kind() == "method_declaration" { self.go.suite_recv(h.decl) } else { self.scope.recv.clone() };
            let scope = self.go.scope(h.decl, recv);
            let w = Walker::new(self.go, &scope, HashSet::new());
            return w.fails_d(h.body, depth + 1);
        }
        if op.is_none()
            && let Some((_, b)) = self.scope.closures.get(&name)
        {
            return self.fails_d(*b, depth + 1);
        }
        false
    }

    /// After this statement nothing in its block runs.
    fn exits(&self, st: Node<'t>) -> bool {
        match st.kind() {
            "return_statement" => true,
            "expression_statement" => named_children(st).into_iter().any(|e| {
                let e = unparen(e);
                e.kind() == "call_expression"
                    && (self.is_skip_call(e)
                        || self.method_on_tvar(e, &["FailNow", "Fatal", "Fatalf"])
                        || matches!(func_text(e, self.src()).as_str(), "panic" | "os.Exit" | "runtime.Goexit" | "log.Fatal" | "log.Fatalf")
                        || self.testify_target(e).is_some_and(|(n, _)| testify_base(&n) == Some("FailNow")))
            }),
            "if_statement" => {
                unparen_kind(st.child_by_field_name("condition")) == "true"
                    && st.child_by_field_name("consequence").is_some_and(|b| stmts(b).iter().any(|s| self.exits(*s)))
            }
            _ => false,
        }
    }

    fn scan_skips(&self, body: Node<'t>) -> SkipScan {
        let mut s = SkipScan::default();
        self.scan(body, None, 0, &mut s);
        s
    }

    /// Does this block skip the test anywhere?
    fn scan_skips_any(&self, block: Node<'t>) -> bool {
        let s = self.scan_skips(block);
        s.top.is_some() || s.cond.is_some()
    }

    fn scan(&self, n: Node<'t>, cond: Option<Node<'t>>, depth: u8, out: &mut SkipScan) {
        if self.skip_ids.contains(&n.id()) {
            return;
        }
        let src = self.src();
        if n.kind() == "call_expression" {
            let mut hit = self.is_skip_call(n) || {
                let (op, name) = callee(n, src);
                op.is_some_and(|o| self.is_tvar(o)) && name == "Skip"
            };
            // A same-file helper that skips (`skipIfNoDocker(t)`).
            if !hit && depth < 2 {
                let (op, name) = callee(n, src);
                if op.is_none()
                    && let Some(h) = self.go.helpers.get(&name)
                {
                    let scope = self.go.scope(h.decl, None);
                    let w = Walker::new(self.go, &scope, HashSet::new());
                    let mut inner = SkipScan::default();
                    w.scan(h.body, None, depth + 1, &mut inner);
                    if inner.top.is_some() && cond.is_none() {
                        hit = true;
                    } else if (inner.top.is_some() || inner.cond.is_some()) && out.cond.is_none() {
                        let c = cond.unwrap_or(n);
                        out.cond = Some(format!("conditional skip: {}", lang::first_line(c, src)));
                    }
                }
            }
            if hit {
                match cond {
                    Some(c) => {
                        if out.cond.is_none() {
                            out.cond = Some(format!("conditional skip: {}", lang::first_line(c, src)));
                        }
                    }
                    None => {
                        if out.top.is_none() {
                            out.top = Some((line(n), format!("skip: {}", snippet(n, src))));
                        }
                    }
                }
            }
        }
        let here = match n.kind() {
            "if_statement" | "expression_switch_statement" | "type_switch_statement" | "select_statement" => {
                Some(cond.unwrap_or(n))
            }
            _ => cond,
        };
        for ch in named_children(n) {
            // The condition of an `if` itself runs unconditionally.
            let c = if n.kind() == "if_statement"
                && (Some(ch) == n.child_by_field_name("condition") || Some(ch) == n.child_by_field_name("initializer"))
            {
                cond
            } else {
                here
            };
            self.scan(ch, c, depth, out);
        }
    }

    // -- calls that check -------------------------------------------------------

    /// A testify call in any form: `assert.Equal(t, ...)`, `a.Equal(...)` on
    /// `a := assert.New(t)`, `s.Equal(...)` / `s.Require().Equal(...)` in a suite,
    /// or a bare `Equal(t, ...)`. Returns the method name and the arguments after `t`.
    fn testify_target(&self, call: Node<'t>) -> Option<(String, Vec<Node<'t>>)> {
        let src = self.src();
        let f = call.child_by_field_name("function")?;
        let a = args(call);
        match f.kind() {
            "selector_expression" => {
                let op = unparen(f.child_by_field_name("operand")?);
                let name = text(f.child_by_field_name("field")?, src).to_string();
                if op.kind() == "identifier" {
                    let o = text(op, src);
                    if self.scope.objs.contains(o) || self.scope.recv.as_deref() == Some(o) {
                        return testify_base(&name).map(|_| (name, a));
                    }
                    if self.go.testify.contains(o) {
                        return testify_base(&name).map(|_| (name, a.get(1..).unwrap_or(&[]).to_vec()));
                    }
                    return None;
                }
                if op.kind() == "call_expression" {
                    let (inner_op, inner) = callee(op, src);
                    let inner_op = inner_op.map(|o| text(unparen(o), src).to_string()).unwrap_or_default();
                    let suite = matches!(inner.as_str(), "Require" | "Assert") && self.scope.recv.as_deref() == Some(inner_op.as_str());
                    let fresh = inner == "New" && self.go.testify.contains(&inner_op);
                    if suite || fresh {
                        return testify_base(&name).map(|_| (name, a));
                    }
                }
                None
            }
            "identifier" => {
                let name = text(f, src).to_string();
                testify_base(&name)?;
                (self.go.testify_bare && a.first().is_some_and(|x| self.is_tvar(*x)))
                    .then(|| (name, a.get(1..).unwrap_or(&[]).to_vec()))
            }
            _ => None,
        }
    }

    /// Is this condition itself a check (`!assert.NoError(t, err)`)?
    fn is_check_cond(&self, cond: Node<'t>) -> bool {
        let mut c = unparen(cond);
        while c.kind() == "unary_expression" && bin_op(c, self.src()) == "!" {
            match c.child_by_field_name("operand") {
                Some(o) => c = unparen(o),
                None => break,
            }
        }
        c.kind() == "call_expression" && self.call_assertions(c, Ctx::default()).is_some()
    }

    fn call_assertions(&self, call: Node<'t>, ctx: Ctx) -> Option<Vec<Assertion>> {
        if let Some((name, a)) = self.testify_target(call) {
            return self.testify_checks(&name, &a, call);
        }
        let src = self.src();
        let (op, name) = callee(call, src);
        match op {
            None => {
                if let Some(h) = self.go.helpers.get(&name).copied() {
                    let params = param_names(h.decl.child_by_field_name("parameters"), src);
                    return self.inline(&name, &params, h.body, Some(h.decl), call, ctx, Vec::new());
                }
                if let Some((params, body)) = self.scope.closures.get(&name) {
                    return self.inline(&name, params, *body, None, call, ctx, Vec::new());
                }
            }
            // A method of a type of this file (`s.checkTotal(...)`, `mockT.checkResult(...)`):
            // its receiver is the value it is called on.
            Some(o) => {
                if let Some(h) = self.go.methods.get(&name).copied() {
                    let mut params = Vec::new();
                    let mut recv_bind = Vec::new();
                    if let (Some(r), _) = receiver(h.decl, src) {
                        recv_bind.push((r, self.go.toks(o)));
                    }
                    params.extend(param_names(h.decl.child_by_field_name("parameters"), src));
                    if let Some(v) = self.inline(&name, &params, h.body, Some(h.decl), call, ctx, recv_bind) {
                        return Some(v);
                    }
                }
            }
        }
        self.external_helper(call)
    }

    /// A call to a check helper from another file or package, recognized by its
    /// name and a testing variable among its arguments: `assertJSON(t, got, want)`,
    /// `testutil.CheckEqual(t, a, b)`.
    fn external_helper(&self, call: Node<'t>) -> Option<Vec<Assertion>> {
        let src = self.src();
        let (op, name) = callee(call, src);
        let a = args(call);
        let t_at = a.iter().position(|x| self.is_tvar(*x))?;
        let lower = name.to_ascii_lowercase();
        let pkg = op.map(|o| text(o, src).to_ascii_lowercase()).unwrap_or_default();
        let checky = |s: &str| ["assert", "check", "expect", "require", "verify", "ensure"].iter().any(|p| s.starts_with(p));
        // A check function from a table row: `tt.wantErr(t, err)`, `tc.assertion(t, got)`.
        let row_func = op.is_some_and(|o| o.kind() == "identifier" && self.scope.range_vars.contains(text(o, src)));
        if row_func && t_at == 0 {
            let rest = &a[1..];
            return Some(vec![self.mk("table_check", 2, rest.first().copied(), rest.get(1..).unwrap_or(&[]), false, call)]);
        }
        if !(checky(&lower) || (pkg.starts_with("assert") || pkg.starts_with("require") || pkg == "is" || pkg == "check")) {
            return None;
        }
        if self.go.helpers.contains_key(&name) && op.is_none() {
            return None;
        }
        let rest: Vec<Node> = a.iter().enumerate().filter(|(i, _)| *i != t_at).map(|(_, x)| *x).collect();
        // `assertNoErr(t, err)`, `checkNoError(t, err)`, `assertNil(t, x)`: the
        // name says what it checks, as `require.NoError` and `assert.Nil` do.
        if (lower.contains("noerr") || lower.ends_with("nil") && !lower.contains("notnil")) && !rest.is_empty() {
            return Some(vec![self.mk("none", 3, Some(rest[0]), &[], false, call)]);
        }
        let family = func_text(call, src);
        if lower.contains("equal") && !lower.contains("not") && rest.len() >= 2 {
            return Some(vec![self.mk("eq", 3, Some(rest[1]), &rest[..1], true, call)]);
        }
        Some(vec![self.mk(&family, 2, rest.first().copied(), rest.get(1..).unwrap_or(&[]), false, call)])
    }

    #[allow(clippy::too_many_arguments)]
    fn inline(
        &self,
        name: &str,
        params: &[String],
        body: Node<'t>,
        decl: Option<Node<'t>>,
        call: Node<'t>,
        ctx: Ctx,
        recv_bind: Vec<(String, Vec<String>)>,
    ) -> Option<Vec<Assertion>> {
        if ctx.depth >= 3 {
            return None;
        }
        let own;
        let scope = match decl {
            Some(d) => {
                let recv = if d.kind() == "method_declaration" { self.go.suite_recv(d) } else { self.scope.recv.clone() };
                own = self.go.scope(d, recv);
                &own
            }
            None => self.scope,
        };
        let sub = Walker::new(self.go, scope, HashSet::new());
        let mut inner = Vec::new();
        sub.walk(body, Ctx { depth: ctx.depth + 1, ..Ctx::default() }, &mut inner);
        if inner.is_empty() {
            return None;
        }
        let mut binds: Vec<(String, Vec<String>)> =
            params.iter().zip(args(call)).map(|(p, a)| (p.clone(), self.go.toks(a))).collect();
        binds.extend(recv_bind);
        // The helper's own locals are written out, so that two calls with
        // different arguments make two different checks.
        let own_locals: Vec<(String, Vec<String>)> = self
            .go
            .locals(body, &HashSet::new())
            .into_iter()
            .filter(|(n, v)| !params.contains(n) && v.len() < 200)
            .collect();
        for a in &mut inner {
            a.subject = substitute(&a.subject, &own_locals);
            a.expected = substitute(&a.expected, &own_locals);
        }
        {
            let mut mine = self.helper_locals.borrow_mut();
            let nested = sub.helper_locals.take();
            for (n, v) in self.go.locals(body, &HashSet::new()).into_iter().chain(nested) {
                if !params.contains(&n) && !mine.iter().any(|(k, _)| *k == n) {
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

    fn testify_checks(&self, name: &str, a: &[Node<'t>], call: Node<'t>) -> Option<Vec<Assertion>> {
        let base = testify_base(name)?;
        let g = |i: usize| a.get(i).copied();
        let e = |i: usize| -> Vec<Node<'t>> { a.get(i).copied().into_iter().collect() };
        let mk = |fam: &str, lvl: u8, s: Option<Node<'t>>, ex: &[Node<'t>], sym: bool| self.mk(fam, lvl, s, ex, sym, call);
        let err_text = |i: usize| -> Vec<String> {
            let mut v = g(i).map(|n| self.go.toks(n)).unwrap_or_default();
            v.extend([".", "Error", "(", ")"].map(String::from));
            v
        };
        let v = match base {
            "Equal" | "EqualValues" | "Exactly" | "JSONEq" | "YAMLEq" | "ElementsMatch" | "Same" | "EqualExportedValues" => {
                mk("eq", 3, g(1), &e(0), true)
            }
            "NotEqual" | "NotEqualValues" | "NotSame" | "NotElementsMatch" => mk("not_eq", 1, g(1), &e(0), true),
            "EqualError" => {
                let exp = g(1).map(|n| self.go.toks(n)).unwrap_or_default();
                self.mk_toks("eq", 3, err_text(0), exp, false, call)
            }
            "ErrorContains" => {
                let exp = g(1).map(|n| self.go.toks(n)).unwrap_or_default();
                self.mk_toks("contains", 2, err_text(0), exp, false, call)
            }
            "InDelta" | "InEpsilon" | "WithinDuration" | "InDeltaSlice" | "InEpsilonSlice" | "InDeltaMapValues" => {
                let mut ex = e(0);
                ex.extend(e(2));
                mk("close", 3, g(1), &ex, false)
            }
            "WithinRange" => mk("range", 2, g(0), a.get(1..).unwrap_or(&[]), false),
            "Nil" | "NoError" => mk("none", 3, g(0), &[], false),
            "NotNil" | "Error" => mk("not_none", 1, g(0), &[], false),
            "Zero" => mk("zero", 3, g(0), &[], false),
            "NotZero" => mk("not_zero", 1, g(0), &[], false),
            "Empty" => mk("empty", 2, g(0), &[], false),
            "NotEmpty" => mk("not_empty", 1, g(0), &[], false),
            "True" => return Some(g(0).map(|c| self.cond_checks(c, true, call)).unwrap_or_default()),
            "False" => return Some(g(0).map(|c| self.cond_checks(c, false, call)).unwrap_or_default()),
            "Len" => {
                let mut s = vec!["len".to_string(), "(".to_string()];
                s.extend(g(0).map(|n| self.go.toks(n)).unwrap_or_default());
                s.push(")".to_string());
                let exp = g(1).map(|n| self.go.toks(n)).unwrap_or_default();
                let mut x = self.mk_toks("eq", 2, s, exp, false, call);
                x.note = Some("checks only len() of the value".to_string());
                x
            }
            "Contains" => mk("contains", 2, g(0), &e(1), false),
            "NotContains" => mk("not_contains", 1, g(0), &e(1), false),
            "Subset" => mk("subset", 2, g(0), &e(1), false),
            "NotSubset" => mk("not_subset", 1, g(0), &e(1), false),
            "Greater" => mk("gt", 2, g(0), &e(1), false),
            "GreaterOrEqual" => mk("ge", 2, g(0), &e(1), false),
            "Less" => mk("lt", 2, g(0), &e(1), false),
            "LessOrEqual" => mk("le", 2, g(0), &e(1), false),
            "Positive" => {
                let s = g(0).map(|n| self.go.toks(n)).unwrap_or_default();
                self.mk_toks("gt", 2, s, vec!["0".to_string()], false, call)
            }
            "Negative" => {
                let s = g(0).map(|n| self.go.toks(n)).unwrap_or_default();
                self.mk_toks("lt", 2, s, vec!["0".to_string()], false, call)
            }
            "IsType" | "Implements" => mk("instance", 2, g(1), &e(0), false),
            "IsNotType" | "NotImplements" => mk("not_instance", 1, g(1), &e(0), false),
            "ErrorIs" => mk("err_is", 2, g(0), &e(1), false),
            "NotErrorIs" => mk("not_err_is", 1, g(0), &e(1), false),
            "ErrorAs" => mk("err_as", 2, g(0), &e(1), false),
            "NotErrorAs" => mk("not_err_as", 1, g(0), &e(1), false),
            "Regexp" => mk("match", 2, g(1), &e(0), false),
            "NotRegexp" => mk("not_match", 1, g(1), &e(0), false),
            "Panics" | "PanicsWithValue" | "PanicsWithError" => {
                let (lvl, ex, f) = if base == "Panics" { (1, Vec::new(), g(0)) } else { (3, e(0), g(1)) };
                let mut x = mk("raises", lvl, f, &ex, false);
                x.loose_subject = true;
                x
            }
            "NotPanics" => mk("no_panic", 1, g(0), &[], false),
            "Eventually" | "EventuallyWithT" | "Never" | "Condition" => mk("truthy", 1, g(0), &[], false),
            "Fail" | "FailNow" => self.mk_toks("fail", 3, Vec::new(), Vec::new(), false, call),
            "FileExists" | "NoFileExists" | "DirExists" | "NoDirExists" | "FileEmpty" | "FileNotEmpty" => {
                mk(&base.to_ascii_lowercase(), 1, g(0), &[], false)
            }
            _ => mk(base, 2, g(0), a.get(1..).unwrap_or(&[]), false),
        };
        Some(vec![v])
    }

    // -- conditions ---------------------------------------------------------------

    /// The checks that `cond` holds (`positive`) or does not hold, as written in
    /// `assert.True(t, cond)` or `if !cond { t.Error() }`.
    fn cond_checks(&self, cond: Node<'t>, positive: bool, at: Node<'t>) -> Vec<Assertion> {
        let src = self.src();
        let c = unparen(cond);
        match c.kind() {
            "unary_expression" if bin_op(c, src) == "!" => {
                if let Some(o) = c.child_by_field_name("operand") {
                    return self.cond_checks(o, !positive, at);
                }
            }
            "true" | "false" => return vec![self.constant(c, (c.kind() == "true") == positive, at)],
            "binary_expression" => {
                let op = bin_op(c, src);
                let (Some(l), Some(r)) = (c.child_by_field_name("left"), c.child_by_field_name("right")) else {
                    return Vec::new();
                };
                match op {
                    "&&" | "||" => {
                        // Both sides must hold: `a && b` asserted, or `a || b` failing.
                        if (op == "&&") == positive {
                            let mut v = self.cond_checks(l, positive, at);
                            v.extend(self.cond_checks(r, positive, at));
                            return v;
                        }
                        // Either side may hold. A constant that decides it makes
                        // the check always pass; one that does not drops out.
                        let absorb = if op == "||" { "true" } else { "false" };
                        for (s, o) in [(l, r), (r, l)] {
                            let s = unparen(s);
                            if s.kind() == absorb {
                                let mut v = self.cond_checks(o, positive, at);
                                if v.is_empty() {
                                    v.push(self.constant(s, true, at));
                                }
                                for a in &mut v {
                                    a.level = 0;
                                    a.note = Some(format!("`{op} {absorb}` decides the condition, so the check always passes"));
                                }
                                return v;
                            }
                            if matches!(s.kind(), "true" | "false") {
                                return self.cond_checks(o, positive, at);
                            }
                        }
                        let fam = if positive { "truthy" } else { "falsy" };
                        return vec![self.mk(fam, 1, Some(c), &[], false, at)];
                    }
                    "==" | "!=" | "<" | "<=" | ">" | ">=" => {
                        let eff = if positive { op } else { negate(op) };
                        return self.comparison(l, eff, r, at);
                    }
                    _ => {}
                }
            }
            "call_expression" => return self.call_cond(c, positive, at),
            _ => {}
        }
        let fam = if positive { "truthy" } else { "falsy" };
        vec![self.mk(fam, 1, Some(c), &[], false, at)]
    }

    fn constant(&self, n: Node<'t>, holds: bool, at: Node<'t>) -> Assertion {
        let s = self.go.toks(n);
        if holds {
            let mut a = self.mk_toks("always", 0, s, Vec::new(), false, at);
            a.note = Some("always true".to_string());
            a
        } else {
            self.mk_toks("fail", 3, s, Vec::new(), false, at)
        }
    }

    fn comparison(&self, l: Node<'t>, op: &str, r: Node<'t>, at: Node<'t>) -> Vec<Assertion> {
        let src = self.src();
        if matches!(op, "==" | "!=") {
            // `cmp.Diff(want, got) == ""`, `deep.Equal(a, b) == nil`, also through a local.
            for (d, other) in [(l, r), (r, l)] {
                if let Some(dc) = self.diff_call(d)
                    && is_empty_value(other, src)
                {
                    let a = args(dc);
                    if a.len() >= 2 {
                        return vec![if op == "==" {
                            self.mk("eq", 3, Some(a[1]), &a[..1], true, at)
                        } else {
                            self.mk("not_eq", 1, Some(a[1]), &a[..1], true, at)
                        }];
                    }
                }
            }
            // `(x > 0) == true` checks what the predicate checks.
            for (b, p) in [(r, l), (l, r)] {
                if is_bool_lit(b) && is_predicate(p, src) {
                    let truth = (unparen(b).kind() == "true") == (op == "==");
                    return self.cond_checks(p, truth, at);
                }
            }
        }
        let (fam, lvl) = match op {
            "==" => ("eq", 3),
            "!=" => ("not_eq", 1),
            "<" => ("lt", 2),
            "<=" => ("le", 2),
            ">" => ("gt", 2),
            _ => ("ge", 2),
        };
        vec![self.mk(fam, lvl, Some(l), &[r], matches!(op, "==" | "!="), at)]
    }

    /// A call that returns a difference (`cmp.Diff`, `deep.Equal`,
    /// `pretty.Compare`), written in place or bound to a local.
    fn diff_call(&self, n: Node<'t>) -> Option<Node<'t>> {
        let n = unparen(n);
        let n = if n.kind() == "identifier" { unparen(*self.scope.local_nodes.get(text(n, self.src()))?) } else { n };
        if n.kind() != "call_expression" {
            return None;
        }
        let f = func_text(n, self.src());
        let (_, name) = callee(n, self.src());
        (name == "Diff" || f.ends_with("deep.Equal") || f.ends_with("pretty.Compare")).then_some(n)
    }

    fn call_cond(&self, c: Node<'t>, positive: bool, at: Node<'t>) -> Vec<Assertion> {
        let src = self.src();
        if self.call_assertions(c, Ctx::default()).is_some() {
            return Vec::new();
        }
        let (op, name) = callee(c, src);
        let f = func_text(c, src);
        let a = args(c);
        let pick = |p: (&'static str, u8), n: (&'static str, u8)| if positive { p } else { n };
        let (fam, lvl, subj, exp): (&str, u8, Option<Node<'t>>, Vec<Node<'t>>) = match name.as_str() {
            "DeepEqual" | "Equal" | "EqualValues" | "ObjectsAreEqual" if a.len() == 2 => {
                let (fam, lvl) = pick(("eq", 3), ("not_eq", 1));
                return vec![self.mk(fam, lvl, Some(a[1]), &a[..1], true, at)];
            }
            "Equal" | "DeepEqual" if a.len() == 1 && op.is_some() => {
                let (fam, lvl) = pick(("eq", 3), ("not_eq", 1));
                return vec![self.mk(fam, lvl, op, &a[..1], true, at)];
            }
            "Contains" | "ContainsAny" | "ContainsRune" | "ContainsFunc" if a.len() == 2 => {
                let (fam, lvl) = pick(("contains", 2), ("not_contains", 1));
                (fam, lvl, Some(a[0]), vec![a[1]])
            }
            "HasPrefix" | "HasSuffix" | "EqualFold" if a.len() == 2 => {
                let (fam, lvl) = pick(("match", 2), ("not_match", 1));
                (fam, lvl, Some(a[0]), vec![a[1]])
            }
            "Is" | "As" if f.ends_with("errors.Is") || f.ends_with("errors.As") => {
                let (fam, lvl) = if name == "Is" { pick(("err_is", 2), ("not_err_is", 1)) } else { pick(("err_as", 2), ("not_err_as", 1)) };
                if a.len() != 2 {
                    return vec![self.mk("truthy", 1, Some(c), &[], false, at)];
                }
                (fam, lvl, Some(a[0]), vec![a[1]])
            }
            "IsNotExist" | "IsExist" | "IsPermission" | "IsTimeout" if f.starts_with("os.") && a.len() == 1 => {
                let (fam, lvl) = pick(("err_is", 2), ("not_err_is", 1));
                let s = self.go.toks(a[0]);
                return vec![self.mk_toks(fam, lvl, s, vec![f.clone()], false, at)];
            }
            "MatchString" | "Match" if a.len() == 2 => {
                let (fam, lvl) = pick(("match", 2), ("not_match", 1));
                (fam, lvl, Some(a[1]), vec![a[0]])
            }
            "MatchString" | "Match" if a.len() == 1 && op.is_some() => {
                let (fam, lvl) = pick(("match", 2), ("not_match", 1));
                (fam, lvl, Some(a[0]), op.into_iter().collect())
            }
            _ => {
                let fam = if positive { "truthy" } else { "falsy" };
                return vec![self.mk(fam, 1, Some(c), &[], false, at)];
            }
        };
        vec![self.mk(fam, lvl, subj, &exp, false, at)]
    }

    // -- building assertions --------------------------------------------------------

    fn mk(&self, family: &str, level: u8, subject: Option<Node<'t>>, expected: &[Node<'t>], symmetric: bool, at: Node<'t>) -> Assertion {
        let (mut s, mut e) = (subject, expected.to_vec());
        if symmetric
            && e.len() == 1
            && let Some(sn) = s
            && is_literal(sn)
            && !is_literal(e[0])
        {
            let other = e[0];
            e[0] = sn;
            s = Some(other);
        }
        let subj = s.map(|n| self.go.toks(n)).unwrap_or_default();
        let exp = self.go.toks_list(&e);
        let mut a = self.mk_toks(family, level, subj, exp, symmetric, at);
        if family == "eq" || family == "not_eq" {
            if !a.subject.is_empty() && a.subject == a.expected {
                a.level = 0;
                a.note = Some("compares a value with itself".into());
            } else if let (Some(sn), Some(en)) = (s, e.first())
                && is_literal(sn)
                && is_literal(*en)
            {
                let same = const_number(&a.subject).is_some_and(|x| const_number(&a.expected) == Some(x));
                if same == (family == "eq") {
                    a.level = 0;
                    a.note = Some("compares two constants".into());
                }
            }
            if a.level > 2
                && let Some(sn) = s.map(unparen)
                && sn.kind() == "call_expression"
            {
                let f = func_text(sn, self.src());
                if matches!(f.as_str(), "len" | "cap" | "reflect.TypeOf") {
                    a.level = 2;
                    a.note = Some(format!("checks only {f}() of the value"));
                }
            }
        }
        a
    }

    /// An assertion from tokens. `== nil` and `!= nil` are written as the
    /// `none` / `not_none` checks that testify's `Nil` and `NotNil` make.
    fn mk_toks(&self, family: &str, level: u8, subject: Vec<String>, expected: Vec<String>, symmetric: bool, at: Node<'t>) -> Assertion {
        let (subject, expected) = if self.go.consts.is_empty() {
            (subject, expected)
        } else {
            (substitute(&subject, &self.go.consts), substitute(&expected, &self.go.consts))
        };
        let nil = expected.len() == 1 && expected[0] == "nil" && !subject.is_empty() && subject != expected;
        let (family, expected, symmetric) = match family {
            "eq" if nil => ("none", Vec::new(), false),
            "not_eq" if nil => ("not_none", Vec::new(), false),
            f => (f, expected, symmetric),
        };
        let src = self.src();
        let t = if matches!(at.kind(), "if_statement" | "expression_case") { lang::first_line(at, src) } else { snippet(at, src) };
        Assertion {
            family: family.to_string(),
            level,
            subject,
            expected,
            symmetric,
            note: None,
            text: t,
            line: line(at),
            loose_subject: false,
            guard: None,
        }
    }
}

fn unparen_kind(n: Option<Node>) -> &'static str {
    match n.map(unparen).map(|n| n.kind()) {
        Some("true") => "true",
        Some("false") => "false",
        _ => "",
    }
}

/// `toks` with each name of `binds` replaced by the value it was last given at
/// or before `at` (not a field: `x.err` keeps its `err`).
fn latest_values(toks: &[String], at: usize, binds: &[(String, usize, Vec<String>)]) -> Vec<String> {
    let mut out = Vec::with_capacity(toks.len());
    for (i, t) in toks.iter().enumerate() {
        let prop = i > 0 && toks[i - 1] == ".";
        let hit = binds.iter().filter(|(n, l, _)| n == t && *l <= at).max_by_key(|(_, l, _)| *l);
        match hit.filter(|_| !prop) {
            Some((_, _, v)) => out.extend(v.iter().cloned()),
            None => out.push(t.clone()),
        }
    }
    out
}

/// After the values of parameters and locals are written in: an equality with
/// `nil` is a nil check, and one with `true` or `false` is a truth check.
fn normalize(a: &mut Assertion) {
    if !matches!(a.family.as_str(), "eq" | "not_eq") || a.level == 0 {
        return;
    }
    let eq = a.family == "eq";
    let one = |v: &[String], w: &str| matches!(v, [t] if t == w);
    let (lit, other) = if a.expected.len() == 1 && !a.subject.is_empty() {
        (a.expected[0].clone(), a.subject.clone())
    } else if a.symmetric && a.subject.len() == 1 && !a.expected.is_empty() {
        (a.subject[0].clone(), a.expected.clone())
    } else {
        return;
    };
    if one(&other, "nil") || one(&other, "true") || one(&other, "false") {
        return;
    }
    let family = match lit.as_str() {
        "nil" => if eq { "none" } else { "not_none" },
        "true" => if eq { "truthy" } else { "falsy" },
        "false" => if eq { "falsy" } else { "truthy" },
        _ => return,
    };
    if lit != "nil" {
        a.level = a.level.min(1);
    }
    a.family = family.to_string();
    a.subject = other;
    a.expected = Vec::new();
    a.symmetric = false;
}

fn is_empty_value(n: Node, src: &str) -> bool {
    let n = unparen(n);
    n.kind() == "nil" || (is_string(n) && string_value(n, src).is_empty())
}
