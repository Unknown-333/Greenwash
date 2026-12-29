//! Tests and assertions in Rust files.
//!
//! A test is a function with a test attribute (`#[test]`, `#[tokio::test]`,
//! `#[rstest]`, `#[test_case(...)]`, ...). Unit tests live next to the code they
//! test (`#[cfg(test)] mod tests`), so every `.rs` file outside `examples/` and
//! `benches/` is read; a file without tests gives none. Its full name is the
//! module path cargo prints: `tests::parses_empty`, `parser::tests::x`.
//!
//! Assertions are macros, which tree-sitter keeps as unparsed token trees. The
//! file is parsed a second time with the `!` of the check macros blanked out, so
//! `assert_eq!(a, b)` reads as the call `assert_eq (a, b)` with parsed arguments.
//! Byte offsets and lines do not move, so names and text come from the original.

use std::collections::{HashMap, HashSet};

use tree_sitter::Node;

use crate::lang::{self, Lang, line, named_children, snippet, text};
use crate::suite::{Assertion, Ctx, FileTests, Param, Row, TestCase, Uncollected};

const LANG: Lang = Lang::Rust;

/// The rows of a table and the line and one-line text of each.
type Rows = (Vec<Row>, Vec<(usize, String)>);

/// The skip text of a test with `#[should_panic]`. It is not an unconditional
/// skip (the test still runs), but adding it to a test that ran is a finding:
/// a check that fails now makes the test pass, like `xfail`.
const SHOULD_PANIC: &str = "#[should_panic]: the test passes only if it panics";

/// Folders under `tests/` that hold inputs for other tools (trybuild UI cases,
/// fixtures, snapshots), not code cargo compiles as tests.
const FIXTURE_DIRS: &[&str] =
    &["ui", "fixtures", "fixture", "testdata", "test_data", "test-data", "compile-fail", "compile_fail", "snapshots"];

/// The folders and file of `path`, and the index of the last folder that is a
/// cargo target root (`src`, `tests`, `benches`, `examples`).
fn target_root(path: &str) -> (Vec<&str>, Option<usize>) {
    let parts: Vec<&str> = path.split('/').collect();
    let dirs = parts.len().saturating_sub(1);
    let root = parts[..dirs].iter().rposition(|d| matches!(*d, "src" | "tests" | "benches" | "examples"));
    (parts, root)
}

/// Does cargo build this file into a test binary? Any `.rs` file except
/// examples and benches (their tests do not run with `cargo test`) and the
/// fixture folders under `tests/`.
pub fn is_test_file(path: &str) -> bool {
    let (parts, root) = target_root(path);
    let Some(r) = root else { return true };
    match parts[r] {
        "benches" | "examples" => false,
        "tests" => !parts[r + 1..parts.len() - 1].iter().any(|d| FIXTURE_DIRS.contains(d)),
        _ => true,
    }
}

fn under_tests(path: &str) -> bool {
    let (parts, root) = target_root(path);
    root.is_some_and(|r| parts[r] == "tests")
}

/// A Rust file whose tests are unit tests of the code in the same file, not an
/// integration test under `tests/`. Deleting it deletes its tests with their source.
pub fn hosts_unit_tests(path: &str) -> bool {
    lang::lang_of(path) == Some(LANG) && !under_tests(path)
}

/// The name a file stands for: its stem, or its folder for `mod.rs`, `lib.rs`, `main.rs`.
fn file_stem(path: &str) -> Option<&str> {
    let mut parts = path.rsplit('/');
    let stem = parts.next()?.strip_suffix(".rs")?;
    if matches!(stem, "mod" | "lib" | "main") { parts.next() } else { Some(stem) }
}

/// `deleted-with-source` for a Rust test; `None` for a test in another language.
/// A unit test was deleted with its source when its own file was deleted; an
/// integration test (`tests/cart.rs`) when a source file of the same name was.
pub fn deleted_with_source(bt: &TestCase, deleted: &[String]) -> Option<bool> {
    if lang::lang_of(&bt.file) != Some(LANG) {
        return None;
    }
    if deleted.contains(&bt.file) {
        return Some(true);
    }
    let Some(stem) = file_stem(&bt.file) else { return Some(false) };
    Some(deleted.iter().any(|d| hosts_unit_tests(d) && file_stem(d) == Some(stem)))
}

/// The module path of a file inside its crate: `src/lib.rs` and `tests/cli.rs`
/// are crate roots, `src/parser/mod.rs` is `parser`, `tests/builder/action.rs`
/// (a module of `tests/builder/main.rs`) is `action`.
fn module_prefix(path: &str) -> Vec<String> {
    let (parts, root) = target_root(path);
    let Some(r) = root else { return Vec::new() };
    let mut rest: Vec<String> = parts[r + 1..].iter().map(|s| s.trim_end_matches(".rs").to_string()).collect();
    let mut own_root = parts[r] != "src";
    if !own_root && rest.first().is_some_and(|s| s == "bin") && rest.len() > 1 {
        rest.remove(0);
        own_root = true;
    }
    if own_root {
        // `x.rs` is the root of target `x`; in `x/`, `main.rs` is.
        rest.remove(0);
        if rest.len() == 1 && rest[0] == "main" {
            rest.clear();
        }
    } else if rest.len() == 1 && (rest[0] == "lib" || rest[0] == "main") {
        rest.clear();
    }
    if rest.last().is_some_and(|s| s == "mod") {
        rest.pop();
    }
    rest
}

/// Does the text hold an attribute that names a test (`#[test]`, `#[cfg(test)]`,
/// `#[tokio::test]`, `#[rstest]`, ...) or a `proptest!` block? A file without one
/// has no tests, so a syntax error in it hides nothing.
fn has_test_markers(src: &str) -> bool {
    if src.contains("proptest!") {
        return true;
    }
    let b = src.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] != b'#' {
            i += 1;
            continue;
        }
        let mut j = i + 1;
        if b.get(j) == Some(&b'!') {
            j += 1;
        }
        if b.get(j) != Some(&b'[') {
            i += 1;
            continue;
        }
        let mut depth = 0usize;
        let mut k = j;
        while k < b.len() && k - j < 400 {
            match b[k] {
                b'[' => depth += 1,
                b']' => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                _ => {}
            }
            k += 1;
        }
        let end = k.min(b.len());
        let attr = String::from_utf8_lossy(&b[j..end]);
        if attr.contains("test") || attr.contains("quickcheck") {
            return true;
        }
        i = end.max(i + 1);
    }
    false
}

/// Macros whose arguments are read as expressions.
fn is_check_macro(name: &str) -> bool {
    name.starts_with("assert")
        || name.starts_with("debug_assert")
        || name.starts_with("prop_assert")
        || name.starts_with("expect_")
        || matches!(name, "matches" | "ensure" | "verify_that")
}

/// The last name of a path: `assert_eq` in `pretty_assertions::assert_eq`.
fn path_last<'s>(n: Node, src: &'s str) -> Option<&'s str> {
    match n.kind() {
        "identifier" => Some(text(n, src)),
        "scoped_identifier" => n.child_by_field_name("name").map(|x| text(x, src)),
        _ => None,
    }
}

fn macro_name<'s>(n: Node, src: &'s str) -> Option<&'s str> {
    path_last(n.child_by_field_name("macro")?, src)
}

/// `src` with the `!` of every check macro inside a function body blanked out
/// (and `proptest! { ... }` turned into plain test functions), and the byte
/// offsets of the blanked `!`. `None` when there is nothing to blank.
fn mask(src: &str, root: Node) -> Option<(String, HashSet<usize>)> {
    let mut spans: Vec<(usize, usize)> = Vec::new();
    let mut bodies: Vec<(usize, usize)> = Vec::new();
    let mut cands: Vec<(usize, bool)> = Vec::new();
    let mut stack = vec![(root, false)];
    while let Some((n, in_block)) = stack.pop() {
        if n.child_count() == 0 {
            continue;
        }
        let kids = lang::children(n);
        let kind = n.kind();
        if kind == "macro_invocation" && !in_block && macro_name(n, src) == Some("proptest") {
            proptest_spans(&kids, src, &mut spans, &mut bodies);
        }
        if matches!(kind, "macro_invocation" | "token_tree") {
            for i in 1..kids.len().saturating_sub(1) {
                if kids[i].kind() == "!"
                    && kids[i + 1].kind() == "token_tree"
                    && text(kids[i + 1], src).starts_with('(')
                    && path_last(kids[i - 1], src).is_some_and(is_check_macro)
                {
                    cands.push((kids[i].start_byte(), in_block));
                }
            }
        }
        let inner = in_block || kind == "block";
        for ch in kids {
            stack.push((ch, inner));
        }
    }
    let mut bangs = HashSet::new();
    for (p, in_block) in cands {
        if in_block || bodies.iter().any(|&(s, e)| s <= p && p < e) {
            spans.push((p, p + 1));
            bangs.insert(p);
        }
    }
    if spans.is_empty() {
        return None;
    }
    let mut bytes = src.as_bytes().to_vec();
    for (s, e) in spans {
        for b in &mut bytes[s..e] {
            if *b != b'\n' {
                *b = b' ';
            }
        }
    }
    Some((String::from_utf8(bytes).ok()?, bangs))
}

/// `proptest! { #[test] fn name(x in 0..10) { ... } }` as plain functions: the
/// macro call, its braces, inner attributes and the strategy lists are blanked.
fn proptest_spans(kids: &[Node], src: &str, spans: &mut Vec<(usize, usize)>, bodies: &mut Vec<(usize, usize)>) {
    let [name, bang, tt] = kids else { return };
    if bang.kind() != "!" || !text(*tt, src).starts_with('{') {
        return;
    }
    let inner = lang::children(*tt);
    if inner.len() < 2 {
        return;
    }
    spans.push((name.start_byte(), inner[0].end_byte()));
    spans.push((inner[inner.len() - 1].start_byte(), inner[inner.len() - 1].end_byte()));
    let items = &inner[1..inner.len() - 1];
    let mut i = 0;
    while i < items.len() {
        let k = items[i];
        if k.kind() == "#"
            && items.get(i + 1).is_some_and(|n| n.kind() == "!")
            && let Some(attr) = items.get(i + 2)
        {
            spans.push((k.start_byte(), attr.end_byte()));
            i += 3;
            continue;
        }
        if k.kind() == "fn"
            && let Some(params) = items.get(i + 2).filter(|p| p.kind() == "token_tree" && text(**p, src).starts_with('('))
        {
            if params.end_byte() - params.start_byte() > 2 {
                spans.push((params.start_byte() + 1, params.end_byte() - 1));
            }
            if let Some(j) = (i + 3..items.len()).find(|&j| items[j].kind() == "token_tree" && text(items[j], src).starts_with('{')) {
                bodies.push((items[j].start_byte(), items[j].end_byte()));
                i = j + 1;
                continue;
            }
        }
        i += 1;
    }
}

/// Macro names tree-sitter-rust 0.24 cannot read before `!` (`str![[...]]` from
/// snapbox is a syntax error to it): the primitive type names.
const PRIMITIVES: &[&str] =
    &["bool", "char", "str", "i8", "i16", "i32", "i64", "i128", "isize", "u8", "u16", "u32", "u64", "u128", "usize", "f32", "f64"];

/// `src` with the last letter of every macro name that is a primitive type
/// replaced by `_` (`str!` reads as `st_!`): same bytes and lines otherwise.
/// `None` when there is none.
fn rename_primitive_macros(src: &str) -> Option<String> {
    let b = src.as_bytes();
    let ident = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    let mut out: Option<Vec<u8>> = None;
    let mut i = 0;
    while i < b.len() {
        if !ident(b[i]) || (i > 0 && ident(b[i - 1])) {
            i += 1;
            continue;
        }
        let mut j = i;
        while j < b.len() && ident(b[j]) {
            j += 1;
        }
        let mut k = j;
        while k < b.len() && b[k] == b' ' {
            k += 1;
        }
        if b.get(k) == Some(&b'!') && PRIMITIVES.contains(&&src[i..j]) {
            let mut m = k + 1;
            while m < b.len() && b[m].is_ascii_whitespace() {
                m += 1;
            }
            if matches!(b.get(m), Some(b'(' | b'[' | b'{')) {
                out.get_or_insert_with(|| b.to_vec())[j - 1] = b'_';
            }
        }
        i = j;
    }
    out.and_then(|v| String::from_utf8(v).ok())
}

