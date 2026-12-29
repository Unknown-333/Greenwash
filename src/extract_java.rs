//! Tests and assertions in Java test files: JUnit 3, 4 and 5 (and TestNG's
//! `@Test`), with JUnit, AssertJ, Truth, Hamcrest and Mockito checks.
//!
//! A test is a method annotated `@Test`, `@ParameterizedTest`, `@RepeatedTest`
//! or `@Theory`, or a `void test*()` method of a JUnit 3 `TestCase` class. Its
//! full name is its class names and its own name joined with ` > `:
//! `CartTest > Discounts > appliesTenPercent`.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use tree_sitter::Node;

use crate::lang::{self, Lang, line, named_children, snippet, text};
use crate::suite::{Assertion, Ctx, FileTests, Param, Row, TestCase, Uncollected};

const LANG: Lang = Lang::Java;
/// Stands for the exception an exception check caught, in the checks made on it.
const THROWN: &str = "<thrown>";

// ---------------------------------------------------------------------------
// Which files are test files.

/// Maven Surefire's default includes (`Test*`, `*Test`, `*Tests`, `*TestCase`)
/// and Failsafe's (`IT*`, `*IT`, `*ITCase`), for `.java` files outside a
/// `src/main` tree (Maven and Gradle never run tests from the main sources).
pub fn is_test_file(path: &str) -> bool {
    let name = lang::file_name(path);
    let Some(stem) = name.strip_suffix(".java") else { return false };
    let dirs: Vec<&str> = path.split('/').collect();
    if dirs[..dirs.len() - 1].windows(2).any(|w| w[0] == "src" && w[1] == "main") {
        return false;
    }
    class_under_test(stem).is_some()
}

fn class_under_test(stem: &str) -> Option<&str> {
    for suffix in ["TestCase", "Tests", "Test", "ITCase", "IT"] {
        if let Some(s) = stem.strip_suffix(suffix) {
            return Some(s);
        }
    }
    for prefix in ["Test", "IT"] {
        if let Some(s) = stem.strip_prefix(prefix) {
            return Some(s);
        }
    }
    None
}

/// `CartTest.java`, `CartTests.java`, `TestCart.java` and `CartIT.java` test `Cart`.
pub fn tested_stem(name: &str) -> Option<String> {
    let stem = name.strip_suffix(".java")?;
    class_under_test(stem).filter(|s| !s.is_empty()).map(str::to_string)
}

/// Does the import `imp` (a class such as `com.shop.Cart`, or a class of a
/// static import) name one of the deleted files? A nested class
/// (`com.shop.Cart.Line`) lives in the file of its outer class.
pub fn import_hits(imp: &str, deleted: &[String]) -> bool {
    let path = imp.replace('.', "/");
    let mut cands = vec![format!("{path}.java")];
    if let Some((outer, _)) = path.rsplit_once('/')
        && outer.rsplit('/').next().is_some_and(|s| s.starts_with(|c: char| c.is_ascii_uppercase()))
    {
        cands.push(format!("{outer}.java"));
    }
    deleted.iter().any(|d| cands.iter().any(|c| d == c || d.ends_with(&format!("/{c}"))))
}

// ---------------------------------------------------------------------------
// Tokens.

/// Normalized tokens: comments, modifiers, type arguments and `;` dropped,
/// strings as `S:<text>`, number suffixes and `_` dropped, `this.` removed.
fn toks(node: Node, src: &str) -> Vec<String> {
    let mut raw = Vec::new();
    push_toks(node, src, &mut raw);
    finish(raw)
}

fn finish(raw: Vec<String>) -> Vec<String> {
    let raw = lang::finish_tokens(raw, LANG);
    let mut out = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        if raw[i] == "this" && raw.get(i + 1).is_some_and(|t| t == ".") {
            i += 2;
            continue;
        }
        out.push(raw[i].clone());
        i += 1;
    }
    out
}

fn push_toks(node: Node, src: &str, out: &mut Vec<String>) {
    match node.kind() {
        "line_comment" | "block_comment" | "type_arguments" | "modifiers" => return,
        "string_literal" => {
            out.push(format!("S:{}", string_value(node, src)));
            return;
        }
        "decimal_integer_literal" | "hex_integer_literal" | "octal_integer_literal" | "binary_integer_literal" => {
            out.push(int_token(text(node, src)));
            return;
        }
        "decimal_floating_point_literal" => {
            out.push(float_token(text(node, src)));
            return;
        }
        _ => {}
    }
    if node.child_count() == 0 {
        let t = text(node, src);
        if !t.is_empty() && t != ";" {
            out.push(t.to_string());
        }
        return;
    }
    let mut c = node.walk();
    for ch in node.children(&mut c) {
        push_toks(ch, src, out);
    }
}

fn int_token(t: &str) -> String {
    let t = t.replace('_', "");
    let t = t.trim_end_matches(['l', 'L']);
    if t.starts_with("0x") || t.starts_with("0X") || t.starts_with("0b") || t.starts_with("0B") {
        t.to_ascii_lowercase()
    } else {
        t.to_string()
    }
}

fn float_token(t: &str) -> String {
    t.replace('_', "").trim_end_matches(['f', 'F', 'd', 'D']).to_string()
}

/// The text of a string literal as written between its quotes. A text block
/// loses its first line break and its incidental indentation, as in Java.
fn string_value(node: Node, src: &str) -> String {
    let raw = text(node, src);
    if raw.len() >= 6 && raw.starts_with("\"\"\"") && raw.ends_with("\"\"\"") {
        return text_block(&raw[3..raw.len() - 3]);
    }
    if raw.len() >= 2 { raw[1..raw.len() - 1].to_string() } else { raw.to_string() }
}

fn text_block(inner: &str) -> String {
    let mut lines: Vec<&str> = inner.split('\n').collect();
    if lines.len() > 1 {
        lines.remove(0);
    }
    let last_blank = lines.last().is_some_and(|l| l.trim().is_empty());
    let indent = lines
        .iter()
        .enumerate()
        .filter(|(i, l)| !l.trim().is_empty() || (*i + 1 == lines.len() && last_blank))
        .map(|(_, l)| l.len() - l.trim_start().len())
        .min()
        .unwrap_or(0);
    let body: Vec<String> = lines
        .iter()
        .map(|l| if l.len() >= indent { l[indent..].trim_end().to_string() } else { l.trim().to_string() })
        .collect();
    if last_blank {
        let n = body.len() - 1;
        format!("{}\n", body[..n].join("\n"))
    } else {
        body.join("\n")
    }
}

fn nospace(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect()
}

fn field_text(node: Node, field: &str, src: &str) -> String {
    node.child_by_field_name(field).map(|n| text(n, src).to_string()).unwrap_or_default()
}

fn is_comment(n: Node) -> bool {
    matches!(n.kind(), "line_comment" | "block_comment")
}

fn args_of(call: Node) -> Vec<Node> {
    call.child_by_field_name("arguments")
        .map(|a| named_children(a).into_iter().filter(|c| !is_comment(*c)).collect())
        .unwrap_or_default()
}

fn call_name(n: Node, src: &str) -> String {
    if n.kind() == "method_invocation" { field_text(n, "name", src) } else { String::new() }
}

fn unparen(mut n: Node) -> Node {
    while n.kind() == "parenthesized_expression" {
        match named_children(n).into_iter().find(|c| !is_comment(*c)) {
            Some(c) => n = c,
            None => break,
        }
    }
    n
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

fn is_literal(n: Node) -> bool {
    let n = unparen(n);
    match n.kind() {
        "string_literal" | "character_literal" | "decimal_integer_literal" | "hex_integer_literal"
        | "octal_integer_literal" | "binary_integer_literal" | "decimal_floating_point_literal"
        | "hex_floating_point_literal" | "true" | "false" | "null_literal" | "class_literal" => true,
        "unary_expression" => n.child_by_field_name("operand").is_some_and(is_literal),
        "array_initializer" => named_children(n).iter().all(|c| is_comment(*c) || is_literal(*c)),
        "array_creation_expression" => n.child_by_field_name("value").is_some_and(is_literal),
        _ => false,
    }
}

/// The numeric value of a one-token constant.
fn const_number(toks: &[String]) -> Option<f64> {
    match toks {
        [t] => t.parse().ok(),
        _ => None,
    }
}

/// A message argument: a string, a string built with `+` or `format`, or a
/// message supplier (JUnit 5 `() -> "..."`).
fn stringish(n: Node, src: &str) -> bool {
    let n = unparen(n);
    match n.kind() {
        "string_literal" | "lambda_expression" => true,
        "binary_expression" => {
            field_text(n, "operator", src) == "+"
                && [n.child_by_field_name("left"), n.child_by_field_name("right")].into_iter().flatten().any(|c| stringish(c, src))
        }
        "method_invocation" => matches!(call_name(n, src).as_str(), "format" | "formatted"),
        "identifier" => {
            let l = text(n, src).to_ascii_lowercase();
            l.contains("msg") || l.contains("message") || l.contains("reason")
        }
        _ => false,
    }
}

/// The type an exception check expects, without `.class`.
fn type_toks(n: Node, src: &str) -> Vec<String> {
    let mut t = toks(n, src);
    if t.len() >= 2 && t[t.len() - 1] == "class" && t[t.len() - 2] == "." {
        t.truncate(t.len() - 2);
    }
    t
}

fn broad_exception(t: &[String]) -> bool {
    t.is_empty() || t.last().is_some_and(|l| matches!(l.as_str(), "Throwable" | "Exception" | "RuntimeException"))
}

fn catches_assertion_error(t: &[String]) -> bool {
    t.iter().any(|l| {
        matches!(l.as_str(), "Throwable" | "Error" | "AssertionError" | "AssertionFailedError" | "ComparisonFailure" | "MultipleFailuresError")
    })
}

fn strip_tail(t: &[String], tail: &[&str]) -> Option<Vec<String>> {
    if t.len() > tail.len() && t[t.len() - tail.len()..].iter().zip(tail).all(|(a, b)| a == b) {
        Some(t[..t.len() - tail.len()].to_vec())
    } else {
        None
    }
}

fn push_call(t: &mut Vec<String>, name: &str) {
    t.extend([".".to_string(), name.to_string(), "(".to_string(), ")".to_string()]);
}

fn comma_join(parts: Vec<Vec<String>>) -> Vec<String> {
    let mut out = Vec::new();
    for (i, p) in parts.into_iter().enumerate() {
        if i > 0 {
            out.push(",".to_string());
        }
        out.extend(p);
    }
    out
}

// ---------------------------------------------------------------------------
// Annotations.

fn annotations(decl: Node) -> Vec<Node> {
    let mut out = Vec::new();
    for ch in named_children(decl) {
        if ch.kind() == "modifiers" {
            out.extend(named_children(ch).into_iter().filter(|m| matches!(m.kind(), "marker_annotation" | "annotation")));
        }
    }
    out
}

fn ann_name(a: Node, src: &str) -> String {
    let n = a.child_by_field_name("name").map(|n| text(n, src)).unwrap_or("");
    nospace(n.rsplit('.').next().unwrap_or(n))
}

/// The value given for `key`; `value` also matches a value given alone.
fn ann_arg<'t>(a: Node<'t>, key: &str, src: &str) -> Option<Node<'t>> {
    let args = a.child_by_field_name("arguments")?;
    for ch in named_children(args) {
        if ch.kind() == "element_value_pair" {
            if ch.child_by_field_name("key").is_some_and(|k| text(k, src) == key) {
                return ch.child_by_field_name("value");
            }
        } else if key == "value" && !is_comment(ch) {
            return Some(ch);
        }
    }
    None
}

/// The elements of an annotation array value (`{a, b}`), or the value itself.
fn ann_elements(v: Node) -> Vec<Node> {
    if v.kind() == "element_value_array_initializer" {
        named_children(v).into_iter().filter(|c| !is_comment(*c)).collect()
    } else {
        vec![v]
    }
}

fn has_modifier(decl: Node, word: &str, src: &str) -> bool {
    named_children(decl)
        .iter()
        .filter(|c| c.kind() == "modifiers")
        .any(|m| lang::children(*m).iter().any(|k| text(*k, src) == word))
}

/// `@Disabled`, `@Ignore` and TestNG's `@Test(enabled = false)` never run;
/// JUnit 5's conditions (`@DisabledOnOs`, `@EnabledIf...`) run somewhere.
fn ann_skip(a: Node, src: &str) -> Option<String> {
    let name = ann_name(a, src);
    let s = snippet(a, src);
    match name.as_str() {
        "Disabled" | "Ignore" => Some(format!("skip: {s}")),
        "Test" if ann_arg(a, "enabled", src).is_some_and(|v| text(v, src) == "false") => Some(format!("skip: {s}")),
        n if n.starts_with("Disabled") || n.starts_with("Enabled") => Some(format!("conditional skip: {s}")),
        _ => None,
    }
}

/// The first skip that never runs, else the first conditional one.
fn pick(cands: impl IntoIterator<Item = Option<String>>) -> Option<String> {
    let all: Vec<String> = cands.into_iter().flatten().collect();
    all.iter().find(|s| !s.starts_with("conditional")).or(all.first()).cloned()
}

/// How many helpers deep a test's checks are followed.
const MAX_INLINE: u8 = 5;

fn is_varargs(m: Node) -> bool {
    m.child_by_field_name("parameters")
        .and_then(|ps| named_children(ps).into_iter().rfind(|p| !is_comment(*p)))
        .is_some_and(|p| p.kind() == "spread_parameter")
}

const TEST_ANNOTATIONS: &[&str] = &["Test", "ParameterizedTest", "RepeatedTest", "Theory"];
const SETUP_ANNOTATIONS: &[&str] = &["BeforeEach", "Before", "BeforeAll", "BeforeClass", "BeforeMethod"];