pub fn extract(path: &str, src: &str, root: Node, error_line: Option<usize>) -> FileTests {
    let mut out = FileTests::empty(path, LANG);
    // A syntax error in a file without tests hides no test.
    let markers = has_test_markers(src);
    out.error_line = error_line.filter(|_| markers);
    if !src.contains("test") && !src.contains("quickcheck") {
        return out;
    }
    // A file the grammar misreads only because of a macro name is read again
    // with that name blanked; a real syntax error elsewhere still counts.
    let renamed = error_line.and_then(|_| rename_primitive_macros(src));
    let reparsed = renamed.as_deref().and_then(|t| lang::parse(LANG, t));
    let (text, root) = match (&renamed, &reparsed) {
        (Some(t), Some(p)) => {
            out.error_line = p.error_line.filter(|_| markers);
            (t.as_str(), p.tree.root_node())
        }
        _ => (src, root),
    };
    match mask(text, root) {
        Some((masked, bangs)) => match lang::parse(LANG, &masked) {
            Some(p) => run(path, src, p.tree.root_node(), bangs, &mut out),
            None => run(path, src, root, HashSet::new(), &mut out),
        },
        None => run(path, src, root, HashSet::new(), &mut out),
    }
    out
}

fn run(path: &str, src: &str, root: Node, bangs: HashSet<usize>, out: &mut FileTests) {
    collect_comments(root, src, &mut out.comments);
    let mut rs = Rs { src, path, bangs, helpers: HashMap::new(), consts: HashMap::new(), gated: Default::default() };
    let prefix = module_prefix(path);
    rs.collect(root, &prefix);
    let scope = Scope { test_ctx: under_tests(path), ..Scope::default() };
    rs.module(root, &prefix, &scope, out);
    join_cfg_twins(&mut out.tests, &rs.gated.borrow());
}

fn collect_comments(node: Node, src: &str, out: &mut Vec<String>) {
    let mut stack = vec![node];
    while let Some(n) = stack.pop() {
        if matches!(n.kind(), "line_comment" | "block_comment") {
            out.push(text(n, src).to_string());
            continue;
        }
        let mut c = n.walk();
        for ch in n.children(&mut c) {
            stack.push(ch);
        }
    }
}

fn nospace(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect()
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

fn is_comment(n: Node) -> bool {
    matches!(n.kind(), "line_comment" | "block_comment")
}

fn field_text(n: Node, field: &str, src: &str) -> String {
    n.child_by_field_name(field).map(|x| text(x, src).to_string()).unwrap_or_default()
}

fn push_tokens(n: Node, src: &str, out: &mut Vec<String>) {
    match n.kind() {
        "line_comment" | "block_comment" => return,
        "string_literal" | "raw_string_literal" => {
            out.push(string_token(text(n, src)));
            return;
        }
        // Type arguments (`collect::<Vec<_>>()`, `Vec::<u8>::new()`) do not change
        // the value a check looks at.
        "generic_function" | "generic_type_with_turbofish" => {
            let inner = n.child_by_field_name("function").or_else(|| n.child_by_field_name("type"));
            if let Some(f) = inner {
                push_tokens(f, src, out);
                return;
            }
        }
        // `'x'` and `"x"` are the same text to check against (`contains('x')`).
        "char_literal" => {
            let t = text(n, src);
            match t.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')) {
                Some(inner) if !t.starts_with("b'") => out.push(format!("S:{inner}")),
                _ => out.push(t.to_string()),
            }
            return;
        }
        _ => {}
    }
    if n.child_count() == 0 {
        let t = text(n, src);
        if !t.trim().is_empty() {
            out.push(t.to_string());
        }
        return;
    }
    let mut c = n.walk();
    for ch in n.children(&mut c) {
        push_tokens(ch, src, out);
    }
}

/// `"a"`, `b"a"`, `r#"a"#` all give `S:a`.
fn string_token(raw: &str) -> String {
    match (raw.find('"'), raw.rfind('"')) {
        (Some(a), Some(b)) if b > a => format!("S:{}", &raw[a + 1..b]),
        _ => raw.to_string(),
    }
}

/// Index of the bracket that closes the one at `open`.
fn close_of(t: &[String], open: usize) -> Option<usize> {
    let mut depth = 0i32;
    for (k, tok) in t.iter().enumerate().skip(open) {
        match tok.as_str() {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => {
                depth -= 1;
                if depth == 0 {
                    return Some(k);
                }
            }
            _ => {}
        }
    }
    None
}

/// Index of the bracket that opens the one that closes at `close`.
fn open_of(t: &[String], close: usize) -> Option<usize> {
    let mut depth = 0i32;
    for k in (0..=close).rev() {
        match t[k].as_str() {
            ")" | "]" | "}" => depth += 1,
            "(" | "[" | "{" => {
                depth -= 1;
                if depth == 0 {
                    return Some(k);
                }
            }
            _ => {}
        }
    }
    None
}

/// The same value written another way gives the same tokens: a leading `&` or
/// `*`, a trailing `.unwrap()`, `.expect(..)`, `.clone()`, `.as_str()` and
/// friends, `"x".to_string()`, `String::from("x")`, `vec![..]` for `[..]`, and
/// `Some(x)` / `Ok(x)` around the whole value (`x.unwrap() == 3` is `x == Some(3)`).
fn norm(mut t: Vec<String>) -> Vec<String> {
    const SAME: &[&str] = &["unwrap", "clone", "as_str", "as_slice", "as_ref", "as_deref", "to_owned", "to_vec"];
    loop {
        let n = t.len();
        while t.len() > 1 && (t[0] == "&" || t[0] == "*") {
            t.remove(0);
            if t.len() > 1 && t[0] == "mut" {
                t.remove(0);
            }
        }
        if t.len() >= 4 && t.last().is_some_and(|x| x == ")")
            && let Some(o) = open_of(&t, t.len() - 1)
            && o >= 3
            && t[o - 2] == "."
        {
            let m = t[o - 1].as_str();
            let empty = o + 2 == t.len();
            let lit = o == 3 && t[0].starts_with("S:");
            if (empty && SAME.contains(&m)) || m == "expect" || (empty && lit && matches!(m, "to_string" | "into")) {
                t.truncate(o - 2);
            }
        }
        if t.len() == 6 && t[0] == "String" && t[1] == "::" && t[2] == "from" && t[3] == "(" && t[5] == ")" && t[4].starts_with("S:") {
            t = vec![t[4].clone()];
        }
        t = owned_strings(t);
        if t.len() >= 4 && t[0] == "vec" && t[1] == "!" && t[2] == "[" && close_of(&t, 2) == Some(t.len() - 1) {
            t.drain(..2);
        }
        if t.len() >= 4 && (t[0] == "Some" || t[0] == "Ok") && t[1] == "(" && close_of(&t, 1) == Some(t.len() - 1) {
            t.pop();
            t.drain(..2);
        }
        if t.len() == n {
            return t;
        }
    }
}

/// A string literal made a `String` (`"a".to_string()`, `"a".to_owned()`,
/// `"a".into()`, `String::from("a")`) anywhere in `t` is the literal itself.
fn owned_strings(t: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::with_capacity(t.len());
    let mut i = 0;
    while i < t.len() {
        let s = |k: usize| t.get(k).map(String::as_str);
        if t[i].starts_with("S:")
            && s(i + 1) == Some(".")
            && matches!(s(i + 2), Some("to_string" | "to_owned" | "into"))
            && s(i + 3) == Some("(")
            && s(i + 4) == Some(")")
        {
            out.push(t[i].clone());
            i += 5;
            continue;
        }
        if t[i] == "String"
            && s(i + 1) == Some("::")
            && s(i + 2) == Some("from")
            && s(i + 3) == Some("(")
            && s(i + 4).is_some_and(|x| x.starts_with("S:"))
            && s(i + 5) == Some(")")
        {
            out.push(t[i + 4].clone());
            i += 6;
            continue;
        }
        out.push(t[i].clone());
        i += 1;
    }
    out
}