fn param_names(m: Node, src: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    if let Some(ps) = m.child_by_field_name("parameters") {
        for p in named_children(ps) {
            match p.kind() {
                "formal_parameter" => {
                    out.push((field_text(p, "name", src), p.child_by_field_name("type").map(|t| nospace(text(t, src))).unwrap_or_default()))
                }
                "spread_parameter" => {
                    let name = named_children(p)
                        .into_iter()
                        .find(|c| c.kind() == "variable_declarator")
                        .map(|d| field_text(d, "name", src))
                        .unwrap_or_default();
                    out.push((name, String::new()));
                }
                _ => {}
            }
        }
    }
    out
}

fn collect_comments(node: Node, src: &str, out: &mut Vec<String>) {
    let mut stack = vec![node];
    while let Some(n) = stack.pop() {
        if is_comment(n) {
            out.push(text(n, src).to_string());
            continue;
        }
        let mut c = n.walk();
        for ch in n.children(&mut c) {
            stack.push(ch);
        }
    }
}

/// `import a.b.C;` binds `C`; `import static a.b.C.m;` binds `m` from `a.b.C`;
/// `import static a.b.C.*;` binds unknown names from `a.b.C`. A package
/// wildcard (`import a.b.*;`) names no file and is left out.
fn collect_import(st: Node, src: &str, out: &mut FileTests) {
    let kids = lang::children(st);
    let is_static = kids.iter().any(|k| k.kind() == "static");
    let star = kids.iter().any(|k| k.kind() == "asterisk");
    let Some(p) = kids.iter().find(|k| matches!(k.kind(), "scoped_identifier" | "identifier")) else { return };
    let p = nospace(text(*p, src));
    if star {
        if is_static {
            out.imports.push(p.clone());
            out.import_names.push((p, Vec::new()));
        }
        return;
    }
    if is_static {
        if let Some((class, member)) = p.rsplit_once('.') {
            out.imports.push(class.to_string());
            out.import_names.push((class.to_string(), vec![member.to_string()]));
        }
        return;
    }
    let last = p.rsplit('.').next().unwrap_or(&p).to_string();
    out.imports.push(p.clone());
    out.import_names.push((p, vec![last]));
}

// ---------------------------------------------------------------------------
// Files and classes.

/// Where the message of a JUnit assertion goes: first (JUnit 3 and 4), last
/// (JUnit 5), or last with `actual` before `expected` (TestNG).
#[derive(Clone, Copy, PartialEq)]
enum Style {
    First,
    Last,
    TestNg,
}

struct Jx<'a, 't> {
    src: &'a str,
    path: &'a str,
    style: Style,
    jupiter: bool,
    testng: bool,
    /// Methods of every class in the file that are not tests, by name, with
    /// the name of their class: the helpers a test may call.
    methods: HashMap<String, Vec<(String, Node<'t>)>>,
    classes: HashSet<String>,
    /// Classes that extend `TestCase` (JUnit 3), directly or through a class of the file.
    junit3: HashSet<String>,
}

#[derive(Clone, Default)]
struct Scope {
    path: Vec<String>,
    skip: Option<String>,
    /// Fields holding a JUnit 4 `ExpectedException` rule.
    rule_fields: Vec<String>,
    /// Tests here are not run (an inner class without `@Nested` in JUnit 5).
    not_run: bool,
}

enum Kind {
    None,
    Test,
    /// Annotated, but the runner skips it (a private or static JUnit 5 test).
    NotRun,
}

fn is_type_decl(n: Node) -> bool {
    matches!(n.kind(), "class_declaration" | "interface_declaration" | "record_declaration" | "enum_declaration")
}

/// The members of a class, interface, record or enum body.
fn members(decl: Node) -> Vec<Node> {
    let Some(body) = decl.child_by_field_name("body") else { return Vec::new() };
    let mut out = Vec::new();
    for ch in named_children(body) {
        if ch.kind() == "enum_body_declarations" {
            out.extend(named_children(ch));
        } else {
            out.push(ch);
        }
    }
    out
}

fn superclass(decl: Node, src: &str) -> Option<String> {
    let sup = decl.child_by_field_name("superclass")?;
    let t = named_children(sup).into_iter().next()?;
    let t = nospace(text(t, src));
    let t = t.split('<').next().unwrap_or(&t);
    Some(t.rsplit('.').next().unwrap_or(t).to_string())
}

pub fn extract(path: &str, src: &str, root: Node, error_line: Option<usize>) -> FileTests {
    let mut out = FileTests::empty(path, LANG);
    out.error_line = error_line;
    collect_comments(root, src, &mut out.comments);
    let mut imported: Vec<String> = Vec::new();
    for st in named_children(root) {
        if st.kind() == "import_declaration" {
            imported.push(nospace(text(st, src)));
            collect_import(st, src, &mut out);
        }
    }
    let has = |p: &str| imported.iter().any(|i| i.contains(p));
    let testng = has("org.testng");
    let jupiter = has("org.junit.jupiter");
    let junit4 = has("org.junit.Assert") || has("junit.framework") || has("org.junit.Test;");
    let style = if testng {
        Style::TestNg
    } else if jupiter && !junit4 {
        Style::Last
    } else {
        Style::First
    };
    let mut jx = Jx {
        src,
        path,
        style,
        jupiter: jupiter && !junit4 && !testng,
        testng,
        methods: HashMap::new(),
        classes: HashSet::new(),
        junit3: HashSet::new(),
    };
    let mut supers: Vec<(String, String)> = Vec::new();
    let tops: Vec<Node> = named_children(root).into_iter().filter(|n| is_type_decl(*n)).collect();
    for t in &tops {
        jx.index(*t, &mut supers);
    }
    // JUnit 3: a class extending `...TestCase`, or a class of this file that does.
    loop {
        let before = jx.junit3.len();
        for (c, s) in &supers {
            if s.ends_with("TestCase") || jx.junit3.contains(s) {
                jx.junit3.insert(c.clone());
            }
        }
        if jx.junit3.len() == before {
            break;
        }
    }
    for t in &tops {
        jx.class(*t, &Scope::default(), &mut out);
    }
    out
}

impl<'a, 't> Jx<'a, 't> {
    fn toks(&self, n: Node) -> Vec<String> {
        toks(n, self.src)
    }

    fn index(&mut self, decl: Node<'t>, supers: &mut Vec<(String, String)>) {
        let src = self.src;
        let name = field_text(decl, "name", src);
        self.classes.insert(name.clone());
        if let Some(s) = superclass(decl, src) {
            supers.push((name.clone(), s));
        }
        for m in members(decl) {
            if m.kind() == "method_declaration" {
                let annotated = annotations(m).iter().any(|a| TEST_ANNOTATIONS.contains(&ann_name(*a, src).as_str()));
                if !annotated && m.child_by_field_name("body").is_some() {
                    self.methods.entry(field_text(m, "name", src)).or_default().push((name.clone(), m));
                }
            } else if is_type_decl(m) {
                self.index(m, supers);
            }
        }
    }

    fn is_setup(&self, m: Node, junit3: bool) -> bool {
        let src = self.src;
        annotations(m).iter().any(|a| SETUP_ANNOTATIONS.contains(&ann_name(*a, src).as_str()))
            || (junit3 && field_text(m, "name", src) == "setUp")
    }

    fn class(&self, decl: Node<'t>, outer: &Scope, out: &mut FileTests) {
        let src = self.src;
        if decl.kind() == "enum_declaration" {
            return;
        }
        let name = field_text(decl, "name", src);
        let anns = annotations(decl);
        let junit3 = self.junit3.contains(&name);
        let mut scope = outer.clone();
        scope.path.push(name.clone());
        // JUnit 5 runs an inner (non-static) class only when it is `@Nested`.
        if self.jupiter
            && !outer.path.is_empty()
            && decl.kind() == "class_declaration"
            && !has_modifier(decl, "static", src)
            && !anns.iter().any(|a| ann_name(*a, src) == "Nested")
        {
            scope.not_run = true;
        }
        let ms = members(decl);
        let setup = ms
            .iter()
            .filter(|m| m.kind() == "method_declaration" && self.is_setup(**m, junit3))
            .find_map(|m| m.child_by_field_name("body").and_then(|b| self.body_skip(b)));
        scope.skip = pick([outer.skip.clone(), pick(anns.iter().map(|a| ann_skip(*a, src))), setup]);
        for m in &ms {
            if m.kind() == "field_declaration"
                && m.child_by_field_name("type").is_some_and(|t| text(t, src).ends_with("ExpectedException"))
            {
                let mut c = m.walk();
                for d in m.children_by_field_name("declarator", &mut c) {
                    scope.rule_fields.push(field_text(d, "name", src));
                }
            }
        }
        // TestNG: `@Test` on the class makes every public method a test.
        let class_test = self.testng && anns.iter().any(|a| ann_name(*a, src) == "Test");
        for m in &ms {
            if m.kind() == "method_declaration" {
                let mname = field_text(*m, "name", src);
                match self.test_kind(*m, junit3, class_test) {
                    Kind::Test if !scope.not_run => out.tests.push(self.test(*m, &scope)),
                    Kind::Test | Kind::NotRun => out.uncollected.push(self.uncollected(*m, &scope, &mname)),
                    Kind::None => {
                        let void_no_args = m.child_by_field_name("type").is_some_and(|t| t.kind() == "void_type")
                            && param_names(*m, src).is_empty();
                        if (mname.to_ascii_lowercase().contains("test") || void_no_args) && m.child_by_field_name("body").is_some() {
                            out.uncollected.push(self.uncollected(*m, &scope, &mname));
                        }
                    }
                }
            } else if is_type_decl(*m) {
                self.class(*m, &scope, out);
            }
        }
    }

    fn test_kind(&self, m: Node, junit3: bool, class_test: bool) -> Kind {
        let src = self.src;
        let names: Vec<String> = annotations(m).iter().map(|a| ann_name(*a, src)).collect();
        if names.iter().any(|n| TEST_ANNOTATIONS.contains(&n.as_str())) {
            if self.jupiter && (has_modifier(m, "private", src) || has_modifier(m, "static", src)) {
                return Kind::NotRun;
            }
            return Kind::Test;
        }
        let name = field_text(m, "name", src);
        let void = m.child_by_field_name("type").is_some_and(|t| t.kind() == "void_type");
        let no_args = param_names(m, src).is_empty();
        if junit3 && name.starts_with("test") && void && no_args {
            return Kind::Test;
        }
        let lifecycle = names.iter().any(|n| n.starts_with("Before") || n.starts_with("After") || n == "DataProvider");
        if class_test && void && has_modifier(m, "public", src) && !lifecycle && !has_modifier(m, "static", src) {
            return Kind::Test;
        }
        Kind::None
    }

    fn uncollected(&self, m: Node, scope: &Scope, name: &str) -> Uncollected {
        let body = m.child_by_field_name("body").map(|b| self.toks(b)).unwrap_or_default();
        let mut path = scope.path.clone();
        path.push(name.to_string());
        Uncollected { name: path.join(" > "), body, line: line(m) }
    }

    /// The source line that holds `n`, trimmed.
    fn header(&self, n: Node) -> String {
        let src = self.src;
        let at = n.start_byte();
        let start = src[..at].rfind('\n').map_or(0, |i| i + 1);
        let end = src[at..].find('\n').map_or(src.len(), |i| at + i);
        lang::snippet_str(&src[start..end])
    }

    fn test(&self, m: Node<'t>, scope: &Scope) -> TestCase {
        let src = self.src;
        let name = field_text(m, "name", src);
        let name_node = m.child_by_field_name("name").unwrap_or(m);
        let body = m.child_by_field_name("body");
        let anns = annotations(m);
        let full = format!("{} > {}", scope.path.join(" > "), name);
        let skip = pick([
            scope.skip.clone(),
            pick(anns.iter().map(|a| ann_skip(*a, src))),
            body.and_then(|b| self.body_skip(b)),
        ]);
        let param = self.param(m, &anns);
        let body_toks = body.map(|b| self.toks(b)).unwrap_or_default();

        let mut assertions = Vec::new();
        // JUnit 4 `@Test(expected = E.class)`, TestNG `expectedExceptions`.
        for a in &anns {
            if ann_name(*a, src) != "Test" {
                continue;
            }
            if let Some(v) = ann_arg(*a, "expected", src).or_else(|| ann_arg(*a, "expectedExceptions", src)) {
                let ty = ann_elements(v).iter().map(|e| type_toks(*e, src)).collect::<Vec<_>>();
                let mut x = self.raises_toks(comma_join(ty), body_toks.clone(), *a);
                x.line = line(*a);
                assertions.push(x);
                if let Some(re) = ann_arg(*a, "expectedExceptionsMessageRegExp", src) {
                    let mut subject = vec![THROWN.to_string()];
                    push_call(&mut subject, "getMessage");
                    assertions.push(self.mk_toks("raises_detail", 2, subject, self.toks(re), false, *a));
                }
            }
        }
        let walker = Walker::new(self, body, &scope.rule_fields);
        if let Some(b) = body {
            walker.walk(b, Ctx::default(), &mut assertions);
        }
        let mut locals = body.map(|b| self.locals(b)).unwrap_or_default();
        let test_params: Vec<String> = param_names(m, src).into_iter().map(|(n, _)| n).collect();
        for (n, v) in walker.helper_locals.take() {
            if !test_params.contains(&n) && !locals.iter().any(|(k, _)| *k == n) {
                locals.push((n, v));
            }
        }
        let first_check = assertions.iter().filter(|a| a.level >= 1).map(|a| a.line).min().unwrap_or(usize::MAX);
        let early_return = body.and_then(|b| {
            named_children(b)
                .into_iter()
                .find(|st| {
                    st.kind() == "if_statement"
                        && line(*st) < first_check
                        && st.child_by_field_name("consequence").is_some_and(|c| self.leaves_test(c))
                })
                .map(line)
        });
        let lines: Vec<usize> = assertions.iter().filter(|a| a.level > 0).map(|a| a.line).collect();
        let guarded = body.is_some_and(|b| crate::suite::first_check_is_guarded(b, &lines));
        TestCase {
            file: self.path.to_string(),
            groups: scope.path.clone(),
            name,
            full,
            line: line(name_node),
            header: self.header(name_node),
            body: body_toks,
            assertions,
            skip,
            todo: false,
            param,
            param_skips: 0,
            early_return,
            locals,
            guarded,
            skip_if: None,
            removed_if: None,
        }
    }

    /// `T name = value;` and `name = value` in a body, outside lambdas and
    /// classes; the first one of each name wins. A value that names an earlier
    /// local holds that local's value (`gson = builder.create(); number =
    /// gson.fromJson(...)` gives `number` the builder too), so a check
    /// rewritten through a new local still lines up with the old one.
    fn locals(&self, body: Node) -> Vec<(String, Vec<String>)> {
        let src = self.src;
        let mut out: Vec<(String, Vec<String>)> = Vec::new();
        let mut stack = vec![body];
        while let Some(n) = stack.pop() {
            let pair = match n.kind() {
                "variable_declarator" => n.child_by_field_name("value").map(|v| (field_text(n, "name", src), v)),
                "assignment_expression" if field_text(n, "operator", src) == "=" => n
                    .child_by_field_name("left")
                    .filter(|l| l.kind() == "identifier")
                    .zip(n.child_by_field_name("right"))
                    .map(|(l, r)| (text(l, src).to_string(), r)),
                "lambda_expression" | "class_body" => continue,
                _ => None,
            };
            if let Some((name, v)) = pair
                && !out.iter().any(|(k, _)| *k == name)
            {
                let raw = self.toks(v);
                let mut val = Vec::with_capacity(raw.len());
                for (i, t) in raw.iter().enumerate() {
                    let prop = i > 0 && raw[i - 1] == ".";
                    match out.iter().find(|(k, _)| k == t).filter(|_| !prop) {
                        Some((_, w)) => val.extend(w.iter().cloned()),
                        None => val.push(t.clone()),
                    }
                }
                out.push((name, if val.len() < 400 { val } else { raw }));
            }
            let mut c = n.walk();
            let kids: Vec<Node> = n.children(&mut c).collect();
            for ch in kids.into_iter().rev() {
                stack.push(ch);
            }
        }
        out
    }

    /// Can running this block end the test early: a `return`, or an abort?
    fn leaves_test(&self, block: Node) -> bool {
        let mut stack = vec![block];
        while let Some(n) = stack.pop() {
            match n.kind() {
                "return_statement" => return true,
                "lambda_expression" | "class_body" => continue,
                "throw_statement" if is_abort_throw(n, self.src) => return true,
                "method_invocation" if call_name(n, self.src) == "abort" => return true,
                _ => {}
            }
            let mut c = n.walk();
            for ch in n.children(&mut c) {
                stack.push(ch);
            }
        }
        false
    }

    /// An assumption or abort in a body: a skip. `assumeTrue(false)` and
    /// `abort()` written as statements of the body never run the test; any
    /// other assumption skips it only sometimes.
    fn body_skip(&self, body: Node) -> Option<String> {
        let src = self.src;
        let top: HashSet<usize> = named_children(body).iter().map(|n| n.id()).collect();
        let at_top = |n: Node| n.parent().is_some_and(|p| top.contains(&p.id()) || top.contains(&n.id()));
        let mut found = Vec::new();
        let mut stack = vec![body];
        while let Some(n) = stack.pop() {
            match n.kind() {
                "class_body" => continue,
                "method_invocation" if is_assumption(n, src) => {
                    let name = call_name(n, src);
                    let first = args_of(n).first().map(|a| text(*a, src).to_string()).unwrap_or_default();
                    let never = name == "abort"
                        || (name == "assumeTrue" && first == "false")
                        || (name == "assumeFalse" && first == "true");
                    let kind = if never && at_top(n) { "skip" } else { "conditional skip" };
                    found.push(Some(format!("{kind}: {}", snippet(n, src))));
                }
                "throw_statement" if is_abort_throw(n, src) => {
                    let kind = if top.contains(&n.id()) { "skip" } else { "conditional skip" };
                    found.push(Some(format!("{kind}: {}", snippet(n, src))));
                }
                _ => {}
            }
            let mut c = n.walk();
            for ch in n.children(&mut c) {
                stack.push(ch);
            }
        }
        pick(found)
    }
}

fn is_abort_throw(n: Node, src: &str) -> bool {
    let t = nospace(text(n, src));
    ["TestAbortedException", "AssumptionViolatedException", "SkipException", "TestSkippedException"].iter().any(|e| t.contains(e))
}

/// JUnit's `assumeTrue`/`assumeFalse`/`assumeThat`/`abort`, AssertJ's
/// `assumeThat(x)`, Truth's `assume()`.
fn is_assumption(call: Node, src: &str) -> bool {
    let name = call_name(call, src);
    let obj = call.child_by_field_name("object").map(|o| nospace(text(o, src)));
    let plain = obj.as_deref().is_none_or(|o| {
        let last = o.rsplit('.').next().unwrap_or(o);
        matches!(last, "Assume" | "Assumptions" | "TruthJUnit" | "BDDAssumptions")
    });
    match name.as_str() {
        "assumeTrue" | "assumeFalse" | "assumeNotNull" | "assumeThat" | "assumeNoException" | "abort" => plain,
        "assume" => plain && args_of(call).is_empty(),
        _ => false,
    }
}

// ---------------------------------------------------------------------------
// Parameter tables: `@ParameterizedTest` with `@ValueSource`, `@CsvSource`,
// `@MethodSource` and `@NullSource`/`@EmptySource`.

/// The token a CSV value gives for a parameter of type `ty`, the way a test
/// that writes the value out would spell it.
fn csv_token(v: Option<(String, bool)>, ty: &str) -> String {
    let Some((v, quoted)) = v else { return "null".to_string() };
    let ty = ty.rsplit('.').next().unwrap_or(ty);
    if quoted || matches!(ty, "String" | "CharSequence") {
        return format!("S:{v}");
    }
    if matches!(ty, "char" | "Character") {
        return format!("'{v}'");
    }
    if v == "true" || v == "false" {
        return v;
    }
    let num = v.trim_start_matches('-');
    if !num.is_empty() && num.chars().all(|c| c.is_ascii_digit() || matches!(c, '_' | 'l' | 'L')) {
        return int_token(&v);
    }
    if v.parse::<f64>().is_ok() {
        return float_token(&v);
    }
    format!("S:{v}")
}

/// One CSV line split into values: `None` for an empty unquoted value (null),
/// `Some((text, quoted))` otherwise.
fn csv_split(line: &str, delim: &str, quote: char) -> Vec<Option<(String, bool)>> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut in_quote = false;
    let chars: Vec<char> = line.chars().collect();
    let d: Vec<char> = delim.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if in_quote {
            if c == quote {
                if chars.get(i + 1) == Some(&quote) {
                    cur.push(quote);
                    i += 2;
                    continue;
                }
                in_quote = false;
            } else {
                cur.push(c);
            }
            i += 1;
            continue;
        }
        if c == quote && cur.trim().is_empty() {
            in_quote = true;
            quoted = true;
            cur.clear();
            i += 1;
            continue;
        }
        if !d.is_empty() && chars[i..].starts_with(&d) {
            out.push(csv_value(&cur, quoted));
            cur.clear();
            quoted = false;
            i += d.len();
            continue;
        }
        cur.push(c);
        i += 1;
    }
    out.push(csv_value(&cur, quoted));
    out
}

fn csv_value(s: &str, quoted: bool) -> Option<(String, bool)> {
    if quoted {
        return Some((s.to_string(), true));
    }
    let t = s.trim();
    if t.is_empty() { None } else { Some((t.to_string(), false)) }
}

type Rows = (Vec<Row>, Vec<(usize, String)>);

impl<'a, 't> Jx<'a, 't> {
    fn param(&self, m: Node<'t>, anns: &[Node<'t>]) -> Option<Param> {
        let src = self.src;
        if !anns.iter().any(|a| ann_name(*a, src) == "ParameterizedTest") {
            return None;
        }
        let params = param_names(m, src);
        let names: Vec<String> = params.iter().map(|(n, _)| n.clone()).collect();
        let types: Vec<String> = params.iter().map(|(_, t)| t.clone()).collect();
        let mut rows: Vec<Row> = Vec::new();
        let mut row_src: Vec<(usize, String)> = Vec::new();
        let mut table: Vec<String> = Vec::new();
        let mut readable = true;
        for a in anns {
            let an = ann_name(*a, src);
            if !an.ends_with("Source") {
                continue;
            }
            table.extend(self.toks(*a));
            let got: Option<Rows> = match an.as_str() {
                "ValueSource" => self.value_rows(*a),
                "CsvSource" => self.csv_rows(*a, &types),
                "MethodSource" => {
                    let (r, t) = self.method_rows(*a, m, names.len());
                    table.extend(t);
                    r
                }
                "NullSource" | "EmptySource" | "NullAndEmptySource" => {
                    let empty = match types.first().map(|t| t.as_str()) {
                        Some("String") | Some("CharSequence") => "S:".to_string(),
                        _ => "<empty>".to_string(),
                    };
                    let mut v = Vec::new();
                    if an != "EmptySource" {
                        v.push("null".to_string());
                    }
                    if an != "NullSource" {
                        v.push(empty);
                    }
                    let at = (line(*a), snippet(*a, src));
                    Some((v.iter().map(|t| Row::Positional(vec![vec![t.clone()]])).collect(), v.iter().map(|_| at.clone()).collect()))
                }
                _ => None,
            };
            match got {
                Some((r, s)) => {
                    rows.extend(r);
                    row_src.extend(s);
                }
                None => readable = false,
            }
        }
        Some(Param {
            names,
            rows: readable.then_some(rows),
            row_skipped: Vec::new(),
            row_src: if readable { row_src } else { Vec::new() },
            table,
            axes: Vec::new(),
        })
    }

    /// `@ValueSource(ints = {1, 2})`: one row per value.
    fn value_rows(&self, a: Node<'t>) -> Option<Rows> {
        let src = self.src;
        let args = a.child_by_field_name("arguments")?;
        let pair = named_children(args).into_iter().find(|c| c.kind() == "element_value_pair")?;
        let v = pair.child_by_field_name("value")?;
        let els = ann_elements(v);
        Some((
            els.iter().map(|e| Row::Positional(vec![self.toks(*e)])).collect(),
            els.iter().map(|e| (line(*e), snippet(*e, src))).collect(),
        ))
    }

    /// `@CsvSource({"1, 2", "3, 4"})` or `@CsvSource(textBlock = """...""")`.
    fn csv_rows(&self, a: Node<'t>, types: &[String]) -> Option<Rows> {
        let src = self.src;
        let delim = ann_arg(a, "delimiterString", src)
            .or_else(|| ann_arg(a, "delimiter", src))
            .map(|d| {
                let t = text(d, src);
                t[1.min(t.len())..t.len().saturating_sub(1)].to_string()
            })
            .unwrap_or_else(|| ",".to_string());
        let quote = ann_arg(a, "quoteCharacter", src)
            .and_then(|q| text(q, src).chars().nth(1))
            .unwrap_or('\'');
        let nulls: Vec<String> = ann_arg(a, "nullValues", src)
            .map(|v| ann_elements(v).iter().map(|e| string_value(*e, src)).collect())
            .unwrap_or_default();
        let headers = ann_arg(a, "useHeadersInDisplayName", src).is_some_and(|v| text(v, src) == "true");
        let mut lines: Vec<(usize, String)> = Vec::new();
        if let Some(v) = ann_arg(a, "value", src) {
            for e in ann_elements(v) {
                if e.kind() != "string_literal" {
                    return None;
                }
                lines.push((line(e), string_value(e, src)));
            }
        } else {
            let tb = ann_arg(a, "textBlock", src).filter(|tb| tb.kind() == "string_literal")?;
            for (k, l) in string_value(tb, src).lines().enumerate() {
                let t = l.trim();
                if !t.is_empty() && !t.starts_with('#') {
                    lines.push((line(tb) + 1 + k, t.to_string()));
                }
            }
        }
        if headers && !lines.is_empty() {
            lines.remove(0);
        }
        let mut rows = Vec::new();
        let mut srcs = Vec::new();
        for (ln, l) in lines {
            let vals: Vec<Vec<String>> = csv_split(&l, &delim, quote)
                .into_iter()
                .enumerate()
                .map(|(i, v)| {
                    let v = v.filter(|(s, q)| *q || !nulls.contains(s));
                    vec![csv_token(v, types.get(i).map(String::as_str).unwrap_or(""))]
                })
                .collect();
            rows.push(Row::Positional(vals));
            srcs.push((ln, lang::snippet_str(&l)));
        }
        Some((rows, srcs))
    }

    /// `@MethodSource("cases")`: the rows of `cases()` when it returns a literal
    /// list (`Stream.of(arguments(1, 2), ...)`, `List.of(...)`, `new Object[][] {...}`),
    /// and the tokens of each provider for the table.
    fn method_rows(&self, a: Node<'t>, m: Node<'t>, n_names: usize) -> (Option<Rows>, Vec<String>) {
        let src = self.src;
        let names: Vec<String> = match ann_arg(a, "value", src) {
            Some(v) => ann_elements(v).iter().map(|e| string_value(*e, src)).collect(),
            None => vec![field_text(m, "name", src)],
        };
        let mut rows: Vec<Row> = Vec::new();
        let mut srcs = Vec::new();
        let mut table = Vec::new();
        let mut readable = true;
        for n in names {
            let n = n.split('(').next().unwrap_or(&n).to_string();
            let Some(decl) = self.methods.get(&n).and_then(|v| v.iter().map(|(_, d)| *d).find(|d| param_names(*d, src).is_empty()))
            else {
                readable = false;
                continue;
            };
            if let Some(b) = decl.child_by_field_name("body") {
                table.extend(self.toks(b));
            }
            match self.provider_rows(decl, n_names) {
                Some((r, s)) => {
                    rows.extend(r);
                    srcs.extend(s);
                }
                None => readable = false,
            }
        }
        (readable.then_some((rows, srcs)), table)
    }

    fn provider_rows(&self, decl: Node<'t>, n_names: usize) -> Option<Rows> {
        let src = self.src;
        let body = decl.child_by_field_name("body")?;
        let stmts: Vec<Node> = named_children(body).into_iter().filter(|c| !is_comment(*c)).collect();
        let [ret] = stmts.as_slice() else { return None };
        if ret.kind() != "return_statement" {
            return None;
        }
        let e = unparen(named_children(*ret).into_iter().find(|c| !is_comment(*c))?);
        let els: Vec<Node> = match e.kind() {
            "method_invocation"
                if matches!(call_name(e, src).as_str(), "of" | "asList" | "newArrayList" | "stream")
                    && !(call_name(e, src) == "stream" && args_of(e).len() != 1) =>
            {
                let args = args_of(e);
                if call_name(e, src) == "stream" {
                    let arr = unparen(args[0]);
                    let init = if arr.kind() == "array_creation_expression" { arr.child_by_field_name("value")? } else { arr };
                    if init.kind() != "array_initializer" {
                        return None;
                    }
                    named_children(init).into_iter().filter(|c| !is_comment(*c)).collect()
                } else {
                    args
                }
            }
            "array_creation_expression" => {
                let init = e.child_by_field_name("value")?;
                named_children(init).into_iter().filter(|c| !is_comment(*c)).collect()
            }
            _ => return None,
        };
        let mut rows = Vec::new();
        let mut srcs = Vec::new();
        for el in els {
            let el = unparen(el);
            let vals: Vec<Vec<String>> = match el.kind() {
                "method_invocation" if matches!(call_name(el, src).as_str(), "of" | "arguments") => {
                    args_of(el).iter().map(|v| self.toks(*v)).collect()
                }
                "array_initializer" if n_names > 1 => {
                    named_children(el).into_iter().filter(|c| !is_comment(*c)).map(|v| self.toks(v)).collect()
                }
                "array_creation_expression" if n_names > 1 => {
                    let init = el.child_by_field_name("value")?;
                    named_children(init).into_iter().filter(|c| !is_comment(*c)).map(|v| self.toks(v)).collect()
                }
                _ => vec![self.toks(el)],
            };
            rows.push(Row::Positional(vals));
            srcs.push((line(el), snippet(el, src)));
        }
        Some((rows, srcs))
    }
}