/// Top-level groups of a token tree's children, split at `,`.
fn tt_groups(tt: Node) -> Vec<Vec<Node>> {
    let kids = lang::children(tt);
    let mut out = Vec::new();
    let mut cur = Vec::new();
    for k in kids.iter().skip(1).take(kids.len().saturating_sub(2)) {
        match k.kind() {
            "," => out.push(std::mem::take(&mut cur)),
            _ if is_comment(*k) => {}
            _ => cur.push(*k),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

#[derive(Clone, Copy, PartialEq)]
enum Tri {
    Yes,
    No,
    Unknown,
}

/// The value of a `cfg` predicate when tests run: `test` holds, `any()` and
/// `false` never do, anything that depends on the platform or features is unknown.
fn cfg_pred(nodes: &[Node], src: &str) -> Tri {
    match nodes {
        [n] => match text(*n, src) {
            "test" | "true" => Tri::Yes,
            "false" | "FALSE" => Tri::No,
            _ => Tri::Unknown,
        },
        [n, tt] if tt.kind() == "token_tree" => {
            let parts: Vec<Tri> = tt_groups(*tt).iter().map(|g| cfg_pred(g, src)).collect();
            match text(*n, src) {
                "any" if parts.contains(&Tri::Yes) => Tri::Yes,
                "any" if parts.iter().all(|p| *p == Tri::No) => Tri::No,
                "all" if parts.contains(&Tri::No) => Tri::No,
                "all" if parts.iter().all(|p| *p == Tri::Yes) => Tri::Yes,
                "not" if parts.len() == 1 => match parts[0] {
                    Tri::Yes => Tri::No,
                    Tri::No => Tri::Yes,
                    Tri::Unknown => Tri::Unknown,
                },
                _ => Tri::Unknown,
            }
        }
        _ => Tri::Unknown,
    }
}

#[derive(Clone, Default)]
struct Scope {
    /// A conditional skip that reaches every test of the module.
    skip: Option<String>,
    /// The module is compiled out (`#[cfg(any())]`).
    off: bool,
    /// Inside `#[cfg(test)]` or a file under `tests/`: a function here that
    /// lost its test attribute is reported as no longer collected.
    test_ctx: bool,
}

#[derive(Default)]
struct Attrs<'t> {
    test: bool,
    /// `#[case(...)]` or `#[test_case(...)]` attributes: one row each.
    rows: Vec<Node<'t>>,
    case_rows: bool,
    ignore: Option<String>,
    cond: Option<String>,
    off: bool,
    should_panic: Option<Node<'t>>,
    /// The attribute mentions `test` (`#[cfg(test)]`).
    test_cfg: bool,
    /// The predicate of a `#[cfg(...)]` that depends on the build, without spaces.
    cfg_pred: Option<String>,
}

struct Helper<'t> {
    module: Vec<String>,
    params: Vec<String>,
    body: Node<'t>,
}

struct Rs<'a, 't> {
    src: &'a str,
    path: &'a str,
    /// Byte offsets of the blanked `!` of check macros.
    bangs: HashSet<usize>,
    helpers: HashMap<String, Vec<Helper<'t>>>,
    consts: HashMap<String, Node<'t>>,
    /// Tests skipped only by their own `#[cfg(P)]`: index in the file's tests and `P`.
    gated: std::cell::RefCell<Vec<(usize, String)>>,
}

/// Two tests of the same name under `#[cfg(P)]` and `#[cfg(not(P))]` are one
/// test written twice: one of them is built in every configuration, so neither
/// is skipped. The one built without features comes first, so the base test
/// it was forked from is compared with it.
fn join_cfg_twins(tests: &mut [TestCase], gated: &[(usize, String)]) {
    for (k, (i, p)) in gated.iter().enumerate() {
        for (j, q) in &gated[k + 1..] {
            let complement = *p == format!("not({q})") || *q == format!("not({p})");
            if !complement || tests[*i].full != tests[*j].full {
                continue;
            }
            tests[*i].skip = None;
            tests[*j].skip = None;
            let (pos, neg) = if p.starts_with("not(") { (*j, *i) } else { (*i, *j) };
            let positive = if pos == *i { p } else { q };
            if positive.contains("feature") && pos < neg {
                tests.swap(pos, neg);
            }
        }
    }
}

fn param_names(f: Node, src: &str, only_case: bool) -> Vec<String> {
    let Some(params) = f.child_by_field_name("parameters") else { return Vec::new() };
    let mut out = Vec::new();
    let mut case = false;
    for p in named_children(params) {
        match p.kind() {
            "attribute_item" => case |= nospace(text(p, src)).starts_with("#[case"),
            "parameter" => {
                let pat = p.child_by_field_name("pattern");
                let name = pat.filter(|n| n.kind() == "identifier").map(|n| text(n, src).to_string());
                if !only_case || case {
                    out.push(name.unwrap_or_default());
                }
                case = false;
            }
            _ => case = false,
        }
    }
    out
}

impl<'a, 't> Rs<'a, 't> {
    fn toks(&self, n: Node) -> Vec<String> {
        let mut raw = Vec::new();
        push_tokens(n, self.src, &mut raw);
        lang::finish_tokens(raw, LANG)
    }

    fn toks_of(&self, nodes: &[Node]) -> Vec<String> {
        let mut raw = Vec::new();
        for n in nodes {
            push_tokens(*n, self.src, &mut raw);
        }
        lang::finish_tokens(raw, LANG)
    }

    /// First pass: the functions and constants of every module, for inlining
    /// helpers and reading tables written as constants.
    fn collect(&mut self, list: Node<'t>, path: &[String]) {
        let mut pending: Vec<Node<'t>> = Vec::new();
        for k in named_children(list) {
            match k.kind() {
                "attribute_item" => pending.push(k),
                _ if is_comment(k) => {}
                "function_item" => {
                    if !self.attrs(&pending).test
                        && let Some(body) = k.child_by_field_name("body")
                    {
                        let name = field_text(k, "name", self.src);
                        let params = param_names(k, self.src, false);
                        self.helpers.entry(name).or_default().push(Helper { module: path.to_vec(), params, body });
                    }
                    pending.clear();
                }
                "mod_item" => {
                    if let Some(body) = k.child_by_field_name("body") {
                        let mut p = path.to_vec();
                        p.push(field_text(k, "name", self.src));
                        self.collect(body, &p);
                    }
                    pending.clear();
                }
                "const_item" | "static_item" => {
                    if let Some(v) = k.child_by_field_name("value") {
                        self.consts.insert(field_text(k, "name", self.src), v);
                    }
                    pending.clear();
                }
                _ => pending.clear(),
            }
        }
    }

    /// The helper `name` seen from `module`: the one in the same module, else
    /// the one in the closest enclosing module, else any.
    fn helper(&self, name: &str, module: &[String]) -> Option<&Helper<'t>> {
        let list = self.helpers.get(name)?;
        let shared = |h: &&Helper| h.module.iter().zip(module).take_while(|(a, b)| a == b).count();
        list.iter()
            .filter(|h| h.module.len() <= module.len() && module.starts_with(&h.module))
            .max_by_key(|h| h.module.len())
            .or_else(|| list.iter().max_by_key(shared))
    }

    fn attrs(&self, items: &[Node<'t>]) -> Attrs<'t> {
        let src = self.src;
        let mut a = Attrs::default();
        for item in items {
            let Some(attr) = named_children(*item).into_iter().find(|c| c.kind() == "attribute") else { continue };
            let Some(path) = named_children(attr).into_iter().next() else { continue };
            let path = nospace(text(path, src));
            let last = path.rsplit("::").next().unwrap_or(&path);
            let args = attr.child_by_field_name("arguments");
            if path == "case" || path.starts_with("case::") {
                a.rows.push(*item);
                a.case_rows = true;
                continue;
            }
            match last {
                "test" | "wasm_bindgen_test" | "quickcheck" | "proptest" | "test_matrix" | "gtest" | "rstest" => a.test = true,
                "test_case" => {
                    a.test = true;
                    a.rows.push(*item);
                }
                "ignore" => a.ignore = Some(format!("{} (skipped unless run with --ignored)", snippet(*item, src))),
                "should_panic" => a.should_panic = Some(*item),
                "cfg" => {
                    let groups = args.map(|t| tt_groups(t)).unwrap_or_default();
                    let v = groups.first().map(|p| cfg_pred(p, src)).unwrap_or(Tri::Unknown);
                    a.test_cfg |= text(*item, src).contains("test");
                    match v {
                        Tri::No => a.off = true,
                        Tri::Unknown => {
                            a.cond = Some(format!("{}: conditional skip", snippet(*item, src)));
                            if let Some(p) = groups.first().filter(|p| !p.is_empty()) {
                                a.cfg_pred = Some(nospace(&src[p[0].start_byte()..p[p.len() - 1].end_byte()]));
                            }
                        }
                        Tri::Yes => {}
                    }
                }
                "cfg_attr" => {
                    let Some(groups) = args.map(|t| tt_groups(t)) else { continue };
                    let Some(pred) = groups.first() else { continue };
                    let v = cfg_pred(pred, src);
                    let ignores = groups[1..].iter().any(|g| g.first().is_some_and(|n| text(*n, src) == "ignore"));
                    match (v, ignores) {
                        (Tri::Yes, true) => {
                            a.ignore = Some(format!("{} (skipped unless run with --ignored)", snippet(*item, src)))
                        }
                        (Tri::Unknown, true) => a.cond = Some(format!("{}: conditional skip", snippet(*item, src))),
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        a
    }

    fn module(&self, list: Node<'t>, path: &[String], scope: &Scope, out: &mut FileTests) {
        let src = self.src;
        let kids = named_children(list);
        let mut scope = scope.clone();
        // `#![cfg(...)]` at the top of a file or module body applies to all of it.
        let inner: Vec<Node> = kids.iter().copied().filter(|k| k.kind() == "inner_attribute_item").collect();
        if !inner.is_empty() {
            let a = self.attrs(&inner);
            scope = self.enter(&scope, &a);
        }
        let mut pending: Vec<Node<'t>> = Vec::new();
        for k in kids {
            match k.kind() {
                "attribute_item" => pending.push(k),
                "inner_attribute_item" => {}
                _ if is_comment(k) => {}
                "function_item" => {
                    let a = self.attrs(&pending);
                    pending.clear();
                    let name = field_text(k, "name", src);
                    let full = full_name(path, &name);
                    if a.off || scope.off {
                        if a.test || scope.test_ctx {
                            out.uncollected.push(self.uncollected(k, full));
                        }
                        continue;
                    }
                    if a.test {
                        let t = self.test(k, &a, path, &scope);
                        if let (Some(p), Some(c)) = (&a.cfg_pred, &a.cond)
                            && t.skip.as_ref() == Some(c)
                        {
                            self.gated.borrow_mut().push((out.tests.len(), p.clone()));
                        }
                        out.tests.push(t);
                    } else if scope.test_ctx || name.to_ascii_lowercase().contains("test") {
                        out.uncollected.push(self.uncollected(k, full));
                    }
                }
                "mod_item" => {
                    let a = self.attrs(&pending);
                    pending.clear();
                    if let Some(body) = k.child_by_field_name("body") {
                        let mut p = path.to_vec();
                        p.push(field_text(k, "name", src));
                        let inner = self.enter(&scope, &a);
                        self.module(body, &p, &inner, out);
                    }
                }
                _ => pending.clear(),
            }
        }
    }

    /// The scope inside a module with these attributes.
    fn enter(&self, scope: &Scope, a: &Attrs) -> Scope {
        let mut s = scope.clone();
        s.off |= a.off;
        s.test_ctx |= a.test_cfg;
        if s.skip.is_none() {
            s.skip = a.ignore.clone().or_else(|| a.cond.clone());
        }
        s
    }

    fn uncollected(&self, f: Node, full: String) -> Uncollected {
        let body = f.child_by_field_name("body").map(|b| self.toks(b)).unwrap_or_default();
        Uncollected { name: full, body, line: line(f) }
    }

    fn test(&self, f: Node<'t>, a: &Attrs<'t>, path: &[String], scope: &Scope) -> TestCase {
        let src = self.src;
        let name = field_text(f, "name", src);
        let full = full_name(path, &name);
        let body = f.child_by_field_name("body").unwrap_or(f);
        let skip = a
            .ignore
            .clone()
            .or_else(|| scope.skip.clone())
            .or_else(|| a.cond.clone())
            .or_else(|| a.should_panic.map(|_| SHOULD_PANIC.to_string()));
        let written = self.locals(body);
        let lmap: HashMap<String, Vec<String>> = written.iter().map(|(n, v, _)| (n.clone(), v.clone())).collect();
        // The engine inlines one level. A name bound by a pattern stands for the
        // value it unwraps, with the locals before it resolved
        // (`let r = parse(..); let Ok(v) = r else ..` makes `v` stand for `parse(..)`,
        // as `r.unwrap()` would); a plain `let` stays as written.
        let mut locals: Vec<(String, Vec<String>)> = Vec::new();
        for (name, v, bound) in written {
            let v = if bound { substitute(&v, &locals) } else { v };
            locals.push((name, v));
        }
        let body_toks = self.toks(body);
        let w = Walker { rs: self, module: path, body_toks: &body_toks, locals: &lmap };
        let mut assertions = Vec::new();
        w.walk(body, Ctx::default(), &mut assertions);
        let binds = self.plain_binds(body);
        crate::suite::flag_constant_subjects(&mut assertions, &binds, &|name| crate::suite::name_lines(body, src, name, &["identifier"]));
        if let Some(sp) = a.should_panic {
            assertions.push(self.should_panic(sp));
        }
        let (param, returns) = match self.rows_param(f, a) {
            Some((p, r)) => (Some(p), r),
            None => (self.loop_param(body), None),
        };
        if let Some(r) = returns {
            assertions.push(r);
        }
        let checks: Vec<usize> = assertions.iter().filter(|x| x.level > 0).map(|x| x.line).collect();
        let first_check = checks.iter().copied().min().unwrap_or(usize::MAX);
        let early_return = self.early_return(body, first_check);
        let guarded = first_check_in_if(body, first_check);
        let param_skips = param.as_ref().map_or(0, |p| p.row_skipped.iter().filter(|s| **s).count());
        TestCase {
            file: self.path.to_string(),
            groups: path.to_vec(),
            name,
            full,
            line: line(f),
            header: lang::first_line(f, src),
            body: body_toks,
            assertions,
            skip,
            todo: false,
            param,
            param_skips,
            early_return,
            locals,
            guarded,
            skip_if: None,
            removed_if: None,
        }
    }

    /// Plain assignments that are statements of the test body itself:
    /// `let t = 36.0;`, `t = 36.0;`.
    fn plain_binds(&self, body: Node) -> Vec<crate::suite::Bind> {
        let mut out = Vec::new();
        let constant = |v: Option<Node>| {
            let t = norm(self.toks(v?));
            match t.as_slice() {
                [one] if crate::suite::const_token(one) => Some(one.clone()),
                _ => None,
            }
        };
        for st in named_children(body) {
            let (name, value, at) = match st.kind() {
                "let_declaration" => (st.child_by_field_name("pattern"), st.child_by_field_name("value"), st),
                "expression_statement" => {
                    let e = expr_of(st);
                    if e.kind() != "assignment_expression" {
                        continue;
                    }
                    (e.child_by_field_name("left"), e.child_by_field_name("right"), e)
                }
                _ => continue,
            };
            let Some(n) = name.filter(|n| n.kind() == "identifier") else { continue };
            // `let x = 1 else { .. }` is not a plain one.
            let value = if st.child_by_field_name("alternative").is_some() { None } else { constant(value) };
            out.push(crate::suite::Bind { name: text(n, self.src).to_string(), line: line(at), value });
        }
        out
    }

    /// `#[should_panic]` (any panic, level 1) or `#[should_panic(expected = "msg")]`
    /// (level 3): an exception check on the whole body.
    fn should_panic(&self, item: Node) -> Assertion {
        let mut msg = None;
        let mut stack = vec![item];
        while let Some(n) = stack.pop() {
            if matches!(n.kind(), "string_literal" | "raw_string_literal") {
                msg = Some(string_token(text(n, self.src)));
                break;
            }
            let mut c = n.walk();
            let kids: Vec<Node> = n.children(&mut c).collect();
            stack.extend(kids.into_iter().rev());
        }
        Assertion {
            family: "raises".into(),
            level: if msg.is_some() { 3 } else { 1 },
            subject: Vec::new(),
            expected: msg.into_iter().collect(),
            symmetric: false,
            note: None,
            text: snippet(item, self.src),
            line: line(item),
            loose_subject: true,
            guard: None,
        }
    }

    /// `Some(v)`, `Ok(v)` or `Err(e)` matched against `value`: the name bound and
    /// what it stands for (`value` itself for `Some`/`Ok`, as `value.unwrap()`
    /// reads; `value.unwrap_err()` for `Err`).
    fn unwrapped(&self, pat: Node, value: Node) -> Option<(String, Vec<String>)> {
        let pat = if pat.kind() == "match_pattern" { named_children(pat).into_iter().next()? } else { pat };
        if pat.kind() != "tuple_struct_pattern" {
            return None;
        }
        let ty = pat.child_by_field_name("type").map(|t| text(t, self.src))?;
        let inner: Vec<Node> = named_children(pat).into_iter().filter(|c| !is_comment(*c)).skip(1).collect();
        let [b] = inner.as_slice() else { return None };
        if b.kind() != "identifier" || text(*b, self.src) == "_" {
            return None;
        }
        let v = norm(self.toks(value));
        let stands = match ty {
            "Some" | "Ok" => v,
            "Err" => [v, vec![".".into(), "unwrap_err".into(), "(".into(), ")".into()]].concat(),
            _ => return None,
        };
        Some((text(*b, self.src).to_string(), stands))
    }

    /// `let name = value;` in a test body, outside closures and nested functions,
    /// and the names `let Some(v) = x else`, `if let Ok(v) = r` and the arms of a
    /// `match` bind to the unwrapped value.
    fn locals(&self, body: Node) -> Vec<(String, Vec<String>, bool)> {
        let mut out: Vec<(String, Vec<String>, bool)> = Vec::new();
        let mut stack = vec![body];
        while let Some(n) = stack.pop() {
            let mut found: Vec<(String, Vec<String>, bool)> = Vec::new();
            match n.kind() {
                "let_declaration" | "let_condition" => {
                    if let (Some(p), Some(v)) = (n.child_by_field_name("pattern"), n.child_by_field_name("value")) {
                        if p.kind() == "identifier" {
                            found.push((text(p, self.src).to_string(), norm(self.toks(v)), false));
                        } else {
                            found.extend(self.unwrapped(p, v).map(|(k, x)| (k, x, true)));
                        }
                    }
                }
                "match_expression" => {
                    if let (Some(v), Some(b)) = (n.child_by_field_name("value"), n.child_by_field_name("body")) {
                        for arm in named_children(b).into_iter().filter(|a| a.kind() == "match_arm") {
                            found.extend(arm.child_by_field_name("pattern").and_then(|p| self.unwrapped(p, v)).map(|(k, x)| (k, x, true)));
                        }
                    }
                }
                _ => {}
            }
            for (name, v, bound) in found {
                if !out.iter().any(|(k, _, _)| *k == name) {
                    out.push((name, v, bound));
                }
            }
            if matches!(n.kind(), "closure_expression" | "function_item") && n != body {
                continue;
            }
            let mut c = n.walk();
            let kids: Vec<Node> = n.children(&mut c).collect();
            stack.extend(kids.into_iter().rev());
        }
        out
    }

    /// A top-level `if ... { return; }` or `let ... else { return; }` before the
    /// first check: the test can end before it checks anything.
    fn early_return(&self, body: Node, first_check: usize) -> Option<usize> {
        for st in named_children(body) {
            if line(st) >= first_check {
                break;
            }
            let e = expr_of(st);
            let leaves = match e.kind() {
                "if_expression" => e.child_by_field_name("consequence").is_some_and(|c| self.leaves_test(c)),
                "let_declaration" => e.child_by_field_name("alternative").is_some_and(|c| self.leaves_test(c)),
                _ => false,
            };
            if leaves {
                return Some(line(st));
            }
        }
        None
    }

    /// Does this block `return` from the test without an error? (`return Err(..)`
    /// fails the test, so it is not a skip.)
    fn leaves_test(&self, block: Node) -> bool {
        let mut stack = vec![block];
        while let Some(n) = stack.pop() {
            match n.kind() {
                "return_expression" => {
                    let v = named_children(n).into_iter().find(|c| !is_comment(*c));
                    if !v.is_some_and(|v| text(v, self.src).trim_start().starts_with("Err")) {
                        return true;
                    }
                }
                "closure_expression" | "function_item" => continue,
                _ => {}
            }
            let mut c = n.walk();
            for ch in n.children(&mut c) {
                stack.push(ch);
            }
        }
        false
    }

    /// The table of an `#[rstest]` (`#[case(...)]` rows) or `#[test_case(...)]`
    /// test, and for `test_case` rows with `=> result` the check of the result.
    fn rows_param(&self, f: Node<'t>, a: &Attrs<'t>) -> Option<(Param, Option<Assertion>)> {
        if a.rows.is_empty() {
            return None;
        }
        let src = self.src;
        let mut names = param_names(f, src, a.case_rows);
        if names.is_empty() {
            names = param_names(f, src, false);
        }
        let mut rows = Vec::new();
        let mut row_skipped = Vec::new();
        let mut row_src = Vec::new();
        let mut table = Vec::new();
        let mut returns = None;
        for item in &a.rows {
            let attr = named_children(*item).into_iter().find(|c| c.kind() == "attribute")?;
            let tt = attr.child_by_field_name("arguments")?;
            // `test_case(a, b ; "name")` and `test_case(a => result)`: the values end at `;` or `=>`.
            let kids = lang::children(tt);
            if kids.len() < 2 {
                return None;
            }
            let inner = &kids[1..kids.len() - 1];
            let stop = inner.iter().position(|k| matches!(k.kind(), ";" | "=>")).unwrap_or(inner.len());
            let mut vals: Vec<Vec<String>> = Vec::new();
            let mut cur: Vec<Node> = Vec::new();
            for k in &inner[..stop] {
                if k.kind() == "," {
                    vals.push(owned_strings(self.toks_of(&cur)));
                    cur.clear();
                } else if !is_comment(*k) {
                    cur.push(*k);
                }
            }
            if !cur.is_empty() {
                vals.push(owned_strings(self.toks_of(&cur)));
            }
            let mut skipped = false;
            if inner.get(stop).is_some_and(|k| k.kind() == "=>") {
                let end = inner[stop + 1..].iter().position(|k| k.kind() == ";").map_or(inner.len(), |p| stop + 1 + p);
                let result = self.toks_of(&inner[stop + 1..end]);
                skipped = result.first().is_some_and(|t| t == "ignore");
                if returns.is_none() {
                    returns = Some(Assertion {
                        family: "returns".into(),
                        level: 3,
                        subject: vec!["<returned value>".into()],
                        expected: Vec::new(),
                        symmetric: false,
                        note: None,
                        text: snippet(*item, src),
                        line: line(*item),
                        loose_subject: false,
                        guard: None,
                    });
                }
                let mut r = vec!["=>".to_string()];
                r.extend(result);
                vals.push(r);
            }
            table.extend(vals.iter().flatten().cloned());
            rows.push(Row::Positional(vals));
            row_skipped.push(skipped);
            row_src.push((line(*item), snippet(*item, src)));
        }
        Some((Param { names, rows: Some(rows), row_skipped, row_src, table, axes: Vec::new() }, returns))
    }

    /// A `for` loop over a list of cases in the test body is a table, like a
    /// parametrize list: `for (input, want) in [("a", 1), ("b", 2)] { ... }`.
    /// Its rows are compared one by one when the test has only that loop and the
    /// list is written in the test (or bound once with `let` or `const`).
    fn loop_param(&self, body: Node<'t>) -> Option<Param> {
        let mut loops = Vec::new();
        let mut stack = vec![body];
        while let Some(n) = stack.pop() {
            if n.kind() == "for_expression" && n.child_by_field_name("body").is_some_and(|b| has_check_text(text(b, self.src))) {
                loops.push(n);
            }
            if matches!(n.kind(), "closure_expression" | "function_item") && n != body {
                continue;
            }
            let mut c = n.walk();
            let kids: Vec<Node> = n.children(&mut c).collect();
            stack.extend(kids.into_iter().rev());
        }
        let n = *loops.first()?;
        let pat = n.child_by_field_name("pattern")?;
        let value = n.child_by_field_name("value")?;
        let mut names = Vec::new();
        let mut st = vec![pat];
        while let Some(x) = st.pop() {
            if x.kind() == "identifier" && text(x, self.src) != "_" {
                names.push(text(x, self.src).to_string());
            }
            let mut c = x.walk();
            let kids: Vec<Node> = x.children(&mut c).collect();
            st.extend(kids.into_iter().rev());
        }
        let (table, fixed) = self.resolve_list(value, body);
        let rows = self.list_rows(table, names.len());
        let (mut rows, row_src) = match rows {
            Some((r, s)) => (Some(r), s),
            None => (None, Vec::new()),
        };
        // A `break` or `return` that every pass reaches runs the first row only; `row_src`
        // keeps every row written (see `analyze::stops_after_first_row`).
        let stops = |s: &Node| matches!(expr_of(*s).kind(), "break_expression" | "return_expression");
        if n.child_by_field_name("body").is_some_and(|b| named_children(b).iter().any(stops))
            && let Some(r) = rows.as_mut()
        {
            r.truncate(1);
        }
        let row_src = if loops.len() == 1 && fixed { row_src } else { Vec::new() };
        Some(Param { names, rows, row_skipped: Vec::new(), row_src, table: self.toks(table), axes: Vec::new() })
    }

    /// The list a loop runs over, through `&`, `.iter()` and friends and a local
    /// or constant name; and whether it is fixed (written in place, or bound once
    /// to a name that cannot change).
    fn resolve_list(&self, mut v: Node<'t>, body: Node<'t>) -> (Node<'t>, bool) {
        let mut fixed = true;
        for _ in 0..6 {
            v = unparen(v);
            match v.kind() {
                "reference_expression" => match v.child_by_field_name("value") {
                    Some(x) => v = x,
                    None => break,
                },
                "call_expression" => {
                    let Some(f) = v.child_by_field_name("function").filter(|f| f.kind() == "field_expression") else { break };
                    let m = field_text(f, "field", self.src);
                    if !matches!(m.as_str(), "iter" | "into_iter" | "copied" | "cloned" | "iter_mut") {
                        break;
                    }
                    match f.child_by_field_name("value") {
                        Some(x) => v = x,
                        None => break,
                    }
                }
                "identifier" => {
                    let name = text(v, self.src);
                    match self.local_value(body, name) {
                        Some((x, mutable)) => {
                            fixed &= !mutable;
                            v = x;
                        }
                        None => match self.consts.get(name) {
                            Some(x) => v = *x,
                            None => {
                                fixed = false;
                                break;
                            }
                        },
                    }
                }
                _ => break,
            }
        }
        let literal = matches!(v.kind(), "array_expression" | "macro_invocation");
        (v, fixed && literal)
    }

    /// The value of `let name = ...` in the body, and whether it is `let mut`.
    fn local_value(&self, body: Node<'t>, name: &str) -> Option<(Node<'t>, bool)> {
        let mut stack = vec![body];
        while let Some(n) = stack.pop() {
            if n.kind() == "let_declaration"
                && n.child_by_field_name("pattern").is_some_and(|p| p.kind() == "identifier" && text(p, self.src) == name)
                && let Some(v) = n.child_by_field_name("value")
            {
                let mutable = lang::children(n).iter().any(|c| c.kind() == "mutable_specifier");
                return Some((v, mutable));
            }
            if matches!(n.kind(), "closure_expression" | "function_item") && n != body {
                continue;
            }
            let mut c = n.walk();
            let kids: Vec<Node> = n.children(&mut c).collect();
            stack.extend(kids.into_iter().rev());
        }
        None
    }

    /// The rows of a literal list (`[...]` or `vec![...]`) and the line and text of each.
    fn list_rows(&self, table: Node, n_names: usize) -> Option<Rows> {
        let elems: Vec<Vec<Node>> = match table.kind() {
            "array_expression" => {
                if table.child_by_field_name("length").is_some() {
                    return None;
                }
                named_children(table).into_iter().filter(|c| !is_comment(*c)).map(|c| vec![c]).collect()
            }
            "macro_invocation" if macro_name(table, self.src) == Some("vec") => {
                let tt = named_children(table).into_iter().find(|c| c.kind() == "token_tree")?;
                tt_groups(tt)
            }
            _ => return None,
        };
        let mut rows = Vec::new();
        let mut src = Vec::new();
        for el in elems {
            let (first, last) = (*el.first()?, *el.last()?);
            src.push((line(first), lang::snippet_str(&self.src[first.start_byte()..last.end_byte()])));
            if n_names <= 1 {
                rows.push(Row::Positional(vec![owned_strings(self.toks_of(&el))]));
                continue;
            }
            let fields: Vec<Vec<String>> = match el.as_slice() {
                [t] if t.kind() == "tuple_expression" => {
                    named_children(*t).into_iter().filter(|c| !is_comment(*c)).map(|c| owned_strings(self.toks(c))).collect()
                }
                [t] if t.kind() == "token_tree" && text(*t, self.src).starts_with('(') => {
                    tt_groups(*t).iter().map(|g| owned_strings(self.toks_of(g))).collect()
                }
                _ => return None,
            };
            rows.push(Row::Positional(fields));
        }
        Some((rows, src))
    }

    /// Is this call one of the blanked check macros? Gives the macro's name.
    fn bang_call(&self, call: Node) -> Option<String> {
        let f = call.child_by_field_name("function")?;
        let name = path_last(f, self.src)?;
        let b = self.src.as_bytes();
        let mut p = f.end_byte();
        while p < b.len() && b[p].is_ascii_whitespace() {
            p += 1;
        }
        self.bangs.contains(&p).then(|| name.to_string())
    }

    fn asr(&self, family: &str, level: u8, subject: Vec<String>, expected: Vec<String>, at: Node) -> Assertion {
        Assertion {
            family: family.into(),
            level,
            subject,
            expected,
            symmetric: false,
            note: None,
            text: snippet(at, self.src),
            line: line(at),
            loose_subject: false,
            guard: None,
        }
    }

    /// A literal or a constant-like name (`None`, `Ordering::Less`, `MAX`):
    /// the side of a comparison that holds the expected value.
    fn constant(&self, n: Node) -> bool {
        let n = unparen(n);
        let src = self.src;
        match n.kind() {
            "integer_literal" | "float_literal" | "string_literal" | "raw_string_literal" | "char_literal"
            | "boolean_literal" | "unit_expression" => true,
            "unary_expression" => {
                text(n, src).starts_with('-') && named_children(n).into_iter().find(|c| !is_comment(*c)).is_some_and(|c| self.constant(c))
            }
            "reference_expression" => n.child_by_field_name("value").is_some_and(|v| self.constant(v)),
            "array_expression" | "tuple_expression" => {
                named_children(n).into_iter().filter(|c| !is_comment(*c)).all(|c| self.constant(c))
            }
            "macro_invocation" => {
                macro_name(n, src) == Some("vec")
                    && self.toks(n).iter().skip(2).all(|t| {
                        t.starts_with("S:") || t.parse::<f64>().is_ok() || matches!(t.as_str(), "[" | "]" | "(" | ")" | "," | "-" | "true" | "false")
                    })
            }
            "call_expression" => {
                n.child_by_field_name("function").is_some_and(|f| matches!(text(f, src), "Some" | "Ok" | "Err"))
                    && n.child_by_field_name("arguments").is_some_and(|a| {
                        named_children(a).into_iter().filter(|c| !is_comment(*c)).all(|c| self.constant(c))
                    })
            }
            "identifier" => {
                let t = text(n, src);
                t == "None" || (t.len() > 1 && t.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_'))
            }
            "scoped_identifier" => {
                n.child_by_field_name("name").is_some_and(|x| text(x, src).starts_with(|c: char| c.is_ascii_uppercase()))
            }
            _ => false,
        }
    }

    /// `(is false, is true)` for a constant condition.
    fn const_bool(&self, cond: Node) -> (bool, bool) {
        let c = unparen(cond);
        if c.kind() == "boolean_literal" {
            let t = text(c, self.src) == "true";
            return (!t, t);
        }
        (false, false)
    }

    /// A block that fails the test when it runs: `panic!(...)`, `unreachable!()`,
    /// `assert!(false)` or `return Err(...)`, maybe after printing.
    fn fail_block(&self, block: Node) -> bool {
        let mut fails = false;
        for st in named_children(block) {
            if is_comment(st) {
                continue;
            }
            let e = expr_of(st);
            match e.kind() {
                "macro_invocation" => match macro_name(e, self.src) {
                    Some("panic" | "unreachable") => fails = true,
                    Some("println" | "eprintln" | "print" | "eprint" | "dbg" | "error" | "warn" | "info" | "debug" | "trace") => {}
                    _ => return false,
                },
                "call_expression" if self.bang_call(e).as_deref() == Some("assert") => {
                    let args = call_args(e);
                    if args.first().and_then(|a| a.one()).is_some_and(|n| self.const_bool(n).0) {
                        fails = true;
                    } else {
                        return false;
                    }
                }
                "return_expression" if text(e, self.src).trim_start_matches("return").trim_start().starts_with("Err") => fails = true,
                _ => return false,
            }
        }
        fails
    }
}

fn full_name(path: &[String], name: &str) -> String {
    if path.is_empty() { name.to_string() } else { format!("{}::{name}", path.join("::")) }
}

/// The expression of an expression statement, or the node itself.
fn expr_of(st: Node) -> Node {
    if st.kind() == "expression_statement" {
        named_children(st).into_iter().find(|c| !is_comment(*c)).unwrap_or(st)
    } else {
        st
    }
}

/// Does the first check sit inside a top-level `if`? Then the test was already
/// conditional, and rewriting it as an early return is not a new skip.
fn first_check_in_if(body: Node, first: usize) -> bool {
    if first == usize::MAX {
        return false;
    }
    for st in named_children(body) {
        let (s, e) = (st.start_position().row + 1, st.end_position().row + 1);
        if s <= first && first <= e {
            return expr_of(st).kind() == "if_expression";
        }
    }
    false
}

fn has_check_text(t: &str) -> bool {
    t.contains("assert") || t.contains("panic!") || t.contains("expect_")
}

/// One argument of a call: normally one node; more when the parser could not
/// read it as one expression (a pattern in `matches!`, an inline snapshot).
#[derive(Clone)]
struct Arg<'t> {
    nodes: Vec<Node<'t>>,
}

impl<'t> Arg<'t> {
    fn one(&self) -> Option<Node<'t>> {
        match self.nodes.as_slice() {
            [n] if n.kind() != "ERROR" => Some(unparen(*n)),
            _ => None,
        }
    }
}

fn call_args(call: Node) -> Vec<Arg> {
    let Some(args) = call.child_by_field_name("arguments") else { return Vec::new() };
    let mut out = Vec::new();
    let mut cur = Vec::new();
    for ch in lang::children(args) {
        match ch.kind() {
            "(" | ")" => {}
            "," => {
                if !cur.is_empty() {
                    out.push(Arg { nodes: std::mem::take(&mut cur) });
                }
            }
            _ if is_comment(ch) => {}
            _ => cur.push(ch),
        }
    }
    if !cur.is_empty() {
        out.push(Arg { nodes: cur });
    }
    out
}

/// A pattern that names no binding and no wildcard (`Some(3)`, `Err(E::NotFound)`):
/// matching it is an equality check.
fn literal_pattern(p: &[String]) -> bool {
    !p.is_empty()
        && p.iter().enumerate().all(|(i, t)| {
            let after_path = i > 0 && p[i - 1] == "::";
            match t.as_str() {
                "_" | ".." | "..=" | "|" | "if" | "@" | "{" | "ref" | "mut" => false,
                "true" | "false" => true,
                _ if t.starts_with(|c: char| c.is_ascii_lowercase() || c == '_') => {
                    after_path || p.get(i + 1).is_some_and(|n| n == "::" || n == "(")
                }
                _ => true,
            }
        })
}

/// `Some(x)`, `Err(_)`, `Ok(..)`: the variant, with a binding or wildcard inside.
fn any_inside(p: &[String], variant: &str) -> bool {
    p.len() == 4
        && p[0] == variant
        && p[1] == "("
        && p[3] == ")"
        && (p[2] == "_" || p[2] == ".." || p[2].starts_with(|c: char| c.is_ascii_lowercase() || c == '_'))
}

fn substitute(toks: &[String], binds: &[(String, Vec<String>)]) -> Vec<String> {
    let mut out = Vec::with_capacity(toks.len());
    for t in toks {
        match binds.iter().find(|(p, _)| p == t) {
            Some((_, v)) => out.extend(v.iter().cloned()),
            None => out.push(t.clone()),
        }
    }
    out
}

/// `r.unwrap_err()`, `r.expect_err(..)` or `r.err().unwrap()` at the top level of
/// `t`: the result `r`, what follows, and the level such a check can reach. The
/// whole error or its message (`.to_string()`) is exact; anything else
/// (`.kind()`) is the error kind without its message.
fn err_chain(t: &[String]) -> Option<(Vec<String>, Vec<String>, u8)> {
    let mut depth = 0i32;
    for i in 0..t.len() {
        match t[i].as_str() {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => depth -= 1,
            "." if depth == 0 && i > 0 => {
                let m = t.get(i + 1).map(String::as_str);
                let open = i + 2;
                if t.get(open).map(String::as_str) != Some("(") {
                    continue;
                }
                let close = close_of(t, open)?;
                let end = match m {
                    Some("unwrap_err" | "expect_err") => close,
                    Some("err") if close == open + 1 && t.get(close + 1).is_some_and(|x| x == ".")
                        && matches!(t.get(close + 2).map(String::as_str), Some("unwrap" | "expect"))
                        && t.get(close + 3).is_some_and(|x| x == "(") =>
                    {
                        close_of(t, close + 3)?
                    }
                    _ => continue,
                };
                let rest = t[end + 1..].to_vec();
                let exact = rest.is_empty() || rest == [".", "to_string", "(", ")"];
                return Some((t[..i].to_vec(), rest, if exact { 3 } else { 2 }));
            }
            _ => {}
        }
    }
    None
}

struct Walker<'w, 'a, 't> {
    rs: &'w Rs<'a, 't>,
    module: &'w [String],
    body_toks: &'w [String],
    locals: &'w HashMap<String, Vec<String>>,
}

impl<'w, 'a, 't> Walker<'w, 'a, 't> {
    fn src(&self) -> &'a str {
        self.rs.src
    }

    fn push(&self, mut a: Assertion, ctx: &Ctx, out: &mut Vec<Assertion>) {
        self.finish(&mut a);
        a.apply_ctx(ctx);
        if ctx.swallow && !(ctx.uncalled || ctx.floating || ctx.dead || ctx.unreachable) {
            a.note = Some("inside a catch_unwind whose result is thrown away".into());
        }
        out.push(a);
    }

    fn walk(&self, node: Node<'t>, ctx: Ctx, out: &mut Vec<Assertion>) {
        let src = self.src();
        let rs = self.rs;
        match node.kind() {
            "block" => {
                let mut c = ctx;
                for st in named_children(node) {
                    let before = out.len();
                    self.walk(st, c, out);
                    let e = expr_of(st);
                    if e.kind() == "return_expression" || (e.kind() == "if_expression" && self.always_returns(e)) {
                        c.unreachable = true;
                    } else if c.guard.is_none()
                        && !out[before..].iter().any(|a| a.level >= 1)
                        && let Some(g) = self.leaves_if(e)
                    {
                        c.guard = Some((g, line(st)));
                    }
                }
            }
            "line_comment" | "block_comment" | "attribute_item" | "inner_attribute_item" => {}
            "function_item" => {
                let name = field_text(node, "name", src);
                let called = count(self.body_toks, &name) > 1;
                if let Some(b) = node.child_by_field_name("body") {
                    self.walk(b, Ctx { uncalled: ctx.uncalled || !called, ..ctx }, out);
                }
            }
            "let_declaration" => {
                let pat = node.child_by_field_name("pattern");
                let value = node.child_by_field_name("value");
                match (pat, value) {
                    (Some(p), Some(v)) if v.kind() == "closure_expression" && p.kind() == "identifier" => {
                        let called = count(self.body_toks, text(p, src)) > 1;
                        if let Some(b) = v.child_by_field_name("body") {
                            self.walk(b, Ctx { uncalled: ctx.uncalled || !called, ..ctx }, out);
                        }
                    }
                    (Some(p), Some(v)) if text(p, src) == "_" && self.discarded_unwrap(v).is_some() => {
                        if let Some(a) = self.discarded_unwrap(v) {
                            self.push(a, &ctx, out);
                        }
                    }
                    (_, Some(v)) => self.walk(v, ctx, out),
                    _ => {}
                }
                if let Some(alt) = node.child_by_field_name("alternative") {
                    if let (Some(p), Some(v), true) = (pat, value, rs.fail_block(alt)) {
                        // `let Some(x) = v else { panic!() };` checks that `v` matches.
                        let a = self.pattern_check(rs.toks(v), rs.toks(p), true, node);
                        self.push(a, &ctx, out);
                    } else {
                        self.walk(alt, ctx, out);
                    }
                }
            }
            "expression_statement" => {
                let e = expr_of(node);
                if let Some(a) = self.discarded_unwrap(e) {
                    self.push(a, &ctx, out);
                    return;
                }
                for ch in named_children(node) {
                    self.walk(ch, ctx, out);
                }
            }
            "if_expression" => self.if_expr(node, ctx, out),
            // `for s in ["3"; 0] { ... }`: the body never runs.
            "for_expression" if self.loops_over_nothing(node) => {
                for ch in named_children(node) {
                    self.walk(ch, Ctx { dead: true, ..ctx }, out);
                }
            }
            "match_expression" => {
                // `Ok(_) => panic!(..)` checks that the value is not `Ok`.
                let value = node.child_by_field_name("value");
                if let Some(v) = value {
                    self.walk(v, ctx, out);
                }
                let Some(body) = node.child_by_field_name("body") else { return };
                for arm in named_children(body) {
                    let pat = arm.child_by_field_name("pattern");
                    let res = arm.child_by_field_name("value");
                    match (value, pat, res) {
                        (Some(v), Some(p), Some(r)) if self.fails(r) && !matches!(text(p, src).trim(), "_" | "") => {
                            let a = self.pattern_check(norm(rs.toks(v)), rs.toks(p), false, arm);
                            self.push(a, &ctx, out);
                        }
                        (_, _, Some(r)) => self.walk(r, ctx, out),
                        _ => {}
                    }
                }
            }
            "call_expression" => {
                if let Some(v) = self.call(node, ctx) {
                    out.extend(v);
                    return;
                }
                for ch in named_children(node) {
                    self.walk(ch, ctx, out);
                }
            }
            "macro_invocation" => self.macro_inv(node, ctx, out),
            _ => {
                for ch in named_children(node) {
                    self.walk(ch, ctx, out);
                }
            }
        }
    }

    /// A `for` over an empty list as written (`[]`, `[x; 0]`, `vec![]`, `0..0`), or over a
    /// name bound once to one that cannot change.
    fn loops_over_nothing(&self, node: Node<'t>) -> bool {
        let src = self.src();
        let Some(value) = node.child_by_field_name("value") else { return false };
        let empty = |v: Node| {
            let flat: String = text(v, src).chars().filter(|c| !c.is_whitespace()).collect();
            match v.kind() {
                "array_expression" => {
                    named_children(v).iter().all(|c| matches!(c.kind(), "line_comment" | "block_comment"))
                        || v.child_by_field_name("length").is_some_and(|l| text(l, src).trim() == "0")
                }
                "macro_invocation" => matches!(flat.as_str(), "vec![]" | "vec!()") || (flat.starts_with("vec![") && flat.ends_with(";0]")),
                "range_expression" => flat.split_once("..").is_some_and(|(a, b)| !a.is_empty() && a == b && a.bytes().all(|c| c.is_ascii_digit())),
                _ => false,
            }
        };
        if empty(unparen(value)) {
            return true;
        }
        // Look the name up only when the file holds an empty list at all.
        if !["[]", "!()", ";0]", "; 0]"].iter().any(|e| src.contains(e)) {
            return false;
        }
        let mut f = node.parent();
        while let Some(x) = f.filter(|x| x.kind() != "function_item") {
            f = x.parent();
        }
        let Some(body) = f.and_then(|x| x.child_by_field_name("body")) else { return false };
        let (v, fixed) = self.rs.resolve_list(value, body);
        fixed && empty(v)
    }

    /// A match arm that fails the test: `panic!(..)`, `unreachable!()`, or a block that does.
    fn fails(&self, e: Node) -> bool {
        match e.kind() {
            "macro_invocation" => matches!(macro_name(e, self.src()), Some("panic" | "unreachable")),
            "block" => self.rs.fail_block(e),
            _ => false,
        }
    }

    /// `r.unwrap();`, `r.expect("..");`, `r?;` or `r.unwrap_err();` on a variable,
    /// the value thrown away: the statement only checks `r`, as
    /// `assert!(r.is_ok())` does. An unwrap whose value is used, or on a call
    /// (`fs::write(..).unwrap()`), is setup, not a check.
    fn discarded_unwrap(&self, e: Node<'t>) -> Option<Assertion> {
        let rs = self.rs;
        let (recv, fam) = match e.kind() {
            "try_expression" => (named_children(e).into_iter().find(|c| !is_comment(*c))?, "ok"),
            "call_expression" => {
                let f = e.child_by_field_name("function").filter(|f| f.kind() == "field_expression")?;
                let fam = match field_text(f, "field", rs.src).as_str() {
                    "unwrap" | "expect" => "ok",
                    "unwrap_err" | "expect_err" => "raises",
                    _ => return None,
                };
                (f.child_by_field_name("value")?, fam)
            }
            _ => return None,
        };
        (recv.kind() == "identifier").then(|| rs.asr(fam, 1, vec![text(recv, rs.src).to_string()], Vec::new(), e))
    }

    /// `if true { return; }`: nothing after it runs.
    fn always_returns(&self, e: Node) -> bool {
        e.child_by_field_name("condition").is_some_and(|c| self.rs.const_bool(c).1)
            && e.child_by_field_name("consequence")
                .is_some_and(|b| named_children(b).iter().any(|s| expr_of(*s).kind() == "return_expression"))
    }

    /// `if cond { return; }` in a function, or `if cond { continue; }` in a loop
    /// over a literal table: an `if` without `else` whose block only leaves and
    /// does not fail. What comes after it in the same block runs only on some paths.
    fn leaves_if(&self, e: Node<'t>) -> Option<crate::suite::Guard> {
        use crate::suite::Guard;
        if e.kind() != "if_expression" || e.child_by_field_name("alternative").is_some() {
            return None;
        }
        if e.child_by_field_name("condition").is_some_and(|c| self.rs.const_bool(c) != (false, false)) {
            return None;
        }
        let cons = e.child_by_field_name("consequence")?;
        if self.rs.fail_block(cons) {
            return None;
        }
        let last = expr_of(*named_children(cons).iter().rfind(|c| !is_comment(**c))?);
        let mut up = e.parent();
        match last.kind() {
            "return_expression" => {
                while let Some(p) = up {
                    match p.kind() {
                        "function_item" => return Some(Guard::Return),
                        "closure_expression" => return None,
                        _ => up = p.parent(),
                    }
                }
                None
            }
            "continue_expression" | "break_expression" => {
                while let Some(p) = up {
                    match p.kind() {
                        "for_expression" => {
                            let value = p.child_by_field_name("value")?;
                            let mut f = p.parent();
                            while let Some(x) = f.filter(|x| x.kind() != "function_item") {
                                f = x.parent();
                            }
                            let body = f.and_then(|x| x.child_by_field_name("body"))?;
                            let (v, _) = self.rs.resolve_list(value, body);
                            return matches!(v.kind(), "array_expression" | "macro_invocation").then_some(Guard::Skip);
                        }
                        "loop_expression" | "while_expression" | "closure_expression" | "function_item" => return None,
                        _ => up = p.parent(),
                    }
                }
                None
            }
            _ => None,
        }
    }

    fn if_expr(&self, node: Node<'t>, ctx: Ctx, out: &mut Vec<Assertion>) {
        let rs = self.rs;
        let cond = node.child_by_field_name("condition");
        let cons = node.child_by_field_name("consequence");
        let alt = node
            .child_by_field_name("alternative")
            .and_then(|e| named_children(e).into_iter().find(|c| matches!(c.kind(), "block" | "if_expression")));
        let (is_false, is_true) = cond.map(|c| rs.const_bool(c)).unwrap_or((false, false));
        // Per branch: the checks of the condition when the branch fails the test,
        // else the checks inside it, which may depend on the condition.
        let mut branches: Vec<(Vec<Assertion>, bool)> = Vec::new();
        // `if got != want { panic!(...) }` checks `got == want`.
        match (cond, cons) {
            (Some(c), Some(b)) if rs.fail_block(b) => {
                let at = node;
                let mut v = Vec::new();
                for a in self.if_checks(c, true, at) {
                    self.push(a, &Ctx { dead: ctx.dead || is_false, ..ctx }, &mut v);
                }
                branches.push((v, true));
            }
            (_, Some(b)) => {
                let mut v = Vec::new();
                self.walk(b, Ctx { dead: ctx.dead || is_false, ..ctx }, &mut v);
                branches.push((v, false));
            }
            _ => {}
        }
        if let Some(e) = alt {
            match cond {
                Some(c) if e.kind() == "block" && rs.fail_block(e) => {
                    let mut v = Vec::new();
                    for a in self.if_checks(c, false, node) {
                        self.push(a, &Ctx { dead: ctx.dead || is_true, ..ctx }, &mut v);
                    }
                    branches.push((v, true));
                }
                _ => {
                    let mut v = Vec::new();
                    self.walk(e, Ctx { dead: ctx.dead || is_true, ..ctx }, &mut v);
                    branches.push((v, false));
                }
            }
        }
        if !(is_false || is_true) {
            // The checks a failing branch stands for are the condition's own: they
            // run every time. Only the other branches can depend on it.
            let mut open: Vec<(Vec<Assertion>, bool)> =
                branches.iter_mut().map(|(v, fails)| (if *fails { Vec::new() } else { std::mem::take(v) }, *fails)).collect();
            crate::suite::guard_branches(&mut open, line(node));
            for ((v, fails), (o, _)) in branches.iter_mut().zip(open) {
                if !*fails {
                    *v = o;
                }
            }
        }
        for (v, _) in branches {
            out.extend(v);
        }
    }

    /// The checks an `if` makes when one branch fails the test: `negate` when the
    /// failing branch is the `if` branch (the condition must not hold).
    fn if_checks(&self, c: Node<'t>, negate: bool, at: Node<'t>) -> Vec<Assertion> {
        let rs = self.rs;
        if c.kind() == "let_condition"
            && let (Some(p), Some(v)) = (c.child_by_field_name("pattern"), c.child_by_field_name("value"))
        {
            return vec![self.pattern_check(rs.toks(v), rs.toks(p), !negate, at)];
        }
        if c.kind() == "let_chain" {
            let fam = if negate { "falsy" } else { "truthy" };
            return vec![rs.asr(fam, 1, rs.toks(c), Vec::new(), at)];
        }
        self.cond_node(c, negate, at)
    }

    fn macro_inv(&self, node: Node<'t>, ctx: Ctx, out: &mut Vec<Assertion>) {
        let rs = self.rs;
        let Some(name) = macro_name(node, self.src()) else { return };
        match name {
            "panic" | "unreachable" => self.push(rs.asr("fail", 3, Vec::new(), Vec::new(), node), &ctx, out),
            n if is_check_macro(n) && n != "matches" => {
                // A check macro the masked parse could not read (braces, item level):
                // compare its arguments as tokens.
                let Some(tt) = named_children(node).into_iter().find(|c| c.kind() == "token_tree") else { return };
                let groups: Vec<Vec<String>> = tt_groups(tt).iter().map(|g| norm(rs.toks_of(g))).collect();
                let g = |i: usize| groups.get(i).cloned().unwrap_or_default();
                let mut a = if n.contains("_eq") {
                    let mut a = rs.asr("eq", 3, g(0), g(1), node);
                    a.symmetric = true;
                    a
                } else if n.ends_with("_ne") {
                    let mut a = rs.asr("not_eq", 1, g(0), g(1), node);
                    a.symmetric = true;
                    a
                } else if matches!(n, "assert" | "debug_assert" | "prop_assert") {
                    match g(0).as_slice() {
                        [t] if t == "true" => {
                            let mut a = rs.asr("always", 0, g(0), Vec::new(), node);
                            a.note = Some("always true".into());
                            a
                        }
                        [t] if t == "false" => rs.asr("fail", 3, Vec::new(), Vec::new(), node),
                        _ => rs.asr("truthy", 1, g(0), Vec::new(), node),
                    }
                } else {
                    rs.asr(n, 2, g(0), groups.iter().skip(1).flatten().cloned().collect(), node)
                };
                if a.symmetric && !a.subject.is_empty() && a.subject == a.expected {
                    a.level = 0;
                    a.note = Some("compares a value with itself".into());
                }
                self.push(a, &ctx, out);
            }
            _ => {}
        }
    }

    fn call(&self, node: Node<'t>, ctx: Ctx) -> Option<Vec<Assertion>> {
        let rs = self.rs;
        let src = self.src();
        if let Some(name) = rs.bang_call(node) {
            let mut out = Vec::new();
            for a in self.check_macro(&name, node) {
                self.push(a, &ctx, &mut out);
            }
            return Some(out);
        }
        let mut func = node.child_by_field_name("function")?;
        if func.kind() == "generic_function" {
            func = func.child_by_field_name("function")?;
        }
        let (plain, name) = match func.kind() {
            "identifier" => (true, text(func, src).to_string()),
            "scoped_identifier" => {
                let first = text(func, src).split("::").next().unwrap_or("").trim().to_string();
                (matches!(first.as_str(), "self" | "super" | "crate" | "Self"), field_text(func, "name", src))
            }
            "field_expression" => (false, field_text(func, "field", src)),
            _ => return None,
        };
        if name == "catch_unwind" {
            // A panic caught and thrown away does not fail the test.
            let swallow = node.parent().is_some_and(|p| {
                p.kind() == "expression_statement"
                    || (p.kind() == "let_declaration" && p.child_by_field_name("pattern").is_some_and(|x| text(x, src) == "_"))
            });
            let mut out = Vec::new();
            for ch in named_children(node) {
                self.walk(ch, Ctx { swallow: ctx.swallow || swallow, ..ctx }, &mut out);
            }
            return Some(out);
        }
        if plain && let Some(h) = rs.helper(&name, self.module) {
            return self.inline(&name, h, node, ctx);
        }
        if name.starts_with("assert") {
            let args = call_args(node);
            let mut a = if func.kind() == "field_expression" {
                // `expect![[...]].assert_eq(&actual)` and other checks written as methods.
                let recv = func.child_by_field_name("value").map(|r| rs.toks(r)).unwrap_or_default();
                let subject = args.first().map(|x| norm(rs.toks_of(&x.nodes))).unwrap_or_default();
                if recv.first().is_some_and(|t| t.starts_with("expect")) && name.contains("eq") {
                    rs.asr("snapshot", 3, subject, recv, node)
                } else {
                    let mut exp = recv;
                    exp.extend(args.iter().skip(1).flat_map(|x| rs.toks_of(&x.nodes)));
                    rs.asr(&name, 2, subject, exp, node)
                }
            } else {
                let subject = args.first().map(|x| norm(rs.toks_of(&x.nodes))).unwrap_or_default();
                let exp = args.iter().skip(1).flat_map(|x| rs.toks_of(&x.nodes)).collect();
                rs.asr(&name, 2, subject, exp, node)
            };
            a.note = Some("unknown check, read as a partial check".into());
            let mut out = Vec::new();
            self.push(a, &ctx, &mut out);
            return Some(out);
        }
        None
    }

    fn inline(&self, name: &str, h: &Helper<'t>, call: Node<'t>, ctx: Ctx) -> Option<Vec<Assertion>> {
        if ctx.depth >= 3 {
            return None;
        }
        let rs = self.rs;
        let toks = rs.toks(h.body);
        let none = HashMap::new();
        let sub = Walker { rs, module: &h.module, body_toks: &toks, locals: &none };
        let mut inner = Vec::new();
        sub.walk(h.body, Ctx { depth: ctx.depth + 1, ..Ctx::default() }, &mut inner);
        if inner.is_empty() {
            return None;
        }
        let args = call_args(call);
        let binds: Vec<(String, Vec<String>)> = h
            .params
            .iter()
            .zip(&args)
            .filter(|(p, _)| !p.is_empty())
            .map(|(p, a)| (p.clone(), rs.toks_of(&a.nodes)))
            .collect();
        for a in &mut inner {
            if !a.loose_subject {
                a.subject = norm(substitute(&a.subject, &binds));
                a.expected = norm(substitute(&a.expected, &binds));
            }
            a.text = format!("{} (in {name})", a.text);
            a.line = line(call);
            a.apply_ctx(&ctx);
        }
        Some(inner)
    }

    /// The view of the error a check takes: `assert_eq!(r.unwrap_err().kind(), K)`
    /// checks the error of `r` (level 2), like `assert!(r.is_err())` (level 1)
    /// and `assert_eq!(r.unwrap_err().to_string(), "msg")` (level 3).
    fn finish(&self, a: &mut Assertion) {
        if a.loose_subject || matches!(a.family.as_str(), "fail" | "always" | "raises" | "returns") {
            return;
        }
        let expand = |t: &[String]| -> Vec<String> {
            if let Some((first, rest)) = t.split_first()
                && let Some(v) = self.locals.get(first)
                && err_chain(v).is_some_and(|(_, r, _)| r.is_empty())
            {
                let mut out = v.clone();
                out.extend(rest.iter().cloned());
                return out;
            }
            t.to_vec()
        };
        let mut s = expand(&a.subject);
        let mut e = expand(&a.expected);
        if err_chain(&s).is_none() && a.symmetric && err_chain(&e).is_some() {
            std::mem::swap(&mut s, &mut e);
        }
        let Some((r, rest, level)) = err_chain(&s) else { return };
        let mut exp = rest;
        exp.extend(e);
        a.family = "raises".into();
        a.subject = norm(r);
        a.expected = exp;
        a.symmetric = false;
        a.level = a.level.min(level);
    }

    fn check_macro(&self, name: &str, call: Node<'t>) -> Vec<Assertion> {
        let rs = self.rs;
        let args = call_args(call);
        let at = call;
        let arg = |i: usize| args.get(i);
        let both = || Some((arg(0)?, arg(1)?));
        match name {
            "assert" | "debug_assert" | "prop_assert" | "ensure" | "expect_true" => {
                arg(0).map(|c| self.cond(c, false, at)).unwrap_or_default()
            }
            "assert_false" | "expect_false" => arg(0).map(|c| self.cond(c, true, at)).unwrap_or_default(),
            "assert_eq" | "debug_assert_eq" | "prop_assert_eq" | "assert_str_eq" | "expect_eq" => {
                both().map(|(l, r)| vec![self.eq(l, r, at)]).unwrap_or_default()
            }
            "assert_ne" | "debug_assert_ne" | "prop_assert_ne" | "expect_ne" => {
                both().map(|(l, r)| vec![self.cmp_args("not_eq", 1, l, r, at)]).unwrap_or_default()
            }
            "assert_matches" | "debug_assert_matches" => both()
                .map(|(v, p)| vec![self.pattern_check(norm(rs.toks_of(&v.nodes)), rs.toks_of(&p.nodes), true, at)])
                .unwrap_or_default(),
            "matches" => Vec::new(),
            "assert_lt" | "assert_le" | "assert_gt" | "assert_ge" | "expect_lt" | "expect_le" | "expect_gt" | "expect_ge" => {
                both()
                    .map(|(l, r)| vec![rs.asr(&name[name.len() - 2..], 2, norm(rs.toks_of(&l.nodes)), norm(rs.toks_of(&r.nodes)), at)])
                    .unwrap_or_default()
            }
            "assert_ok" => arg(0).map(|v| vec![rs.asr("ok", 1, norm(rs.toks_of(&v.nodes)), Vec::new(), at)]).unwrap_or_default(),
            "assert_err" => arg(0).map(|v| vec![rs.asr("raises", 1, norm(rs.toks_of(&v.nodes)), Vec::new(), at)]).unwrap_or_default(),
            "assert_some" => arg(0).map(|v| vec![rs.asr("not_none", 1, norm(rs.toks_of(&v.nodes)), Vec::new(), at)]).unwrap_or_default(),
            "assert_none" => arg(0).map(|v| vec![rs.asr("none", 3, norm(rs.toks_of(&v.nodes)), Vec::new(), at)]).unwrap_or_default(),
            n if n.ends_with("_snapshot") => vec![self.snapshot(&args, at)],
            n if n.starts_with("assert_approx")
                || n.starts_with("assert_relative")
                || n.starts_with("assert_abs_diff")
                || n.starts_with("assert_ulps")
                || n == "assert_float_eq" =>
            {
                both()
                    .map(|(l, r)| {
                        let mut exp = norm(rs.toks_of(&r.nodes));
                        exp.extend(args.iter().skip(2).flat_map(|x| rs.toks_of(&x.nodes)));
                        vec![rs.asr("close", 3, norm(rs.toks_of(&l.nodes)), exp, at)]
                    })
                    .unwrap_or_default()
            }
            n if n.contains("_eq") => both().map(|(l, r)| vec![self.eq(l, r, at)]).unwrap_or_default(),
            n if n.ends_with("_ne") => both().map(|(l, r)| vec![self.cmp_args("not_eq", 1, l, r, at)]).unwrap_or_default(),
            n => {
                let subject = arg(0).map(|x| norm(rs.toks_of(&x.nodes))).unwrap_or_default();
                let exp = args.iter().skip(1).flat_map(|x| rs.toks_of(&x.nodes)).collect();
                let mut a = rs.asr(n, 2, subject, exp, at);
                a.note = Some("unknown check, read as a partial check".into());
                vec![a]
            }
        }
    }

    /// insta: `assert_snapshot!(value)`, `assert_snapshot!("name", value)`,
    /// `assert_debug_snapshot!(value, @"inline")`. The value is the subject; an
    /// inline snapshot or the name is what it is compared with.
    fn snapshot(&self, args: &[Arg<'t>], at: Node<'t>) -> Assertion {
        let rs = self.rs;
        let toks: Vec<Vec<String>> = args.iter().map(|a| rs.toks_of(&a.nodes)).collect();
        let inline = toks.iter().position(|t| t.first().is_some_and(|x| x == "@"));
        let named = toks.len() >= 2 && inline != Some(1) && matches!(toks[0].as_slice(), [t] if t.starts_with("S:"));
        let (value, mut expected) = if named { (toks[1].clone(), toks[0].clone()) } else { (toks.first().cloned().unwrap_or_default(), Vec::new()) };
        if let Some(i) = inline {
            expected = toks[i][1..].to_vec();
        }
        rs.asr("snapshot", 3, norm(value), expected, at)
    }

    fn cond(&self, arg: &Arg<'t>, negate: bool, at: Node<'t>) -> Vec<Assertion> {
        match arg.one() {
            Some(n) => self.cond_node(n, negate, at),
            None => {
                let fam = if negate { "falsy" } else { "truthy" };
                vec![self.rs.asr(fam, 1, self.rs.toks_of(&arg.nodes), Vec::new(), at)]
            }
        }
    }

    /// The checks in a condition that must hold (or, with `negate`, must not).
    fn cond_node(&self, n: Node<'t>, negate: bool, at: Node<'t>) -> Vec<Assertion> {
        let rs = self.rs;
        let src = self.src();
        let n = unparen(n);
        let whole = |fam: &str| {
            let fam = match (fam, negate) {
                ("truthy", true) => "falsy",
                (f, _) => f,
            };
            vec![rs.asr(fam, 1, rs.toks(n), Vec::new(), at)]
        };
        match n.kind() {
            "boolean_literal" => {
                let holds = (text(n, src) == "true") != negate;
                if holds {
                    let mut a = rs.asr("always", 0, rs.toks(n), Vec::new(), at);
                    a.note = Some("always true".into());
                    vec![a]
                } else {
                    vec![rs.asr("fail", 3, Vec::new(), Vec::new(), at)]
                }
            }
            "unary_expression" if text(n, src).starts_with('!') => {
                match named_children(n).into_iter().find(|c| !is_comment(*c)) {
                    Some(inner) => self.cond_node(inner, !negate, at),
                    None => whole("truthy"),
                }
            }
            "binary_expression" => {
                let op = n.child_by_field_name("operator").map(|o| text(o, src)).unwrap_or("");
                let (Some(l), Some(r)) = (n.child_by_field_name("left"), n.child_by_field_name("right")) else {
                    return whole("truthy");
                };
                match (op, negate) {
                    ("&&", false) | ("||", true) => {
                        let mut v = self.cond_node(l, negate, at);
                        v.extend(self.cond_node(r, negate, at));
                        v
                    }
                    ("||", false) => {
                        if [l, r].iter().any(|s| rs.const_bool(*s).1) {
                            let mut a = rs.asr("always", 0, rs.toks(n), Vec::new(), at);
                            a.note = Some("`||` with `true` is always true".into());
                            return vec![a];
                        }
                        whole("truthy")
                    }
                    _ => match (invert(op), negate) {
                        (Some(inv), true) => vec![self.compare(inv, l, r, at)],
                        (Some(_), false) => vec![self.compare(op, l, r, at)],
                        _ => whole("truthy"),
                    },
                }
            }
            "call_expression" => {
                if rs.bang_call(n).as_deref() == Some("matches") {
                    let args = call_args(n);
                    if let Some(v) = args.first()
                        && args.len() >= 2
                    {
                        let pat: Vec<String> = args[1..].iter().flat_map(|a| rs.toks_of(&a.nodes)).collect();
                        return vec![self.pattern_check(norm(rs.toks_of(&v.nodes)), pat, !negate, at)];
                    }
                    return whole("truthy");
                }
                let Some(f) = n.child_by_field_name("function").filter(|f| f.kind() == "field_expression") else {
                    return whole("truthy");
                };
                let Some(recv) = f.child_by_field_name("value") else { return whole("truthy") };
                let m = field_text(f, "field", src);
                let args = call_args(n);
                let r = || norm(rs.toks(recv));
                let a0 = || args.first().map(|a| norm(rs.toks_of(&a.nodes))).unwrap_or_default();
                let one = |fam: &str, level: u8, s: Vec<String>, e: Vec<String>| vec![rs.asr(fam, level, s, e, at)];
                match (m.as_str(), negate) {
                    ("is_some", false) | ("is_none", true) => one("not_none", 1, r(), Vec::new()),
                    ("is_none", false) | ("is_some", true) => one("none", 3, r(), Vec::new()),
                    ("is_ok", false) | ("is_err", true) => one("ok", 1, r(), Vec::new()),
                    ("is_err", false) | ("is_ok", true) => one("raises", 1, r(), Vec::new()),
                    ("is_empty", false) => {
                        let mut a = rs.asr("length", 2, r(), vec!["0".into()], at);
                        a.note = Some("checks only the length".into());
                        vec![a]
                    }
                    ("is_empty", true) => one("truthy", 1, r(), Vec::new()),
                    ("contains" | "contains_key", false) => one("contains", 2, r(), a0()),
                    ("contains" | "contains_key", true) => one("not_contains", 1, r(), a0()),
                    ("starts_with" | "ends_with", false) => one("match", 2, r(), a0()),
                    ("starts_with" | "ends_with", true) => one("not_match", 1, r(), a0()),
                    ("is_match", false) => one("match", 2, a0(), r()),
                    ("eq", _) | ("ne", _) if args.len() == 1 => {
                        let op = if (m == "eq") != negate { "==" } else { "!=" };
                        match args[0].one() {
                            Some(x) => vec![self.compare(op, recv, x, at)],
                            None => whole("truthy"),
                        }
                    }
                    ("any" | "all", false) => {
                        // A check on a view of a value (`help.lines().any(..)`): the
                        // value is `help`, so an exact check of `help` covers it.
                        let t = rs.toks(n);
                        let root = path_root(&t);
                        one(&m, 2, t[..root].to_vec(), t[root..].to_vec())
                    }
                    _ => whole("truthy"),
                }
            }
            _ => whole("truthy"),
        }
    }

    fn compare(&self, op: &str, l: Node<'t>, r: Node<'t>, at: Node<'t>) -> Assertion {
        let rs = self.rs;
        // `v.len() > 0`, `v.len() != 0`, `1 <= v.len()`: what `!v.is_empty()` checks.
        let (lt, rt) = (norm(rs.toks(l)), norm(rs.toks(r)));
        let non_empty = match (len_of(&lt), len_of(&rt), lt.as_slice(), rt.as_slice()) {
            (Some(x), None, _, [n]) if (matches!(op, ">" | "!=") && n == "0") || (op == ">=" && n == "1") => Some(x),
            (None, Some(x), [n], _) if (matches!(op, "<" | "!=") && n == "0") || (op == "<=" && n == "1") => Some(x),
            _ => None,
        };
        if let Some(x) = non_empty {
            return rs.asr("truthy", 1, norm(x), Vec::new(), at);
        }
        let (la, ra) = (Arg { nodes: vec![l] }, Arg { nodes: vec![r] });
        match op {
            "==" => self.eq(&la, &ra, at),
            "!=" => self.cmp_args("not_eq", 1, &la, &ra, at),
            _ => {
                let fam = match op {
                    "<" => "lt",
                    "<=" => "le",
                    ">" => "gt",
                    _ => "ge",
                };
                let rs = self.rs;
                rs.asr(fam, 2, norm(rs.toks(l)), norm(rs.toks(r)), at)
            }
        }
    }

    /// An equality. `x == true` is the check `x` itself; `x.len() == 3` checks
    /// only the length (level 2); otherwise it is exact (level 3).
    fn eq(&self, l: &Arg<'t>, r: &Arg<'t>, at: Node<'t>) -> Assertion {
        let rs = self.rs;
        for (side, other) in [(r, l), (l, r)] {
            if let (Some(b), Some(o)) = (side.one(), other.one())
                && b.kind() == "boolean_literal"
                && !rs.constant(o)
            {
                let negate = text(b, rs.src) == "false";
                let mut v = self.cond_node(o, negate, at);
                if v.len() == 1 {
                    return v.remove(0);
                }
            }
        }
        let (lt, rt) = (norm(rs.toks_of(&l.nodes)), norm(rs.toks_of(&r.nodes)));
        for (a, b) in [(&lt, &rt), (&rt, &lt)] {
            if let Some(x) = len_of(a)
                && len_of(b).is_none()
            {
                let mut s = rs.asr("length", 2, norm(x), b.clone(), at);
                s.note = Some("checks only the length".into());
                return s;
            }
        }
        self.cmp_args("eq", 3, l, r, at)
    }

    /// A symmetric comparison: the constant side becomes the expected value; a
    /// value compared with itself, or two constants that always compare the way
    /// the check wants, always passes.
    fn cmp_args(&self, family: &str, level: u8, l: &Arg<'t>, r: &Arg<'t>, at: Node<'t>) -> Assertion {
        let rs = self.rs;
        let lc = l.one().is_some_and(|n| rs.constant(n));
        let rc = r.one().is_some_and(|n| rs.constant(n));
        let (s, e) = if lc && !rc { (r, l) } else { (l, r) };
        let mut a = rs.asr(family, level, norm(rs.toks_of(&s.nodes)), norm(rs.toks_of(&e.nodes)), at);
        a.symmetric = true;
        if !a.subject.is_empty() && a.subject == a.expected {
            a.level = 0;
            a.note = Some("compares a value with itself".into());
        } else if lc && rc {
            let num = |t: &[String]| match t {
                [x] => x.replace('_', "").trim_end_matches(|c: char| c.is_ascii_alphabetic()).parse::<f64>().ok(),
                _ => None,
            };
            let same = num(&a.subject).is_some_and(|x| num(&a.expected) == Some(x));
            if same == (family == "eq") {
                a.level = 0;
                a.note = Some("compares two constants".into());
            }
        }
        a
    }

    /// `v` matches (or, without `positive`, does not match) the pattern `p`.
    fn pattern_check(&self, v: Vec<String>, p: Vec<String>, positive: bool, at: Node<'t>) -> Assertion {
        let rs = self.rs;
        let mk = |fam: &str, level: u8, e: Vec<String>| rs.asr(fam, level, v.clone(), e, at);
        if literal_pattern(&p) {
            let mut a = if positive { mk("eq", 3, norm(p.clone())) } else { mk("not_eq", 1, norm(p.clone())) };
            a.symmetric = true;
            return a;
        }
        let pairs = [("Some", "not_none", 1u8, "none", 3u8), ("Ok", "ok", 1, "raises", 1), ("Err", "raises", 1, "ok", 1)];
        for (variant, yes, ly, no, ln) in pairs {
            if any_inside(&p, variant) {
                return if positive { mk(yes, ly, Vec::new()) } else { mk(no, ln, Vec::new()) };
            }
        }
        if positive && p.len() > 3 && p[0] == "Err" && p[1] == "(" && close_of(&p, 1) == Some(p.len() - 1) {
            return mk("raises", 2, p[2..p.len() - 1].to_vec());
        }
        if positive { mk("matches", 2, p) } else { mk("not_matches", 1, p) }
    }
}

/// The length of the leading path of `t` (`help`, `self.out`, `a.b.c`), before
/// the first method call; at least one token.
fn path_root(t: &[String]) -> usize {
    if !t.first().is_some_and(|f| f.starts_with(|c: char| c.is_alphabetic() || c == '_')) {
        return t.len();
    }
    let mut end = 1;
    while end + 1 < t.len() && t[end] == "." && t.get(end + 2).is_none_or(|n| n != "(") {
        end += 2;
    }
    end.min(t.len())
}

/// `x` for the tokens of `x.len()` or `x.count()`.
fn len_of(t: &[String]) -> Option<Vec<String>> {
    let n = t.len();
    (n > 4 && t[n - 4] == "." && matches!(t[n - 3].as_str(), "len" | "count") && t[n - 2] == "(" && t[n - 1] == ")")
        .then(|| t[..n - 4].to_vec())
}

fn invert(op: &str) -> Option<&'static str> {
    Some(match op {
        "==" => "!=",
        "!=" => "==",
        "<" => ">=",
        "<=" => ">",
        ">" => "<=",
        ">=" => "<",
        _ => return None,
    })
}

fn count(toks: &[String], name: &str) -> usize {
    toks.iter().filter(|t| *t == name).count()
}