// ---------------------------------------------------------------------------
// Building assertions.

/// A predicate: a comparison, a negation, `instanceof`, or a call such as
/// `x.equals(y)`, `s.contains(t)` or `list.isEmpty()`.
fn is_predicate(n: Node, src: &str) -> bool {
    let n = unparen(n);
    match n.kind() {
        "binary_expression" => {
            matches!(field_text(n, "operator", src).as_str(), "==" | "!=" | "<" | "<=" | ">" | ">=" | "&&" | "||")
        }
        "unary_expression" => field_text(n, "operator", src) == "!",
        "instanceof_expression" => true,
        "method_invocation" => matches!(
            call_name(n, src).as_str(),
            "equals" | "equalsIgnoreCase" | "contentEquals" | "deepEquals" | "contains" | "containsKey" | "containsValue"
                | "containsAll" | "startsWith" | "endsWith" | "matches" | "isEmpty"
        ),
        _ => false,
    }
}

fn negated_family(f: &str) -> (String, u8) {
    match f {
        "eq" => ("not_eq".into(), 1),
        "not_eq" => ("eq".into(), 3),
        "null" => ("not_null".into(), 1),
        "not_null" => ("null".into(), 3),
        "gt" => ("le".into(), 2),
        "ge" => ("lt".into(), 2),
        "lt" => ("ge".into(), 2),
        "le" => ("gt".into(), 2),
        "truthy" => ("falsy".into(), 1),
        "falsy" => ("truthy".into(), 1),
        f if f.starts_with("not_") => (f[4..].to_string(), 2),
        f => (format!("not_{f}"), 1),
    }
}

impl<'a, 't> Jx<'a, 't> {
    fn mk_toks(&self, family: &str, level: u8, subject: Vec<String>, expected: Vec<String>, symmetric: bool, at: Node) -> Assertion {
        Assertion {
            family: family.to_string(),
            level,
            subject,
            expected,
            symmetric,
            note: None,
            text: snippet(at, self.src),
            line: line(at),
            loose_subject: false,
            guard: None,
        }
    }

    /// Build an assertion. For symmetric checks the literal side becomes `expected`.
    fn mk(&self, family: &str, level: u8, subject: Option<Node>, expected: &[Node], symmetric: bool, at: Node) -> Assertion {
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
        let a = self.mk_toks(
            family,
            level,
            s.map(|n| self.toks(n)).unwrap_or_default(),
            comma_join(e.iter().map(|n| self.toks(*n)).collect()),
            symmetric,
            at,
        );
        let lits = (s.is_some_and(is_literal), e.len() == 1 && is_literal(e[0]));
        self.refine(a, lits)
    }

    /// Lower the level of checks that always pass or check only a part of the value.
    fn refine(&self, mut a: Assertion, (s_lit, e_lit): (bool, bool)) -> Assertion {
        if a.family == "eq" || a.family == "not_eq" {
            if !a.subject.is_empty() && a.subject == a.expected {
                a.level = 0;
                a.note = Some("compares a value with itself".into());
                return a;
            }
            if s_lit && e_lit {
                let same = a.subject == a.expected
                    || const_number(&a.subject).is_some_and(|x| const_number(&a.expected) == Some(x));
                if same == (a.family == "eq") {
                    a.level = 0;
                    a.note = Some("compares two constants".into());
                }
                return a;
            }
        }
        if a.family == "eq" && a.level == 3 {
            for tail in [&[".", "size", "(", ")"][..], &[".", "length", "(", ")"], &[".", "length"]] {
                if let Some(base) = strip_tail(&a.subject, tail) {
                    a.family = "length".into();
                    a.subject = base;
                    a.level = 2;
                    a.symmetric = false;
                    return a;
                }
            }
            if let Some(base) = strip_tail(&a.subject, &[".", "getClass", "(", ")"]) {
                a.family = "instance".into();
                a.subject = base;
                a.level = 2;
                a.symmetric = false;
                if let Some(t) = strip_tail(&a.expected, &[".", "class"]) {
                    a.expected = t;
                }
                return a;
            }
            if strip_tail(&a.subject, &[".", "hashCode", "(", ")"]).is_some() {
                a.level = 2;
                a.note = Some("checks only hashCode() of the value".into());
            }
        }
        a
    }

    fn negate(&self, mut a: Assertion, neg: bool) -> Assertion {
        if !neg || a.level == 0 || a.family == "fail" {
            return a;
        }
        let (f, l) = negated_family(&a.family);
        a.family = f;
        a.level = l;
        a
    }

    /// `assertTrue(true)` always passes; `assertTrue(false)` always fails.
    fn constant(&self, truth: bool, n: Node, at: Node) -> Assertion {
        if truth {
            let mut a = self.mk_toks("always", 0, self.toks(n), Vec::new(), false, at);
            a.note = Some("always true".into());
            a
        } else {
            self.mk_toks("fail", 3, Vec::new(), Vec::new(), false, at)
        }
    }

    /// `actual` equals `expected`; `true`/`false` compared with a predicate
    /// checks what the predicate checks.
    fn eq(&self, actual: Node, expected: Node, at: Node) -> Vec<Assertion> {
        let src = self.src;
        let (a, e) = (unparen(actual), unparen(expected));
        for (b, p) in [(e, a), (a, e)] {
            if matches!(b.kind(), "true" | "false") && is_predicate(p, src) {
                return self.condition(p, b.kind() == "false", at);
            }
        }
        for (n, x) in [(e, a), (a, e)] {
            if n.kind() == "null_literal" && x.kind() != "null_literal" {
                return vec![self.mk("null", 3, Some(x), &[], false, at)];
            }
        }
        vec![self.mk("eq", 3, Some(actual), &[expected], true, at)]
    }

    /// `subject == true` (or `false`), what `assertEquals(true, x)` reads as.
    fn bool_eq(&self, subject: Vec<String>, truth: bool, at: Node) -> Assertion {
        self.refine(self.mk_toks("eq", 3, subject, vec![truth.to_string()], true, at), (false, true))
    }

    /// The checks inside one condition (`assertTrue(c)`, `assert c;`,
    /// `assertThat(c).isTrue()`); `neg` when the condition must not hold.
    fn condition(&self, e: Node, neg: bool, at: Node) -> Vec<Assertion> {
        let src = self.src;
        let e = unparen(e);
        let loose = |this: &Self| vec![this.mk(if neg { "falsy" } else { "truthy" }, 1, Some(e), &[], false, at)];
        match e.kind() {
            "true" | "false" => vec![self.constant((e.kind() == "true") != neg, e, at)],
            "unary_expression" if field_text(e, "operator", src) == "!" => match e.child_by_field_name("operand") {
                Some(o) => self.condition(o, !neg, at),
                None => loose(self),
            },
            "binary_expression" => {
                let op = field_text(e, "operator", src);
                let (Some(l), Some(r)) = (e.child_by_field_name("left"), e.child_by_field_name("right")) else {
                    return loose(self);
                };
                match op.as_str() {
                    "&&" if !neg => [l, r].iter().flat_map(|s| self.condition(*s, false, at)).collect(),
                    "||" if neg => [l, r].iter().flat_map(|s| self.condition(*s, true, at)).collect(),
                    "||" if [l, r].iter().any(|s| unparen(*s).kind() == "true") => {
                        let mut a = self.mk("always", 0, Some(e), &[], false, at);
                        a.note = Some("`||` with `true` is always true".into());
                        vec![a]
                    }
                    "==" | "!=" => {
                        if (op == "==") != neg {
                            self.eq(l, r, at)
                        } else {
                            vec![self.negate(self.eq(l, r, at).remove(0), true)]
                        }
                    }
                    "<" | "<=" | ">" | ">=" => {
                        let fam = match op.as_str() {
                            "<" => "lt",
                            "<=" => "le",
                            ">" => "gt",
                            _ => "ge",
                        };
                        let a = self.mk(fam, 2, Some(l), &[r], false, at);
                        vec![self.negate(a, neg)]
                    }
                    _ => loose(self),
                }
            }
            "instanceof_expression" => {
                let left = e.child_by_field_name("left");
                let ty = e.child_by_field_name("right").map(|t| self.toks(t)).unwrap_or_default();
                let mut a = self.mk("instance", 2, left, &[], false, at);
                a.expected = ty;
                vec![self.negate(a, neg)]
            }
            "method_invocation" => {
                let name = call_name(e, src);
                let obj = e.child_by_field_name("object");
                let args = args_of(e);
                let obj_t = obj.map(|o| text(o, src)).unwrap_or("");
                let a = match (name.as_str(), args.len()) {
                    ("equals" | "deepEquals", 2) if matches!(obj_t, "Objects" | "Arrays" | "java.util.Objects") => {
                        return if neg { vec![self.negate(self.eq(args[0], args[1], at).remove(0), true)] } else { self.eq(args[0], args[1], at) };
                    }
                    ("equals" | "equalsIgnoreCase" | "contentEquals", 1) if obj.is_some() => {
                        let o = obj.unwrap_or(e);
                        return if neg { vec![self.negate(self.eq(o, args[0], at).remove(0), true)] } else { self.eq(o, args[0], at) };
                    }
                    ("contains" | "containsAll", _) if obj.is_some() && !args.is_empty() => self.mk("contains", 2, obj, &args, false, at),
                    ("containsKey", 1) if obj.is_some() => self.mk("contains_key", 2, obj, &args, false, at),
                    ("containsValue", 1) if obj.is_some() => self.mk("contains_value", 2, obj, &args, false, at),
                    ("startsWith" | "endsWith" | "matches", _) if obj.is_some() && !args.is_empty() => {
                        self.mk("match", 2, obj, &args, false, at)
                    }
                    ("isEmpty", 0) if obj.is_some() => {
                        if neg {
                            return vec![self.mk("not_empty", 1, obj, &[], false, at)];
                        }
                        let mut a = self.mk("length", 2, obj, &[], false, at);
                        a.expected = vec!["0".into()];
                        a
                    }
                    _ => return loose(self),
                };
                vec![self.negate(a, neg)]
            }
            _ if is_literal(e) => vec![self.constant(e.kind() != "null_literal" && !neg, e, at)],
            _ => loose(self),
        }
    }

    /// An exception check, keyed by the exception type (`raises` family).
    fn raises_toks(&self, ty: Vec<String>, subject: Vec<String>, at: Node) -> Assertion {
        let level = if broad_exception(&ty) { 1 } else { 2 };
        let mut a = self.mk_toks("raises", level, subject, ty, false, at);
        a.loose_subject = true;
        a
    }

    /// The code an executable argument runs: the body of `() -> f(x)` is `f ( x )`.
    fn exec_toks(&self, n: Option<Node>) -> Vec<String> {
        let Some(n) = n.map(unparen) else { return Vec::new() };
        if n.kind() == "lambda_expression"
            && let Some(b) = n.child_by_field_name("body")
        {
            if b.kind() == "block" {
                let stmts: Vec<Node> = named_children(b).into_iter().filter(|c| !is_comment(*c)).collect();
                if let [one] = stmts.as_slice()
                    && one.kind() == "expression_statement"
                    && let Some(x) = named_children(*one).into_iter().next()
                {
                    return self.toks(x);
                }
            }
            return self.toks(b);
        }
        self.toks(n)
    }
}

// ---------------------------------------------------------------------------
// JUnit, Hamcrest, AssertJ, Truth and Mockito.

const HAMCREST: &[&str] = &[
    "is", "equalTo", "sameInstance", "theInstance", "comparesEqualTo", "equalToIgnoringCase", "equalToIgnoringWhiteSpace",
    "equalToCompressingWhiteSpace", "samePropertyValuesAs", "equalToObject", "not", "nullValue", "notNullValue", "instanceOf",
    "isA", "any", "typeCompatibleWith", "containsString", "containsStringIgnoringCase", "hasItem", "hasItems", "hasItemInArray",
    "stringContainsInOrder", "startsWith", "endsWith", "matchesPattern", "matchesRegex", "startsWithIgnoringCase",
    "endsWithIgnoringCase", "hasSize", "arrayWithSize", "iterableWithSize", "aMapWithSize", "hasLength", "empty",
    "emptyIterable", "emptyArray", "emptyCollectionOf", "emptyIterableOf", "anEmptyMap", "emptyString", "isEmptyString",
    "emptyOrNullString", "isEmptyOrNullString", "blankString", "blankOrNullString", "contains", "containsInAnyOrder",
    "arrayContaining", "arrayContainingInAnyOrder", "containsInRelativeOrder", "greaterThan", "greaterThanOrEqualTo",
    "lessThan", "lessThanOrEqualTo", "closeTo", "hasEntry", "hasKey", "hasValue", "hasProperty", "hasToString", "everyItem",
    "allOf", "both", "anyOf", "either", "anything", "in", "isIn", "isOneOf", "oneOf",
];

/// AssertJ and Truth calls that change how a chain reports, not what it checks.
const FLUENT_MODIFIERS: &[&str] = &[
    "as", "describedAs", "withFailMessage", "overridingErrorMessage", "withRepresentation", "usingComparator",
    "usingElementComparator", "usingDefaultComparator", "usingRecursiveComparison", "usingFieldByFieldElementComparator",
    "usingRecursiveFieldByFieldElementComparator", "ignoringFields", "ignoringCase", "inOrder", "named", "withMessage",
    "comparingElementsUsing", "and", "withThreadDumpOnError", "inHexadecimal", "inBinary", "inUnicode", "ignoringCollectionOrder",
    "usingDefaultElementComparator", "withPrecision",
];

fn is_matcher(n: Node, src: &str) -> bool {
    let n = unparen(n);
    n.kind() == "method_invocation" && HAMCREST.contains(&call_name(n, src).as_str())
}

/// `assertSomething(...)`: an assertion helper by its name.
fn is_assert_name(name: &str) -> bool {
    name.strip_prefix("assert").is_some_and(|r| r.is_empty() || r.starts_with(|c: char| c.is_ascii_uppercase() || c == '_'))
}

/// `assertIllegalArgumentException(() -> ...)`: a helper named after the
/// exception it expects. The exception's name, if so.
fn raise_helper(name: &str) -> Option<&str> {
    let rest = name.strip_prefix("assert")?;
    let ok = (rest.ends_with("Exception") || rest.ends_with("Error"))
        && rest.starts_with(|c: char| c.is_ascii_uppercase())
        && !rest.contains("No")
        && !rest.contains("Not");
    ok.then_some(rest)
}

fn is_any_matcher(n: Node, src: &str) -> bool {
    let n = unparen(n);
    n.kind() == "method_invocation"
        && n.child_by_field_name("object").is_none_or(|o| matches!(text(o, src), "Mockito" | "ArgumentMatchers" | "Matchers"))
        && {
            let c = call_name(n, src);
            (c.starts_with("any") && c.chars().nth(3).is_none_or(|ch| ch.is_ascii_uppercase())) || matches!(c.as_str(), "isA" | "notNull" | "isNotNull")
        }
}

impl<'a, 't> Jx<'a, 't> {
    fn style_for(&self, obj: Option<&str>) -> Style {
        match obj.map(|o| o.rsplit('.').next().unwrap_or(o)) {
            Some("Assertions") => Style::Last,
            Some("TestCase") | Some("AssertJUnit") => Style::First,
            Some("Assert") if self.style == Style::Last => Style::First,
            _ => self.style,
        }
    }

    /// (expected, actual, delta) of `assertEquals` and friends.
    fn eq_args(&self, args: &[Node<'t>], style: Style) -> Option<(Node<'t>, Node<'t>, Option<Node<'t>>)> {
        let src = self.src;
        match (style, args.len()) {
            (_, 0 | 1) => None,
            (Style::TestNg, 2) => Some((args[1], args[0], None)),
            (Style::TestNg, 3) => Some((args[1], args[0], (!stringish(args[2], src)).then_some(args[2]))),
            (Style::TestNg, _) => Some((args[1], args[0], Some(args[2]))),
            (_, 2) => Some((args[0], args[1], None)),
            (Style::First, 3) if stringish(args[0], src) => Some((args[1], args[2], None)),
            (Style::First, 3) => Some((args[0], args[1], Some(args[2]))),
            (Style::First, _) => Some((args[1], args[2], Some(args[3]))),
            (_, 3) => Some((args[0], args[1], (!stringish(args[2], src)).then_some(args[2]))),
            _ => Some((args[0], args[1], Some(args[2]))),
        }
    }

    /// The checked value of a one-value assertion (`assertNull(msg, x)` in JUnit 4).
    fn one_arg(&self, args: &[Node<'t>], style: Style) -> Option<Node<'t>> {
        match (style, args.len()) {
            (_, 0) => None,
            (Style::First, 2) => Some(args[1]),
            _ => Some(args[0]),
        }
    }

    /// A JUnit (3, 4, 5) or TestNG assertion, `assertThat(x, matcher)`, or a
    /// Mockito `verifyNoMoreInteractions`. `None` when `name` is none of them.
    fn junit(&self, name: &str, args: &[Node<'t>], call: Node<'t>, obj: Option<&str>) -> Option<Vec<Assertion>> {
        let src = self.src;
        let style = self.style_for(obj);
        let v = match name {
            "assertEquals" | "assertSame" | "assertArrayEquals" | "assertIterableEquals" | "assertLinesMatch"
            | "assertEqualsNoOrder" | "assertEqualsDeep" => {
                let (exp, act, delta) = self.eq_args(args, style)?;
                match delta {
                    Some(d) => {
                        let mut a = self.mk("close", 3, Some(act), &[exp, d], false, call);
                        if a.subject == self.toks(exp) {
                            a.level = 0;
                            a.note = Some("compares a value with itself".into());
                        }
                        vec![a]
                    }
                    None => self.eq(act, exp, call),
                }
            }
            "assertNotEquals" | "assertNotSame" => {
                let (exp, act, _) = self.eq_args(args, style)?;
                vec![self.negate(self.eq(act, exp, call).remove(0), true)]
            }
            "assertNull" => vec![self.mk("null", 3, self.one_arg(args, style), &[], false, call)],
            "assertNotNull" => {
                let x = self.one_arg(args, style)?;
                if is_literal(x) && unparen(x).kind() != "null_literal" {
                    vec![self.constant(true, x, call)]
                } else {
                    vec![self.mk("not_null", 1, Some(x), &[], false, call)]
                }
            }
            "assertTrue" => self.condition(self.one_arg(args, style)?, false, call),
            "assertFalse" => self.condition(self.one_arg(args, style)?, true, call),
            "assertThrows" | "assertThrowsExactly" | "expectThrows" => {
                let ty = args.iter().find(|a| a.kind() == "class_literal").map(|t| type_toks(*t, src)).unwrap_or_default();
                let exec = args.iter().copied().find(|a| matches!(a.kind(), "lambda_expression" | "method_reference")).or(args.last().copied());
                vec![self.raises_toks(ty, self.exec_toks(exec), call)]
            }
            "assertDoesNotThrow" => {
                let exec = args.iter().copied().find(|a| matches!(a.kind(), "lambda_expression" | "method_reference")).or(args.first().copied());
                vec![self.mk_toks("not_raises", 1, self.exec_toks(exec), Vec::new(), false, call)]
            }
            "assertInstanceOf" if args.len() >= 2 => {
                let mut a = self.mk("instance", 2, Some(args[1]), &[], false, call);
                a.expected = type_toks(args[0], src);
                vec![a]
            }
            "assertTimeout" | "assertTimeoutPreemptively" if args.len() >= 2 => {
                vec![self.mk_toks("timeout", 2, self.exec_toks(Some(args[1])), self.toks(args[0]), false, call)]
            }
            "assertAll" => Vec::new(),
            "fail" | "failBecauseExceptionWasNotThrown" => vec![self.mk_toks("fail", 3, Vec::new(), Vec::new(), false, call)],
            "assertThat" if args.len() >= 2 => self.hamcrest(args, call),
            "verifyNoMoreInteractions" | "verifyNoInteractions" | "verifyZeroInteractions" => {
                vec![self.mk_toks("no_more_calls", 2, comma_join(args.iter().map(|a| self.toks(*a)).collect()), Vec::new(), false, call)]
            }
            _ => return None,
        };
        Some(v)
    }

    /// Hamcrest `assertThat([reason,] actual, matcher)`, or `assertThat(reason, condition)`.
    fn hamcrest(&self, args: &[Node<'t>], at: Node<'t>) -> Vec<Assertion> {
        let src = self.src;
        let (actual, matcher) = match args.len() {
            2 if !is_matcher(args[1], src) && stringish(args[0], src) => return self.condition(args[1], false, at),
            2 => (args[0], args[1]),
            _ => (args[1], args[2]),
        };
        self.matcher(actual, matcher, false, at)
    }

    fn matcher(&self, subj: Node<'t>, m: Node<'t>, neg: bool, at: Node<'t>) -> Vec<Assertion> {
        let src = self.src;
        let m = unparen(m);
        if !is_matcher(m, src) {
            let name = call_name(m, src);
            let fam = if name.is_empty() { "matches".to_string() } else { name };
            let mut a = self.mk(&fam, 2, Some(subj), &[], false, at);
            a.expected = self.toks(m);
            return vec![self.negate(a, neg)];
        }
        let name = call_name(m, src);
        let margs = args_of(m);
        let a0 = margs.first().copied();
        let one = |a: Assertion| vec![self.negate(a, neg)];
        let with = |fam: &str, level: u8| one(self.mk(fam, level, Some(subj), &margs, false, at));
        match name.as_str() {
            "is" | "equalTo" | "sameInstance" | "theInstance" | "comparesEqualTo" | "equalToIgnoringCase"
            | "equalToIgnoringWhiteSpace" | "equalToCompressingWhiteSpace" | "samePropertyValuesAs" | "equalToObject" => {
                let Some(x) = a0 else { return with("truthy", 1) };
                if name == "is" && is_matcher(x, src) {
                    return self.matcher(subj, x, neg, at);
                }
                self.eq(subj, x, at).into_iter().map(|a| self.negate(a, neg)).collect()
            }
            "not" => match a0 {
                Some(x) if is_matcher(x, src) => self.matcher(subj, x, !neg, at),
                Some(x) => self.eq(subj, x, at).into_iter().map(|a| self.negate(a, !neg)).collect(),
                None => with("truthy", 1),
            },
            "nullValue" => one(self.mk("null", 3, Some(subj), &[], false, at)),
            "notNullValue" => one(self.mk("not_null", 1, Some(subj), &[], false, at)),
            "instanceOf" | "isA" | "any" | "typeCompatibleWith" => {
                let mut a = self.mk("instance", 2, Some(subj), &[], false, at);
                a.expected = a0.map(|t| type_toks(t, src)).unwrap_or_default();
                one(a)
            }
            "containsString" | "containsStringIgnoringCase" | "hasItem" | "hasItems" | "hasItemInArray" | "stringContainsInOrder" => {
                with("contains", 2)
            }
            "startsWith" | "endsWith" | "matchesPattern" | "matchesRegex" | "startsWithIgnoringCase" | "endsWithIgnoringCase" => {
                with("match", 2)
            }
            "hasSize" | "arrayWithSize" | "iterableWithSize" | "aMapWithSize" | "hasLength" => with("length", 2),
            "empty" | "emptyIterable" | "emptyArray" | "emptyCollectionOf" | "emptyIterableOf" | "anEmptyMap" | "emptyString"
            | "isEmptyString" => {
                let mut a = self.mk("length", 2, Some(subj), &[], false, at);
                a.expected = vec!["0".into()];
                one(a)
            }
            "contains" | "containsInAnyOrder" | "arrayContaining" | "arrayContainingInAnyOrder" => with("items", 3),
            "greaterThan" => with("gt", 2),
            "greaterThanOrEqualTo" => with("ge", 2),
            "lessThan" => with("lt", 2),
            "lessThanOrEqualTo" => with("le", 2),
            "closeTo" => with("close", 3),
            "hasEntry" => with("contains_entry", 2),
            "hasKey" => with("contains_key", 2),
            "hasValue" => with("contains_value", 2),
            "hasToString" => match a0 {
                Some(x) if !is_matcher(x, src) => {
                    let mut s = self.toks(subj);
                    push_call(&mut s, "toString");
                    one(self.mk_toks("eq", 3, s, self.toks(x), true, at))
                }
                _ => with("hasToString", 2),
            },
            "allOf" | "both" if !neg => margs.iter().flat_map(|x| self.matcher(subj, *x, false, at)).collect(),
            "anyOf" | "either" | "allOf" | "both" => one(self.mk("any_of", 1, Some(subj), &margs, false, at)),
            "anything" => {
                let mut a = self.mk("always", 0, Some(subj), &[], false, at);
                a.note = Some("anything() matches every value".into());
                vec![a]
            }
            "in" | "isIn" | "isOneOf" | "oneOf" => with("in", 2),
            _ => with(&name, 2),
        }
    }

    /// One call of an AssertJ or Truth chain on the value `subj` (whose node
    /// is `node` while the chain has not moved to a part of it).
    fn fluent_check(&self, name: &str, args: &[Node<'t>], subj: &[String], node: Option<Node<'t>>, at: Node<'t>) -> Vec<Assertion> {
        let src = self.src;
        let s = || subj.to_vec();
        let e = || comma_join(args.iter().map(|a| self.toks(*a)).collect());
        let mk = |fam: &str, level: u8, expected: Vec<String>| self.mk_toks(fam, level, s(), expected, false, at);
        let on = |call: &str, fam: &str, level: u8| {
            let mut t = s();
            push_call(&mut t, call);
            self.mk_toks(fam, level, t, e(), fam == "eq", at)
        };
        let lit = (node.is_some_and(is_literal), args.len() == 1 && is_literal(args[0]));
        let a = match name {
            "isEqualTo" | "isSameAs" | "isSameInstanceAs" | "isEqualToComparingFieldByField" | "isEqualToIgnoringGivenFields"
            | "isEqualToIgnoringNullFields" | "isEqualToIgnoringCase" | "isEqualToIgnoringWhitespace"
            | "isEqualToNormalizingWhitespace" | "isEqualToIgnoringNewLines" | "isEqualToNormalizingNewlines"
            | "isEqualByComparingTo" | "isEqualToComparingOnlyGivenFields" | "isEqualToNormalizingPunctuationAndWhitespace" => {
                if let (Some(n), Some(x)) = (node, args.first()) {
                    return self.eq(n, *x, at);
                }
                match args.first().map(|x| unparen(*x).kind()) {
                    Some("null_literal") => mk("null", 3, Vec::new()),
                    _ => self.refine(self.mk_toks("eq", 3, s(), e(), true, at), lit),
                }
            }
            "isNull" => mk("null", 3, Vec::new()),
            "isZero" => self.refine(self.mk_toks("eq", 3, s(), vec!["0".into()], true, at), (false, true)),
            "isOne" => self.refine(self.mk_toks("eq", 3, s(), vec!["1".into()], true, at), (false, true)),
            "isNaN" => mk("nan", 3, Vec::new()),
            // Truth's and AssertJ's `isTrue()` pass only on `Boolean.TRUE` (null fails), so
            // they check exactly what `isEqualTo(true)` and `assertEquals(true, x)` check:
            // a predicate is read as what it checks, any other value as `x == true`.
            // `assertTrue(x)` stays loose (`truthy`); see `java_assert_true_stays_loose`.
            "isTrue" | "isFalse" => {
                let neg = name == "isFalse";
                return match node {
                    Some(n) if is_predicate(n, src) || is_literal(unparen(n)) => self.condition(n, neg, at),
                    Some(n) => vec![self.bool_eq(self.toks(n), !neg, at)],
                    None => vec![self.bool_eq(s(), !neg, at)],
                };
            }
            "containsExactly" | "containsExactlyInAnyOrder" | "containsExactlyElementsOf" | "containsExactlyInAnyOrderElementsOf"
            | "containsExactlyElementsIn" | "containsOnly" | "containsOnlyElementsOf" | "hasSameElementsAs"
            | "containsExactlyEntriesOf" | "containsOnlyKeys" | "containsExactlyEntriesIn" => mk("items", 3, e()),
            "hasMessage" => on("getMessage", "eq", 3),
            "hasToString" => on("toString", "eq", 3),
            "hasValue" => on("get", "eq", 3),
            "isCloseTo" => mk("close", 3, e()),
            "contains" | "containsAll" | "containsAtLeast" | "containsAtLeastElementsIn" | "containsSequence"
            | "containsSubsequence" | "containsOnlyOnce" | "containsIgnoringCase" | "containsAllEntriesOf" | "containsAllIn" => {
                mk("contains", 2, e())
            }
            "containsAnyOf" | "containsAnyElementsOf" | "containsAnyIn" => mk("contains_any", 2, e()),
            "containsKey" | "containsKeys" => mk("contains_key", 2, e()),
            "containsValue" | "containsValues" => mk("contains_value", 2, e()),
            "containsEntry" | "containsEntries" => mk("contains_entry", 2, e()),
            "hasSize" | "hasLength" | "hasSameSizeAs" => mk("length", 2, e()),
            "isEmpty" => mk("length", 2, vec!["0".into()]),
            "isGreaterThan" => mk("gt", 2, e()),
            "isGreaterThanOrEqualTo" | "isAtLeast" => mk("ge", 2, e()),
            "isLessThan" => mk("lt", 2, e()),
            "isLessThanOrEqualTo" | "isAtMost" => mk("le", 2, e()),
            "isPositive" => mk("gt", 2, vec!["0".into()]),
            "isNegative" => mk("lt", 2, vec!["0".into()]),
            "isNotNegative" => mk("ge", 2, vec!["0".into()]),
            "isNotPositive" => mk("le", 2, vec!["0".into()]),
            "isInstanceOf" | "isExactlyInstanceOf" | "isInstanceOfAny" | "hasSameClassAs" => {
                mk("instance", 2, comma_join(args.iter().map(|a| type_toks(*a, src)).collect()))
            }
            "startsWith" | "endsWith" | "matches" | "containsMatch" | "containsPattern" => mk("match", 2, e()),
            "hasMessageContaining" | "hasMessageContainingAll" => on("getMessage", "contains", 2),
            "hasMessageStartingWith" | "hasMessageEndingWith" | "hasMessageMatching" | "hasMessageFindingMatch" => {
                on("getMessage", "match", 2)
            }
            "hasCauseInstanceOf" | "hasRootCauseInstanceOf" | "hasCauseExactlyInstanceOf" => {
                let mut t = s();
                push_call(&mut t, "getCause");
                self.mk_toks("instance", 2, t, comma_join(args.iter().map(|a| type_toks(*a, src)).collect()), false, at)
            }
            "isIn" | "isAnyOf" | "isOneOf" | "isSubsetOf" => mk("in", 2, e()),
            "isNotNull" => mk("not_null", 1, Vec::new()),
            "isNotEqualTo" | "isNotSameAs" | "isNotSameInstanceAs" | "isNotEqualByComparingTo" => {
                self.refine(self.mk_toks("not_eq", 1, s(), e(), true, at), lit)
            }
            "isNotZero" => mk("not_eq", 1, vec!["0".into()]),
            "isNotEmpty" | "isNotBlank" | "isPresent" => mk("not_empty", 1, Vec::new()),
            "doesNotContain" | "doesNotContainAnyElementsOf" | "containsNoneOf" | "doesNotContainKey" | "doesNotContainEntry"
            | "doesNotContainValue" | "containsNoneIn" | "doesNotContainNull" => mk("not_contains", 1, e()),
            "isNotIn" | "isNoneOf" => mk("not_in", 1, e()),
            "isNotInstanceOf" => mk("not_instance", 1, comma_join(args.iter().map(|a| type_toks(*a, src)).collect())),
            "doesNotMatch" | "doesNotStartWith" | "doesNotEndWith" | "doesNotContainMatch" => mk("not_match", 1, e()),
            "isNotNaN" => mk("not_nan", 1, Vec::new()),
            "doesNotThrowAnyException" => mk("not_raises", 1, Vec::new()),
            other => mk(other, 2, e()),
        };
        vec![a]
    }
}

// ---------------------------------------------------------------------------
// Walking a test body.

/// The calls of a fluent chain, innermost first: `assertThat(x).isNotNull().isEqualTo(y)`
/// gives `[assertThat(x), isNotNull(), isEqualTo(y)]`.
fn chain_calls(call: Node) -> Vec<Node> {
    let mut v = vec![call];
    let mut cur = call;
    while let Some(o) = cur.child_by_field_name("object").filter(|o| o.kind() == "method_invocation") {
        v.push(o);
        cur = o;
    }
    v.reverse();
    v
}

fn is_statement(n: Node) -> bool {
    let k = n.kind();
    k.ends_with("_statement")
        || matches!(
            k,
            "block" | "local_variable_declaration" | "switch_block" | "switch_block_statement_group" | "switch_rule"
                | "class_declaration" | "record_declaration" | "interface_declaration" | "enum_declaration"
                | "catch_clause" | "finally_clause" | "explicit_constructor_invocation"
        )
}

const ASSERT_CLASSES: &[&str] = &[
    "Assert", "Assertions", "TestCase", "MatcherAssert", "AssertJUnit", "Mockito", "BDDMockito", "Truth", "Truth8",
    "Fail", "ArrayAsserts", "BDDAssertions",
];

struct Walker<'w, 'a, 't> {
    jx: &'w Jx<'a, 't>,
    /// The body being walked: a lambda kept in a local is run when its name is used again here.
    body: Option<Node<'t>>,
    rule_fields: &'w [String],
    /// Names bound to a caught exception (`E e = assertThrows(...)`, a `catch`
    /// parameter after `fail()`): checks on them refine the exception check.
    exc_vars: RefCell<Vec<String>>,
    /// Local assignments of inlined helpers, with the helper's parameters replaced.
    helper_locals: RefCell<Vec<(String, Vec<String>)>>,
    /// Helpers being inlined, so a recursive helper is not inlined into itself.
    active: Vec<usize>,
}

impl<'w, 'a, 't> Walker<'w, 'a, 't> {
    fn new(jx: &'w Jx<'a, 't>, body: Option<Node<'t>>, rule_fields: &'w [String]) -> Self {
        Walker { jx, body, rule_fields, exc_vars: Default::default(), helper_locals: Default::default(), active: Vec::new() }
    }

    fn src(&self) -> &'a str {
        self.jx.src
    }

    fn walk(&self, node: Node<'t>, ctx: Ctx, out: &mut Vec<Assertion>) {
        let src = self.src();
        match node.kind() {
            "block" | "constructor_body" | "switch_block_statement_group" => {
                let mut c = ctx;
                for st in named_children(node) {
                    self.any(st, c, out);
                    if matches!(st.kind(), "return_statement" | "throw_statement") || self.always_exits(st) {
                        c.unreachable = true;
                    }
                }
            }
            "local_variable_declaration" => {
                let mut c = node.walk();
                let decls: Vec<Node> = node.children_by_field_name("declarator", &mut c).collect();
                for d in decls {
                    let Some(v) = d.child_by_field_name("value") else { continue };
                    let var = field_text(d, "name", src);
                    self.bind(&var, v, ctx, out);
                }
            }
            "assert_statement" => {
                if let Some(c) = named_children(node).into_iter().find(|c| !is_comment(*c)) {
                    for mut a in self.jx.condition(c, false, node) {
                        self.tag(&mut a);
                        a.apply_ctx(&ctx);
                        out.push(a);
                    }
                }
            }
            "if_statement" => {
                let (never, always) = node.child_by_field_name("condition").map(|c| self.const_bool(c)).unwrap_or((false, false));
                if let Some(c) = node.child_by_field_name("condition") {
                    self.expr(c, ctx, out);
                }
                if let Some(c) = node.child_by_field_name("consequence") {
                    self.any(c, Ctx { dead: ctx.dead || never, ..ctx }, out);
                }
                if let Some(a) = node.child_by_field_name("alternative") {
                    self.any(a, Ctx { dead: ctx.dead || always, ..ctx }, out);
                }
            }
            "try_statement" | "try_with_resources_statement" => self.try_stmt(node, ctx, out),
            "throw_statement" => {
                let t = nospace(text(node, src));
                let fails = ["AssertionError", "AssertionFailedError", "ComparisonFailure"]
                    .iter()
                    .any(|e| t.starts_with(&format!("thrownew{e}(")) || t.contains(&format!(".{e}(")));
                if fails {
                    let mut a = self.jx.mk_toks("fail", 3, Vec::new(), Vec::new(), false, node);
                    a.apply_ctx(&ctx);
                    out.push(a);
                } else {
                    for ch in named_children(node) {
                        self.any(ch, ctx, out);
                    }
                }
            }
            "class_declaration" | "record_declaration" | "class_body" => {
                // A local or anonymous class: its methods may run.
                let kids = if node.kind() == "class_body" { named_children(node) } else { members(node) };
                for m in kids {
                    if let Some(b) = m.child_by_field_name("body").filter(|_| m.kind() == "method_declaration") {
                        self.walk(b, ctx, out);
                    }
                }
            }
            "line_comment" | "block_comment" => {}
            _ => {
                for ch in named_children(node) {
                    self.any(ch, ctx, out);
                }
            }
        }
    }

    fn any(&self, n: Node<'t>, ctx: Ctx, out: &mut Vec<Assertion>) {
        if is_statement(n) || n.kind() == "class_body" { self.walk(n, ctx, out) } else { self.expr(n, ctx, out) }
    }

    fn expr(&self, node: Node<'t>, ctx: Ctx, out: &mut Vec<Assertion>) {
        match node.kind() {
            "method_invocation" => {
                if let Some(v) = self.call(node, ctx) {
                    out.extend(v);
                    return;
                }
                for ch in named_children(node) {
                    self.any(ch, ctx, out);
                }
            }
            "lambda_expression" => {
                if let Some(b) = node.child_by_field_name("body") {
                    self.any(b, ctx, out);
                }
            }
            "assignment_expression" => {
                let left = node.child_by_field_name("left").filter(|l| l.kind() == "identifier");
                match (left, node.child_by_field_name("right")) {
                    (Some(l), Some(r)) => self.bind(text(l, self.src()), r, ctx, out),
                    _ => {
                        for ch in named_children(node) {
                            self.any(ch, ctx, out);
                        }
                    }
                }
            }
            "string_literal" | "identifier" | "line_comment" | "block_comment" => {}
            _ => {
                for ch in named_children(node) {
                    self.any(ch, ctx, out);
                }
            }
        }
    }

    /// `var = value`: a lambda or anonymous class kept in a variable runs only
    /// if the variable is used again; `e = assertThrows(...)` names the exception.
    fn bind(&self, var: &str, v: Node<'t>, ctx: Ctx, out: &mut Vec<Assertion>) {
        let v = unparen(v);
        let deferred = v.kind() == "lambda_expression"
            || (v.kind() == "object_creation_expression" && named_children(v).iter().any(|c| c.kind() == "class_body"));
        if deferred && !self.used_again(var) {
            self.expr(v, Ctx { uncalled: true, ..ctx }, out);
            return;
        }
        let before = out.len();
        self.expr(v, ctx, out);
        let raised = v.kind() == "method_invocation" && out[before..].iter().any(|a| a.family == "raises") && {
            let n = call_name(v, self.src());
            matches!(n.as_str(), "assertThrows" | "assertThrowsExactly" | "expectThrows") || raise_helper(&n).is_some()
        };
        if raised {
            self.exc_vars.borrow_mut().push(var.to_string());
        }
    }

    fn used_again(&self, var: &str) -> bool {
        let Some(b) = self.body else { return true };
        toks(b, self.src()).iter().filter(|t| *t == var).count() > 1
    }

    fn const_bool(&self, cond: Node) -> (bool, bool) {
        match unparen(cond).kind() {
            "true" => (false, true),
            "false" => (true, false),
            _ => (false, false),
        }
    }

    /// `if (true) return;`: nothing after it runs.
    fn always_exits(&self, st: Node) -> bool {
        st.kind() == "if_statement"
            && st.child_by_field_name("condition").is_some_and(|c| self.const_bool(c).1)
            && st.child_by_field_name("consequence").is_some_and(|b| {
                matches!(b.kind(), "return_statement" | "throw_statement")
                    || named_children(b).iter().any(|s| matches!(s.kind(), "return_statement" | "throw_statement"))
            })
    }

    /// A check on a caught exception (its variable, or `assertThrows(...).getMessage()`)
    /// refines the exception check it belongs to.
    fn tag(&self, a: &mut Assertion) {
        if a.family == "raises" || a.family == "raises_detail" {
            return;
        }
        let vars = self.exc_vars.borrow();
        let mut hit = false;
        for t in [&mut a.subject, &mut a.expected] {
            for (i, tok) in t.iter_mut().enumerate() {
                let _ = i;
                if vars.iter().any(|v| v == tok) {
                    *tok = THROWN.to_string();
                    hit = true;
                }
            }
            if let Some(k) = t.iter().position(|x| matches!(x.as_str(), "assertThrows" | "assertThrowsExactly" | "expectThrows") || raise_helper(x).is_some())
                && t.get(k + 1).is_some_and(|x| x == "(")
            {
                let mut depth = 0i32;
                let mut end = None;
                for (j, x) in t.iter().enumerate().skip(k + 1) {
                    match x.as_str() {
                        "(" => depth += 1,
                        ")" => {
                            depth -= 1;
                            if depth == 0 {
                                end = Some(j);
                                break;
                            }
                        }
                        _ => {}
                    }
                }
                if let Some(end) = end {
                    let start = if k >= 2 && t[k - 1] == "." { k - 2 } else { k };
                    t.splice(start..=end, [THROWN.to_string()]);
                    hit = true;
                }
            }
        }
        if hit {
            a.family = "raises_detail".to_string();
            a.symmetric = false;
        }
    }

    fn finish(&self, mut v: Vec<Assertion>, ctx: Ctx) -> Vec<Assertion> {
        for a in &mut v {
            self.tag(a);
            a.apply_ctx(&ctx);
        }
        v
    }

    fn call(&self, call: Node<'t>, ctx: Ctx) -> Option<Vec<Assertion>> {
        let src = self.src();
        let jx = self.jx;
        let name = call_name(call, src);
        let obj = call.child_by_field_name("object");
        let args = args_of(call);
        if let Some(v) = self.chain(call, ctx) {
            return Some(v);
        }
        let obj_t = obj.map(|o| nospace(text(o, src)));
        let plain = obj_t.as_deref().is_none_or(|o| matches!(o, "this" | "super"));
        let nested = |mut v: Vec<Assertion>| {
            for a in &args {
                self.expr(*a, ctx, &mut v);
            }
            Some(v)
        };
        // A helper of this file: its checks, with the call's arguments in.
        let owner = obj_t.as_deref().filter(|o| !plain && jx.classes.contains(*o));
        if (plain || owner.is_some())
            && let Some(decls) = jx.methods.get(&name)
            && let Some((_, decl)) = {
                let mine = || decls.iter().filter(|(c, _)| owner.is_none_or(|o| c == o));
                mine()
                    .find(|(_, d)| param_names(*d, src).len() == args.len())
                    .or_else(|| mine().find(|(_, d)| is_varargs(*d) && args.len() + 1 >= param_names(*d, src).len()))
            }
            && let Some(v) = self.inline(&name, *decl, call, &args, ctx)
        {
            return Some(v);
        }
        let assert_obj = plain
            || obj_t.as_deref().is_some_and(|o| ASSERT_CLASSES.contains(&o.rsplit('.').next().unwrap_or(o)));
        if assert_obj && let Some(v) = jx.junit(&name, &args, call, obj_t.as_deref()) {
            return nested(self.finish(v, ctx));
        }
        // JUnit 4 `ExpectedException`: `thrown.expect(E.class)`, `thrown.expectMessage("m")`.
        if let Some(o) = obj_t.as_deref()
            && self.rule_fields.iter().any(|f| f == o)
        {
            let mut msg = vec![THROWN.to_string()];
            push_call(&mut msg, "getMessage");
            let a = match name.as_str() {
                "expect" if args.first().is_some_and(|a| a.kind() == "class_literal") => {
                    let body = self.body.map(|b| toks(b, src)).unwrap_or_default();
                    jx.raises_toks(type_toks(args[0], src), body, call)
                }
                "expect" if args.first().is_some_and(|a| is_matcher(*a, src)) => {
                    jx.mk_toks("raises_detail", 2, vec![THROWN.into()], jx.toks(args[0]), false, call)
                }
                // `expectMessage` checks that the message contains the text.
                "expectMessage" => {
                    jx.mk_toks("raises_detail", 2, msg, comma_join(args.iter().map(|a| jx.toks(*a)).collect()), false, call)
                }
                "expectCause" => jx.mk_toks("raises_detail", 2, vec![THROWN.into()], comma_join(args.iter().map(|a| jx.toks(*a)).collect()), false, call),
                _ => return None,
            };
            let mut a = a;
            a.apply_ctx(&ctx);
            return Some(vec![a]);
        }
        // A helper from elsewhere, named after the exception it expects or as an assertion.
        if is_assert_name(&name) && obj.is_none_or(|o| matches!(o.kind(), "identifier" | "field_access" | "this" | "super")) {
            let a = if let Some(exc) = raise_helper(&name).filter(|_| {
                args.first().is_some_and(|a| matches!(a.kind(), "lambda_expression" | "method_reference"))
            }) {
                jx.raises_toks(vec![exc.to_string()], jx.exec_toks(args.first().copied()), call)
            } else if name.contains("Equal") && args.len() >= 2 {
                jx.mk("eq", 3, Some(args[0]), &args[1..2], true, call)
            } else {
                jx.mk(&name, 2, args.first().copied(), args.get(1..).unwrap_or(&[]), false, call)
            };
            return nested(self.finish(vec![a], ctx));
        }
        None
    }

    fn inline(&self, name: &str, decl: Node<'t>, call: Node<'t>, args: &[Node<'t>], ctx: Ctx) -> Option<Vec<Assertion>> {
        // Java tests often reach their checks through a chain of helpers (and
        // overloads that delegate to each other), so the chain may be deeper
        // than in Python; a helper already being inlined is never re-entered.
        if ctx.depth >= MAX_INLINE || self.active.contains(&decl.id()) {
            return None;
        }
        let body = decl.child_by_field_name("body")?;
        let mut active = self.active.clone();
        active.push(decl.id());
        let sub = Walker {
            jx: self.jx,
            body: Some(body),
            rule_fields: self.rule_fields,
            exc_vars: Default::default(),
            helper_locals: Default::default(),
            active,
        };
        let mut inner = Vec::new();
        sub.walk(body, Ctx { depth: ctx.depth + 1, ..Ctx::default() }, &mut inner);
        if inner.is_empty() {
            return None;
        }
        let params: Vec<String> = param_names(decl, self.src()).into_iter().map(|(n, _)| n).collect();
        let mut binds: Vec<(String, Vec<String>)> = params.iter().cloned().zip(args.iter().map(|a| self.jx.toks(*a))).collect();
        // A varargs parameter takes all the remaining arguments.
        if is_varargs(decl)
            && let Some(last) = params.last()
            && args.len() >= params.len()
        {
            binds.retain(|(p, _)| p != last);
            let rest = args[params.len() - 1..].iter().map(|a| self.jx.toks(*a)).collect();
            binds.push((last.clone(), comma_join(rest)));
        }
        {
            let mut mine = self.helper_locals.borrow_mut();
            let nested = sub.helper_locals.take();
            for (n, v) in self.jx.locals(body).into_iter().chain(nested) {
                if !params.contains(&n) && !mine.iter().any(|(k, _)| *k == n) {
                    mine.push((n, crate::extract_py::substitute(&v, &binds)));
                }
            }
        }
        for a in &mut inner {
            a.subject = crate::extract_py::substitute(&a.subject, &binds);
            a.expected = crate::extract_py::substitute(&a.expected, &binds);
            a.text = format!("{} (in {name})", a.text);
            a.line = line(call);
            self.tag(a);
            a.apply_ctx(&ctx);
        }
        Some(inner)
    }
}

/// How a fluent chain starts.
enum Start {
    /// `assertThat(x)`, `assertWithMessage(m).that(x)`, `then(x)`, `softly.assertThat(x)`.
    Value,
    /// `assertThatThrownBy(f)`, `assertThatExceptionOfType(E.class)`, `assertThatCode(f)`, ...
    Thrown,
    /// Mockito `verify(m[, mode])` or BDDMockito `then(m).should(...)`.
    Verify,
    /// AssertJ `assumeThat(x)`, Truth `assume().that(x)`: a skip, read by `body_skip`.
    Assume,
}

impl<'w, 'a, 't> Walker<'w, 'a, 't> {
    fn chain(&self, call: Node<'t>, ctx: Ctx) -> Option<Vec<Assertion>> {
        let src = self.src();
        let calls = chain_calls(call);
        let names: Vec<String> = calls.iter().map(|c| call_name(*c, src)).collect();
        let n_args = |i: usize| args_of(calls[i]).len();
        let mut found = None;
        for i in 0..calls.len() {
            let n = names[i].as_str();
            let start = match n {
                "verify" if i == 0 && n_args(0) >= 1 => Some(Start::Verify),
                "then" if i == 0 && n_args(0) == 1 && names.get(1).is_some_and(|x| x.starts_with("should")) => Some(Start::Verify),
                "assumeThat" if i == 0 && n_args(0) == 1 => Some(Start::Assume),
                "assume" | "assumeWithMessage" if i == 0 => Some(Start::Assume),
                "assertThatThrownBy" | "assertThatCode" | "assertThatExceptionOfType" | "assertThatNoException" | "assertThatException"
                | "assertThatIllegalArgumentException" | "assertThatIllegalStateException" | "assertThatNullPointerException"
                | "assertThatIOException" | "assertThatRuntimeException" | "assertThatIndexOutOfBoundsException"
                | "assertThatReflectiveOperationException"
                    if i == 0 =>
                {
                    Some(Start::Thrown)
                }
                _ if i == 0 && n_args(0) == 1 && (n.starts_with("assertThat") || n == "then" || n == "thenObject") => Some(Start::Value),
                "that" if n_args(i) == 1
                    && ((i == 1 && matches!(names[0].as_str(), "assertWithMessage" | "assert_" | "about" | "withMessage" | "assertAbout"))
                        || (i == 0 && calls[0].child_by_field_name("object").is_some_and(|o| text(o, src) == "expect"))) =>
                {
                    Some(Start::Value)
                }
                _ => None,
            };
            if let Some(s) = start {
                found = Some((i, s));
                break;
            }
        }
        let (i, start) = found?;
        let rest = &calls[i..];
        let mut v = match start {
            Start::Assume => return Some(Vec::new()),
            Start::Verify => self.verify(rest, &names[i..], call),
            Start::Thrown => self.thrown(rest, &names[i..], call),
            Start::Value => self.value_chain(rest, &names[i..], call),
        };
        v = self.finish(v, ctx);
        // Lambdas and nested checks in the arguments (`satisfies(x -> ...)`, `assertAll`).
        for c in rest {
            for a in args_of(*c) {
                self.expr(a, ctx, &mut v);
            }
        }
        Some(v)
    }

    fn value_chain(&self, calls: &[Node<'t>], names: &[String], at: Node<'t>) -> Vec<Assertion> {
        let jx = self.jx;
        let Some(subj_node) = args_of(calls[0]).first().copied() else { return Vec::new() };
        let mut subj = jx.toks(subj_node);
        let mut node = Some(subj_node);
        let mut within: Option<Vec<String>> = None;
        let mut out = Vec::new();
        for (c, name) in calls.iter().zip(names).skip(1) {
            let args = args_of(*c);
            let nav = match name.as_str() {
                "hasMessageThat" | "message" => Some("getMessage"),
                "hasCauseThat" | "cause" | "getCause" => Some("getCause"),
                "rootCause" | "getRootCause" => Some("getRootCause"),
                "size" => Some("size"),
                "asString" | "hasToStringThat" => Some("toString"),
                "get" | "element" | "first" | "last" | "singleElement" | "extracting" | "flatExtracting" | "extractingByKey"
                | "filteredOn" | "map" | "asList" | "asInstanceOf" | "value" | "keySet" | "values" | "elements" => Some(""),
                _ => None,
            };
            if let Some(nv) = nav {
                if nv.is_empty() {
                    subj.extend([".".to_string(), name.clone(), "(".to_string()]);
                    subj.extend(comma_join(args.iter().map(|a| jx.toks(*a)).collect()));
                    subj.push(")".to_string());
                } else {
                    push_call(&mut subj, nv);
                }
                node = None;
                continue;
            }
            if FLUENT_MODIFIERS.contains(&name.as_str()) {
                continue;
            }
            if matches!(name.as_str(), "isWithin" | "isNotWithin") {
                within = Some(comma_join(args.iter().map(|a| jx.toks(*a)).collect()));
                if name == "isNotWithin"
                    && let Some(w) = within.as_mut()
                {
                    w.insert(0, "!".to_string());
                }
                continue;
            }
            if name == "of"
                && let Some(tol) = within.take()
            {
                let not = tol.first().is_some_and(|t| t == "!");
                let mut e = comma_join(args.iter().map(|a| jx.toks(*a)).collect());
                e.push(",".to_string());
                e.extend(tol.into_iter().filter(|t| t != "!"));
                let (fam, level) = if not { ("not_close", 1) } else { ("close", 3) };
                out.push(jx.mk_toks(fam, level, subj.clone(), e, false, at));
                continue;
            }
            out.extend(jx.fluent_check(name, &args, &subj, node, at));
        }
        if out.is_empty() {
            let mut a = jx.mk_toks("expect", 0, subj, Vec::new(), false, at);
            a.note = Some("assertThat() without a check".into());
            out.push(a);
        }
        out
    }

    /// `assertThatThrownBy(f).isInstanceOf(E.class).hasMessage("m")` and the
    /// `assertThatExceptionOfType(E.class).isThrownBy(f).withMessage("m")` family.
    fn thrown(&self, calls: &[Node<'t>], names: &[String], at: Node<'t>) -> Vec<Assertion> {
        let jx = self.jx;
        let src = self.src();
        let root = names[0].as_str();
        let root_args = args_of(calls[0]);
        let mut exec: Option<Node> = None;
        let mut ty: Option<Vec<String>> = match root {
            "assertThatExceptionOfType" => root_args.first().map(|t| type_toks(*t, src)),
            "assertThatThrownBy" | "assertThatCode" | "assertThatNoException" => None,
            other => Some(vec![other.trim_start_matches("assertThat").to_string()]),
        };
        if matches!(root, "assertThatThrownBy" | "assertThatCode") {
            exec = root_args.first().copied();
        }
        let mut not_raises = false;
        let mut details = Vec::new();
        let msg = || {
            let mut t = vec![THROWN.to_string()];
            push_call(&mut t, "getMessage");
            t
        };
        let cause = || {
            let mut t = vec![THROWN.to_string()];
            push_call(&mut t, "getCause");
            t
        };
        for (c, name) in calls.iter().zip(names).skip(1) {
            let args = args_of(*c);
            let e = || comma_join(args.iter().map(|a| jx.toks(*a)).collect());
            let types = || comma_join(args.iter().map(|a| type_toks(*a, src)).collect());
            let d = |s: Vec<String>, level: u8, x: Vec<String>| jx.mk_toks("raises_detail", level, s, x, false, at);
            match name.as_str() {
                "isThrownBy" => exec = args.first().copied(),
                "doesNotThrowAnyException" => not_raises = true,
                "isInstanceOf" | "isExactlyInstanceOf" | "isInstanceOfAny" | "isOfAnyClassIn" => ty = Some(types()),
                "hasMessage" | "withMessage" => details.push(d(msg(), 3, e())),
                "hasMessageContaining" | "withMessageContaining" | "hasMessageContainingAll" | "withMessageContainingAll" => {
                    details.push(d(msg(), 2, e()))
                }
                "hasMessageStartingWith" | "hasMessageEndingWith" | "hasMessageMatching" | "withMessageStartingWith"
                | "withMessageEndingWith" | "withMessageMatching" | "hasMessageFindingMatch" => details.push(d(msg(), 2, e())),
                "hasMessageNotContaining" | "withMessageNotContaining" => details.push(d(msg(), 1, e())),
                "hasCauseInstanceOf" | "hasRootCauseInstanceOf" | "withCauseInstanceOf" | "withRootCauseInstanceOf"
                | "hasCauseExactlyInstanceOf" | "withCauseExactlyInstanceOf" => details.push(d(cause(), 2, types())),
                "hasCause" | "withCause" => details.push(d(cause(), 3, e())),
                "hasNoCause" | "withNoCause" => details.push(d(cause(), 2, vec!["null".into()])),
                n if FLUENT_MODIFIERS.contains(&n) => {}
                n => details.push(d(vec![THROWN.to_string()], 2, {
                    let mut x = vec![n.to_string()];
                    x.extend(e());
                    x
                })),
            }
        }
        let subject = jx.exec_toks(exec);
        if not_raises || root == "assertThatNoException" {
            return vec![jx.mk_toks("not_raises", 1, subject, Vec::new(), false, at)];
        }
        if root == "assertThatCode" && ty.is_none() && details.is_empty() {
            let mut a = jx.mk_toks("expect", 0, subject, Vec::new(), false, at);
            a.note = Some("assertThatCode() without a check".into());
            return vec![a];
        }
        let mut out = vec![jx.raises_toks(ty.unwrap_or_default(), subject, at)];
        out.extend(details);
        out
    }

    /// Mockito `verify(m[, mode]).call(args)`, BDDMockito `then(m).should([mode]).call(args)`.
    /// Exact by default; `atLeast`/`atMost` loosen the count to level 2,
    /// `atLeastOnce()` to level 1, and arguments that are all `any...()` matchers
    /// to level 2 (only the count is checked).
    fn verify(&self, calls: &[Node<'t>], names: &[String], at: Node<'t>) -> Vec<Assertion> {
        let jx = self.jx;
        let src = self.src();
        let root_args = args_of(calls[0]);
        let Some(mock) = root_args.first().copied() else { return Vec::new() };
        let (mode, k) = if names[0] == "then" {
            match names.get(1).map(String::as_str) {
                Some("shouldHaveNoMoreInteractions") | Some("shouldHaveNoInteractions") | Some("shouldHaveZeroInteractions") => {
                    return vec![jx.mk_toks("no_more_calls", 2, jx.toks(mock), Vec::new(), false, at)];
                }
                _ => (calls.get(1).and_then(|c| args_of(*c).first().copied()), 2),
            }
        } else {
            (root_args.get(1).copied(), 1)
        };
        let Some(method) = calls.get(k) else {
            let mut a = jx.mk_toks("called_with", 0, jx.toks(mock), Vec::new(), false, at);
            a.note = Some("verify() without a call".into());
            return vec![a];
        };
        let mname = call_name(*method, src);
        let margs = args_of(*method);
        let args_level = if !margs.is_empty() && margs.iter().all(|a| is_any_matcher(*a, src)) { 2 } else { 3 };
        let mut family = "called_with";
        let mut mode_toks: Vec<String> = Vec::new();
        let mut mode_level = 3;
        if let Some(md) = mode {
            let outer = call_name(md, src);
            let toks = jx.toks(md);
            match outer.as_str() {
                "times" if toks == ["times", "(", "1", ")"] => {}
                "times" | "only" | "calls" => mode_toks = toks,
                "never" => {
                    family = "not_called";
                    mode_level = 2;
                }
                "atLeastOnce" => {
                    mode_level = 1;
                    mode_toks = toks;
                }
                "atLeast" | "atMost" => {
                    mode_level = 2;
                    mode_toks = toks;
                }
                _ => mode_toks = toks,
            }
        }
        let mut subject = jx.toks(mock);
        subject.push(".".to_string());
        subject.push(mname);
        let mut expected = comma_join(margs.iter().map(|a| jx.toks(*a)).collect());
        if !mode_toks.is_empty() {
            expected.push(";".to_string());
            expected.extend(mode_toks);
        }
        vec![jx.mk_toks(family, args_level.min(mode_level), subject, expected, false, at)]
    }

    // -----------------------------------------------------------------------
    // try / catch.

    fn try_stmt(&self, node: Node<'t>, ctx: Ctx, out: &mut Vec<Assertion>) {
        let src = self.src();
        let body = node.child_by_field_name("body");
        let catches: Vec<Node> = named_children(node).into_iter().filter(|c| c.kind() == "catch_clause").collect();
        if let Some(r) = node.child_by_field_name("resources") {
            self.walk(r, ctx, out);
        }
        let types_of = |c: Node<'t>| -> Vec<Vec<String>> {
            let p = named_children(c).into_iter().find(|x| x.kind() == "catch_formal_parameter");
            let t = p.and_then(|p| named_children(p).into_iter().find(|x| x.kind() == "catch_type"));
            t.map(|t| named_children(t).into_iter().map(|x| toks(x, src)).collect()).unwrap_or_default()
        };
        let var_of = |c: Node<'t>| {
            named_children(c).into_iter().find(|x| x.kind() == "catch_formal_parameter").map(|p| field_text(p, "name", src))
        };
        let handler_of = |c: Node<'t>| c.child_by_field_name("body");
        let handler_checks = |c: Node<'t>| {
            let mut v = Vec::new();
            if let Some(h) = handler_of(c) {
                self.walk(h, Ctx::default(), &mut v);
            }
            !v.is_empty()
        };
        // `try { f(); fail(); } catch (E e) { ... }`: the old way to write `assertThrows(E.class, f)`.
        let stmts: Vec<Node> = body.map(|b| named_children(b).into_iter().filter(|c| !is_comment(*c)).collect()).unwrap_or_default();
        let idiom = !catches.is_empty() && stmts.last().is_some_and(|s| self.is_fail(*s));
        if idiom {
            let types: Vec<Vec<String>> = catches.iter().flat_map(|c| types_of(*c)).collect();
            let mut expected = Vec::new();
            for (i, t) in types.iter().enumerate() {
                if i > 0 {
                    expected.push("|".to_string());
                }
                expected.extend(t.iter().cloned());
            }
            let subject: Vec<String> = stmts[..stmts.len() - 1].iter().flat_map(|s| toks(*s, src)).collect();
            let mut a = self.jx.raises_toks(expected, subject, node);
            if types.iter().any(|t| broad_exception(t)) {
                a.level = 1;
            }
            let swallows = catches.iter().any(|c| {
                types_of(*c).iter().any(|t| catches_assertion_error(t))
                    && !handler_of(*c).is_some_and(|h| contains_kind(h, &["throw_statement"]))
                    && !handler_checks(*c)
            });
            if swallows {
                a.level = 0;
                a.note = Some("the catch also catches the AssertionError of fail()".into());
            }
            a.apply_ctx(&ctx);
            out.push(a);
            for s in &stmts[..stmts.len() - 1] {
                self.any(*s, ctx, out);
            }
            for c in &catches {
                if let Some(v) = var_of(*c) {
                    self.exc_vars.borrow_mut().push(v);
                }
                if let Some(h) = handler_of(*c) {
                    self.walk(h, ctx, out);
                }
            }
        } else {
            let swallow = catches.iter().any(|c| {
                types_of(*c).iter().any(|t| catches_assertion_error(t))
                    && !handler_of(*c).is_some_and(|h| contains_kind(h, &["throw_statement"]))
                    && !handler_checks(*c)
            });
            if let Some(b) = body {
                self.walk(b, Ctx { swallow: ctx.swallow || swallow, ..ctx }, out);
            }
            for c in &catches {
                if let Some(h) = handler_of(*c) {
                    self.walk(h, ctx, out);
                }
            }
        }
        for f in named_children(node).into_iter().filter(|c| c.kind() == "finally_clause") {
            for b in named_children(f) {
                self.walk(b, ctx, out);
            }
        }
    }

    /// `fail(...)` (JUnit, AssertJ) or `throw new AssertionError(...)` as a statement.
    fn is_fail(&self, st: Node) -> bool {
        let src = self.src();
        match st.kind() {
            "expression_statement" => named_children(st).into_iter().next().is_some_and(|e| {
                e.kind() == "method_invocation"
                    && matches!(call_name(e, src).as_str(), "fail" | "failBecauseExceptionWasNotThrown" | "shouldHaveThrown")
                    && e.child_by_field_name("object")
                        .is_none_or(|o| ASSERT_CLASSES.contains(&text(o, src).rsplit('.').next().unwrap_or("")))
            }),
            "throw_statement" => {
                let t = nospace(text(st, src));
                t.contains("AssertionError(") || t.contains("AssertionFailedError(")
            }
            _ => false,
        }
    }
}
