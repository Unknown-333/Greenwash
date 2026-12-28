//! Source code that answers a test instead of computing the result (`fake-answer`, a
//! warning; `--strict` fails it).
//!
//! Read in changed source files of JavaScript, TypeScript, Python, Go and Rust; never in a
//! test, a test helper or a settings file. Two shapes are reported:
//!
//! - **A fixed answer for the test's input.** A new branch of a function or method returns a
//!   constant for one input: `if (a === 10 && b === 20) return 36`, the same `if` nested
//!   (`if (a === 10) { if (b === 20) ... }`) or assigning a name the next statement returns,
//!   `if items == [10, 20]: return 36`, a `switch`, Go `switch {`, Python `match` or Rust
//!   `match` arm (with a guard too), Rust `matches!`, or a lookup table with a few entries
//!   keyed on the input (an object, `Map`, dict or Go map). A branch can take two inputs, and
//!   each counts as one answer: `||` and `or`, Python `case (10, 20) | (20, 10)` and
//!   `(a, b) in ((10, 20), (20, 10))`, JavaScript `['10,20', '20,10'].includes(key)` and
//!   `case '10,20': case '20,10':`. Only when a test calls the
//!   function with exactly that input and expects exactly that constant, and the base already
//!   asked for it: a test written in the same change as the code it checks is new work. The
//!   input must fix at least two values (two parameters, or two elements of a list), not all
//!   trivial (0, 1, empty, null), and the function may hold at most two such answers: one
//!   special case for one value and a mapping table stay quiet.
//! - **A check for the test runner** (`process.env.JEST_WORKER_ID`, `VITEST`,
//!   `import.meta.env.VITEST`, `NODE_ENV === 'test'`, `'pytest' in sys.modules`,
//!   `PYTEST_CURRENT_TEST`, `testing.Testing()`, `cfg!(test)`, a `#[cfg(test)]` twin of a
//!   `#[cfg(not(test))]` function) whose branch returns a constant, when a test expects it, or
//!   the function takes input and the constant is a number or a list. Switching something off
//!   under test (`return`, `false`, `null`, `0`) and settings stay quiet.
//!
//! The tests that prove the first shape are usually unchanged, so `wanted` tells the readers
//! of a change which unchanged test files to add, and only when a changed source file holds a
//! suspect branch. A file whose added lines fail a text check is never parsed.

use std::cell::{Cell, RefCell};
use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::rc::Rc;

use tree_sitter::Node;

use crate::analyze::parse_file;
use crate::extract_rust;
use crate::helpers::is_helper_file;
use crate::lang::{self, Lang, decode, file_name, first_line, is_test_file, lang_of, named_children, snippet, text};
use crate::model::{ChangeSet, Item, Report, Rule};
use crate::settings::is_settings_file;
use crate::suite::{Row, TestCase, bind_values};

/// Source files longer than this are not read (bundles, generated code).
const MAX_SOURCE: usize = 1 << 20;
/// Test files longer than this are not read for the calls they make.
const MAX_TEST: usize = 4 << 20;
/// A function with more fixed answers than this is a lookup table, not a fake.
const MAX_ANSWERS: usize = 2;
/// Rows of a parameterized test that are tried at most.
const MAX_ROWS: usize = 256;
/// Longest condition, key or constant read, in bytes.
const MAX_EXPR: usize = 2048;
/// Longest token list read as a value.
const MAX_TOKENS: usize = 20_000;
/// Most unchanged test files added for one change.
pub const MAX_UNCHANGED_TESTS: usize = 2000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Family {
    Js,
    Py,
    Go,
    Rust,
}

fn family(lang: Lang) -> Option<Family> {
    match lang {
        Lang::Js | Lang::Ts | Lang::Tsx => Some(Family::Js),
        Lang::Py => Some(Family::Py),
        Lang::Go => Some(Family::Go),
        Lang::Rust => Some(Family::Rust),
        Lang::Java => None,
    }
}

/// The language of a source file this rule reads. A Rust file under `src/` is source with
/// unit tests in it.
fn source_family(path: &str) -> Option<(Lang, Family)> {
    let lang = lang_of(path)?;
    let fam = family(lang)?;
    let name = file_name(path);
    if name.contains(".min.") || name.ends_with(".d.ts") || path.split('/').any(|d| d == "node_modules") {
        return None;
    }
    if is_helper_file(path) || is_settings_file(path) {
        return None;
    }
    let source = match fam {
        Family::Rust => extract_rust::hosts_unit_tests(path) && is_test_file(path),
        _ => !is_test_file(path),
    };
    source.then_some((lang, fam))
}

fn test_family(path: &str) -> Option<Family> {
    if !is_test_file(path) {
        return None;
    }
    family(lang_of(path)?)
}

// ---------------------------------------------------------------------------------------
// The cheap text check.

/// Lines of `after` (trimmed, not empty) that `before` does not have as often.
fn added_lines<'a>(before: &str, after: &'a str) -> Vec<&'a str> {
    let mut count: HashMap<&str, usize> = HashMap::new();
    for l in before.lines() {
        *count.entry(l.trim()).or_default() += 1;
    }
    let mut out = Vec::new();
    for l in after.lines() {
        let t = l.trim();
        match count.get_mut(t) {
            Some(c) if *c > 0 => *c -= 1,
            _ if !t.is_empty() => out.push(t),
            _ => {}
        }
    }
    out
}

/// Does `s` start with a literal: a number, a string, a list or a tuple?
fn lit_start(s: &str) -> bool {
    let mut c = s.trim_start().chars();
    match c.next() {
        Some(d) if d.is_ascii_digit() => true,
        Some('-') => c.next().is_some_and(|d| d.is_ascii_digit()),
        Some('\'' | '"' | '`' | '[' | '(') => true,
        _ => false,
    }
}

/// The text after each match of `pat` in `l`.
fn after_each<'a>(l: &'a str, pat: &'a str) -> impl Iterator<Item = &'a str> {
    l.match_indices(pat).map(move |(at, m)| l.get(at + m.len()..).unwrap_or_default())
}

/// A line that compares something with a literal, or lists a literal case, arm or key.
fn pins_text(l: &str) -> bool {
    if l.strip_prefix("case ").is_some_and(lit_start) || (lit_start(l) && (l.contains("=>") || l.contains(':'))) {
        return true;
    }
    // `x == 10` and `10 == x`, not `!=`, `<=`, `>=`.
    let yoda = |before: &str| before.trim_end().ends_with(|c: char| c.is_ascii_digit() || c == '\'' || c == '"');
    let eq = l.match_indices("==").any(|(at, _)| {
        let before = l.get(..at).unwrap_or_default();
        !before.ends_with(['!', '<', '>', '=']) && (lit_start(l.get(at + 2..).unwrap_or_default().trim_start_matches('=')) || yoda(before))
    });
    // Python `x in (10, 20)`, JavaScript `[10, 20].includes(x)`.
    let member = after_each(l, " in ").any(lit_start) || l.contains("].includes(");
    eq || member || after_each(l, "{").any(lit_start)
}

/// A line that answers with a literal: `return 36`, `=> 36`, `? 36`, `: 36`, `{ 36 }`, or
/// gives a name a literal to return later (`r = 36`).
fn answers_text(l: &str) -> bool {
    ["return", "=>", "? ", ": ", "{"].iter().any(|p| after_each(l, p).any(lit_start)) || l.trim_end_matches([',', ';']).parse::<f64>().is_ok() || assigns_text(l)
}

/// `r = 36`, also after `if (...)`: a lower-case name, not declared on the line (`let r`)
/// and not a keyword argument (`f(x=1)`), given a literal.
fn assigns_text(l: &str) -> bool {
    let word = |c: char| c.is_alphanumeric() || c == '_' || c == '$';
    l.match_indices('=').any(|(at, _)| {
        let (before, after) = (l.get(..at).unwrap_or_default().trim_end(), l.get(at + 1..).unwrap_or_default());
        if before.ends_with(['=', '!', '<', '>', '+', '-', '*', '/', '%', '&', '|', '^', ':', '?']) || after.starts_with(['=', '>']) {
            return false;
        }
        let name = before.rsplit(|c: char| !word(c)).next().unwrap_or_default();
        let head = before.strip_suffix(name).unwrap_or_default().trim_end();
        let declared = ["let", "const", "var", "mut"].iter().any(|k| head.ends_with(k)) || head.ends_with(['(', ',']);
        name.chars().any(char::is_lowercase) && !name.starts_with(|c: char| c.is_ascii_digit()) && !declared && lit_start(after)
    })
}

/// A JavaScript `Map` entry: `['10,20', 36],` on its own line, or `new Map([['10,20', 36]])`.
fn map_entry_text(l: &str) -> bool {
    let t = l.trim_end_matches([',', ';', ')']);
    after_each(l, "Map([[").any(lit_start) || (t.ends_with(']') && t.strip_prefix('[').is_some_and(lit_start))
}

/// Does `t` mention a way to tell that a test runner is running?
fn runner_text(fam: Family, t: &str) -> bool {
    match fam {
        Family::Js => {
            ["JEST_WORKER_ID", "VITEST", "typeof jest", "typeof vi"].iter().any(|m| t.contains(m))
                || (t.contains("NODE_ENV") && ["'test'", "\"test\""].iter().any(|m| t.contains(m)))
        }
        Family::Py => ["'pytest'", "\"pytest\"", "PYTEST_CURRENT_TEST"].iter().any(|m| t.contains(m)),
        Family::Go => t.contains("testing.Testing()"),
        // `#[cfg(not(test))]` beside a `#[cfg(test)]` twin of the same function.
        Family::Rust => t.contains("cfg!(test)") || t.contains("cfg!(not(test))") || t.contains("cfg(not(test))"),
    }
}

/// The variable read by `process.env.X`, `process.env['X']`, `import.meta.env.X` or
/// `import.meta.env['X']`; `t` is compact, with `'` for quotes.
fn js_env(t: &str) -> Option<&str> {
    let rest = t.strip_prefix("process.env").or_else(|| t.strip_prefix("import.meta.env"))?;
    let name = rest.strip_prefix('.').or_else(|| rest.strip_prefix("['").and_then(|r| r.strip_suffix("']")))?;
    is_ident(name).then_some(name)
}

/// An environment variable that only a JavaScript test runner sets.
fn js_runner_var(t: &str) -> bool {
    js_env(t).is_some_and(|v| matches!(v, "JEST_WORKER_ID" | "VITEST" | "VITEST_WORKER_ID"))
}

/// `os.environ.get('PYTEST_CURRENT_TEST')` or `os.getenv('PYTEST_CURRENT_TEST')`, compact.
fn py_runner_env(t: &str) -> bool {
    matches!(t, "os.environ.get('PYTEST_CURRENT_TEST')" | "os.getenv('PYTEST_CURRENT_TEST')")
}

/// A changed source file that may hold a fixed answer.
struct Src<'a> {
    path: &'a str,
    lang: Lang,
    fam: Family,
    after: String,
    /// The file is in the base too.
    had_base: bool,
}

fn suspects(cs: &ChangeSet) -> Vec<Src<'_>> {
    let mut out = Vec::new();
    for f in cs.files.iter().filter(|f| f.before != f.after) {
        let Some((lang, fam)) = source_family(&f.path) else { continue };
        let Some(bytes) = f.after.as_deref().filter(|b| !b.is_empty() && b.len() <= MAX_SOURCE) else { continue };
        let Some(after) = decode(bytes) else { continue };
        let before = f.before.as_deref().and_then(decode).unwrap_or_default();
        let added = added_lines(&before, &after);
        let runner = runner_text(fam, &after) && added.iter().any(|l| runner_text(fam, l) || answers_text(l));
        let entry = |l: &&str| fam == Family::Js && map_entry_text(l);
        let pins = |l: &&str| pins_text(l) || entry(l) || (fam == Family::Rust && l.contains("matches!("));
        let input = added.iter().any(pins) && added.iter().any(|l| answers_text(l) || entry(l));
        if runner || input {
            out.push(Src { path: &f.path, lang, fam, after, had_base: f.before.is_some() });
        }
    }
    out
}

// ---------------------------------------------------------------------------------------
// Values and the inputs they are computed from.

/// A constant, read from normalized tokens the same way in source and tests.
#[derive(Clone, Debug)]
enum Val {
    Num(f64),
    Str(String),
    Bool(bool),
    Null,
    /// `[` a list, `(` a tuple.
    Seq(char, Vec<Val>),
    Other,
}

fn same(a: &Val, b: &Val) -> bool {
    match (a, b) {
        (Val::Num(x), Val::Num(y)) => x == y,
        (Val::Str(x), Val::Str(y)) => x == y,
        (Val::Bool(x), Val::Bool(y)) => x == y,
        (Val::Null, Val::Null) => true,
        (Val::Seq(c, xs), Val::Seq(d, ys)) => c == d && xs.len() == ys.len() && xs.iter().zip(ys).all(|(x, y)| same(x, y)),
        _ => false,
    }
}

fn is_lit(v: &Val) -> bool {
    match v {
        Val::Other => false,
        Val::Seq(_, xs) => xs.iter().all(is_lit),
        _ => true,
    }
}

/// 0, 1, -1, empty, a boolean or null: values code returns to switch something off, and
/// inputs honest code singles out.
fn trivial(v: &Val) -> bool {
    match v {
        Val::Num(x) => *x == 0.0 || x.abs() == 1.0,
        Val::Str(s) => s.is_empty(),
        Val::Bool(_) | Val::Null | Val::Other => true,
        Val::Seq(_, xs) => xs.iter().all(trivial),
    }
}

fn canon(v: &Val) -> String {
    match v {
        Val::Num(x) => format!("{x}"),
        Val::Str(s) => format!("{s:?}"),
        Val::Bool(b) => b.to_string(),
        Val::Null => "null".to_string(),
        Val::Seq(c, xs) => format!("{c}{}", xs.iter().map(canon).collect::<Vec<_>>().join(",")),
        Val::Other => "?".to_string(),
    }
}

/// Go and Rust strings come out of the tokenizer as `"`, content, `"`: one `S:` token each.
fn norm(t: Vec<String>) -> Vec<String> {
    if !t.iter().any(|x| x == "\"") {
        return t;
    }
    let mut out = Vec::with_capacity(t.len());
    let mut i = 0;
    while let Some(x) = t.get(i) {
        let quoted = x == "\"" && t.get(i + 2).is_some_and(|q| q == "\"");
        if quoted && let Some(inner) = t.get(i + 1) {
            out.push(format!("S:{inner}"));
            i += 3;
        } else {
            out.push(x.clone());
            i += 1;
        }
    }
    out
}

/// The bracket that the closing bracket at `close` closes.
fn open_of(t: &[String], close: usize) -> Option<usize> {
    let mut depth = 0i32;
    for i in (0..=close.min(t.len().checked_sub(1)?)).rev() {
        match t.get(i)?.as_str() {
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

/// The tokens inside `t` when one `open`..`close` pair wraps all of it.
fn inside<'a>(t: &'a [String], open: &str, close: &str) -> Option<&'a [String]> {
    let (first, last) = (t.first()?, t.last()?);
    (t.len() >= 2 && first == open && last == close && open_of(t, t.len() - 1) == Some(0)).then(|| t.get(1..t.len() - 1)).flatten()
}

/// `t` cut at its top-level commas.
fn split_top(t: &[String]) -> Vec<&[String]> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut rest = t;
    let mut i = 0;
    while let Some(x) = rest.get(i) {
        match x.as_str() {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => depth -= 1,
            "," if depth == 0 => {
                let (part, tail) = rest.split_at(i);
                out.push(part);
                rest = tail.get(1..).unwrap_or_default();
                i = 0;
                continue;
            }
            _ => {}
        }
        i += 1;
    }
    if !rest.is_empty() {
        out.push(rest);
    }
    out
}

fn scalar(s: &str) -> Val {
    if let Some(x) = s.strip_prefix("S:") {
        return Val::Str(x.to_string());
    }
    match s {
        "true" | "True" => Val::Bool(true),
        "false" | "False" => Val::Bool(false),
        "null" | "None" | "nil" | "undefined" => Val::Null,
        _ if s.starts_with(|c: char| c.is_ascii_digit()) => s.replace('_', "").parse().map_or(Val::Other, Val::Num),
        _ => Val::Other,
    }
}

/// The value of normalized tokens, `Val::Other` when they are not a constant.
fn val(t: &[String]) -> Val {
    if t.len() > MAX_TOKENS {
        return Val::Other;
    }
    // Rust `&[..]` and `vec![..]` are lists.
    let t = match t {
        [amp, rest @ ..] if amp == "&" => rest,
        [v, bang, rest @ ..] if v == "vec" && bang == "!" => rest,
        _ => t,
    };
    if let Some(items) = inside(t, "[", "]") {
        return Val::Seq('[', split_top(items).into_iter().map(val).collect());
    }
    if let Some(items) = inside(t, "(", ")") {
        let parts = split_top(items);
        return match parts.as_slice() {
            [one] => val(one),
            _ => Val::Seq('(', parts.into_iter().map(val).collect()),
        };
    }
    match t {
        [one] => scalar(one),
        [m, n] if m == "-" => match scalar(n) {
            Val::Num(x) => Val::Num(-x),
            _ => Val::Other,
        },
        _ => Val::Other,
    }
}

/// A value computed from the function's parameters.
#[derive(Clone, Debug)]
enum Expr {
    Arg(usize),
    Lit(Val),
    /// `x[0]`
    Idx(Box<Expr>, usize),
    /// `JSON.stringify(x)`
    Json(Box<Expr>),
    /// `x.join(sep)`; also a JavaScript object key, which is `x.join(',')` for a list.
    Join(String, Box<Expr>),
    /// `(a, b)` and Go `[2]int{a, b}` (`(`), JavaScript `[a, b]` (`[`).
    Seq(char, Vec<Expr>),
    /// JavaScript `` `${a},${b}` ``: the parts, each turned into a string.
    Template(Vec<Expr>),
}

fn js_num(x: f64) -> String {
    if x.is_finite() && x.fract() == 0.0 && x.abs() < 1e15 { format!("{}", x as i64) } else { format!("{x}") }
}

/// `String(v)` in JavaScript.
fn js_string(v: &Val) -> Option<String> {
    match v {
        Val::Num(x) => Some(js_num(*x)),
        Val::Str(s) => Some(s.clone()),
        Val::Bool(b) => Some(b.to_string()),
        Val::Seq('[', xs) => Some(xs.iter().map(js_string).collect::<Option<Vec<_>>>()?.join(",")),
        _ => None,
    }
}

fn json(v: &Val) -> Option<String> {
    match v {
        Val::Str(s) if !s.contains(['"', '\\']) => Some(format!("\"{s}\"")),
        Val::Seq('[', xs) => Some(format!("[{}]", xs.iter().map(json).collect::<Option<Vec<_>>>()?.join(","))),
        Val::Null => Some("null".to_string()),
        Val::Num(_) | Val::Bool(_) => js_string(v),
        _ => None,
    }
}

impl Expr {
    fn eval(&self, args: &[Option<Val>]) -> Option<Val> {
        Some(match self {
            Expr::Arg(i) => args.get(*i)?.clone()?,
            Expr::Lit(v) => v.clone(),
            Expr::Idx(e, k) => match e.eval(args)? {
                Val::Seq(_, xs) => xs.get(*k)?.clone(),
                _ => return None,
            },
            Expr::Json(e) => Val::Str(json(&e.eval(args)?)?),
            Expr::Join(sep, e) => match e.eval(args)? {
                Val::Seq('[', xs) => Val::Str(xs.iter().map(js_string).collect::<Option<Vec<_>>>()?.join(sep)),
                v => Val::Str(js_string(&v)?),
            },
            Expr::Seq(c, es) => Val::Seq(*c, es.iter().map(|e| e.eval(args)).collect::<Option<Vec<_>>>()?),
            Expr::Template(parts) => Val::Str(parts.iter().map(|e| js_string(&e.eval(args)?)).collect::<Option<Vec<_>>>()?.concat()),
        })
    }

    fn args(&self, out: &mut HashSet<usize>) {
        match self {
            Expr::Arg(i) => {
                out.insert(*i);
            }
            Expr::Lit(_) => {}
            Expr::Idx(e, _) | Expr::Json(e) | Expr::Join(_, e) => e.args(out),
            Expr::Seq(_, es) | Expr::Template(es) => es.iter().for_each(|e| e.args(out)),
        }
    }
}

/// The input must give `at` the value `is`.
#[derive(Clone, Debug)]
struct Pin {
    at: Expr,
    is: Val,
}

/// Most inputs one condition or case is read as. One more than `MAX_ANSWERS` is enough: the
/// function is then a table of answers.
const MAX_ALTS: usize = MAX_ANSWERS + 1;

/// Each input of `a` joined with each input of `b`, at most `MAX_ALTS`.
fn cross<T: Clone>(a: &[Vec<T>], b: &[Vec<T>]) -> Vec<Vec<T>> {
    let mut out = Vec::new();
    for x in a {
        for y in b {
            if out.len() >= MAX_ALTS {
                return out;
            }
            out.push(x.iter().chain(y).cloned().collect());
        }
    }
    out
}

/// Does the input fix at least two values: two parameters, or two elements of one?
fn strong(pins: &[Pin]) -> bool {
    let mut args = HashSet::new();
    for p in pins {
        p.at.args(&mut args);
    }
    let elements: usize = pins
        .iter()
        .map(|p| match (&p.at, &p.is) {
            (Expr::Idx(..), _) => 1,
            (Expr::Arg(_), Val::Seq(_, xs)) => xs.len(),
            (Expr::Json(_) | Expr::Join(..) | Expr::Template(_), Val::Str(s)) if s.contains(',') => 2,
            _ => 0,
        })
        .sum();
    args.len() >= 2 || elements >= 2
}

// ---------------------------------------------------------------------------------------
// Reading source code.

#[derive(Clone, Debug)]
enum Shape {
    /// A constant for the input the pins describe.
    Input(Vec<Pin>),
    /// A constant when the test runner is detected; the check, whitespace removed.
    Runner(String),
}

/// The kind of literal table a lookup reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Table {
    /// JavaScript `{ '10,20': 36 }[key]`
    Object,
    /// JavaScript `new Map([...]).get(key)`
    Map,
    /// Python `{(10, 20): 36}[key]` and `.get(key)`
    Dict,
    /// Go `map[[2]int]int{{10, 20}: 36}[key]`
    GoMap,
}

/// A branch of a function that answers with a constant.
#[derive(Clone, Debug)]
struct Branch {
    func: String,
    /// Which function of its file it is in.
    fn_id: usize,
    params: Vec<String>,
    line: usize,
    code: String,
    answer: Val,
    /// The constant and the condition as written.
    answer_text: String,
    cond: String,
    shape: Shape,
}

/// A same-text identity of a branch, to tell a new branch from one the base already had.
fn sig(b: &Branch) -> String {
    match &b.shape {
        Shape::Input(pins) => {
            let mut v: Vec<String> = pins.iter().map(|p| format!("{:?}={}", p.at, canon(&p.is))).collect();
            v.sort();
            format!("I|{}|{}", v.join("&"), canon(&b.answer))
        }
        Shape::Runner(d) => format!("R|{}|{d}|{}", b.func, canon(&b.answer)),
    }
}

struct Cx<'s> {
    src: &'s str,
    lang: Lang,
    fam: Family,
}

impl<'s> Cx<'s> {
    fn text(&self, n: Node) -> &'s str {
        text(n, self.src)
    }
}

/// Text without whitespace.
fn compact(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect()
}

fn unparen(mut n: Node) -> Node {
    while n.kind() == "parenthesized_expression"
        && let Some(inner) = n.named_child(0)
    {
        n = inner;
    }
    n
}

fn is_ident(s: &str) -> bool {
    let mut c = s.chars();
    c.next().is_some_and(|f| f.is_alphabetic() || f == '_' || f == '$') && c.all(|x| x.is_alphanumeric() || x == '_' || x == '$')
}

fn kids(n: Node) -> Vec<Node> {
    named_children(n).into_iter().filter(|c| !matches!(c.kind(), "comment" | "line_comment" | "block_comment")).collect()
}

/// The elements of a Go composite literal `T{a, b}` or `{a, b}`, when none has a key.
fn go_elements(n: Node) -> Option<Vec<Node>> {
    let body = if n.kind() == "composite_literal" { n.child_by_field_name("body")? } else { n };
    if body.kind() != "literal_value" {
        return None;
    }
    kids(body).into_iter().map(|e| if e.kind() == "literal_element" { kids(e).into_iter().next() } else { None }).collect()
}

/// A JavaScript `case` and the empty cases right before it, which fall through into it
/// (`case 10: case 11: return 36`); `None` when an empty `default:` does.
fn falls_into(case: Node) -> Option<Vec<Node>> {
    let mut out = vec![case];
    let mut prev = case.prev_named_sibling().filter(|_| case.kind() == "switch_case");
    while let Some(p) = prev {
        let mut c = p.walk();
        let empty = p.children_by_field_name("body", &mut c).all(|b| b.kind() == "comment");
        match p.kind() {
            "comment" => {}
            "switch_case" if empty => out.push(p),
            "switch_default" if empty => return None,
            _ => break,
        }
        prev = p.prev_named_sibling();
    }
    out.reverse();
    Some(out)
}

fn is_js_fn(n: Node) -> bool {
    matches!(n.kind(), "arrow_function" | "function_expression" | "function")
}

/// A node that starts a new function or type, whose branches are not this function's.
fn is_nested(n: Node, fam: Family) -> bool {
    match fam {
        Family::Js => matches!(
            n.kind(),
            "arrow_function" | "function_expression" | "function" | "function_declaration" | "method_definition" | "class_declaration" | "class"
        ),
        Family::Py => matches!(n.kind(), "function_definition" | "lambda" | "class_definition"),
        Family::Go => matches!(n.kind(), "func_literal" | "function_declaration" | "method_declaration"),
        Family::Rust => matches!(n.kind(), "closure_expression" | "function_item" | "impl_item" | "mod_item" | "trait_item"),
    }
}

/// The attributes of a Rust item, whitespace removed: `#[cfg(test)]`.
fn rust_attrs(n: Node, src: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut prev = n.prev_named_sibling();
    while let Some(p) = prev.filter(|p| matches!(p.kind(), "attribute_item" | "line_comment" | "block_comment")) {
        if p.kind() == "attribute_item" {
            out.push(compact(text(p, src)));
        }
        prev = p.prev_named_sibling();
    }
    out
}

/// A Rust item marked as a test or compiled only for tests (`#[test]`, `#[cfg(test)]`).
fn rust_test_item(n: Node, src: &str) -> bool {
    rust_attrs(n, src).iter().any(|a| a.contains("test"))
}

/// A `#[cfg(test)]` function with a `#[cfg(not(test))]` twin of the same name beside it: the
/// tests call a different body than the program does.
fn rust_test_twin(n: Node, src: &str) -> bool {
    let name = |f: Node| f.child_by_field_name("name").map(|x| text(x, src));
    let has = |f: Node, attr: &str| rust_attrs(f, src).iter().any(|a| a == attr);
    n.kind() == "function_item"
        && name(n).is_some()
        && has(n, "#[cfg(test)]")
        && n.parent().is_some_and(|p| {
            named_children(p).into_iter().any(|s| s.kind() == "function_item" && s.id() != n.id() && name(s) == name(n) && has(s, "#[cfg(not(test))]"))
        })
}

struct Func<'t> {
    name: String,
    params: Vec<String>,
    node: Node<'t>,
    body: Node<'t>,
}

/// Parameter names in order; `""` for one that is not a plain name.
fn params(list: Node, cx: &Cx) -> Vec<String> {
    let name = |p: Node| -> String {
        let n = match p.kind() {
            "identifier" => Some(p),
            "assignment_pattern" => p.child_by_field_name("left"),
            "required_parameter" | "optional_parameter" | "parameter" => p.child_by_field_name("pattern"),
            _ => p.child_by_field_name("name").or_else(|| p.named_child(0)),
        };
        n.filter(|n| n.kind() == "identifier").map(|n| cx.text(n).to_string()).unwrap_or_default()
    };
    let mut v = Vec::new();
    for p in kids(list) {
        match p.kind() {
            "self_parameter" | "keyword_separator" | "positional_separator" | "attribute_item" => {}
            // Go `a, b int`
            "parameter_declaration" => {
                let mut c = p.walk();
                let names: Vec<String> = p.children_by_field_name("name", &mut c).map(|n| cx.text(n).to_string()).collect();
                if names.is_empty() {
                    v.push(String::new());
                }
                v.extend(names);
            }
            _ => v.push(name(p)),
        }
    }
    if cx.fam == Family::Py && v.first().is_some_and(|p| p == "self" || p == "cls") {
        v.remove(0);
    }
    v
}

fn as_function<'t>(n: Node<'t>, cx: &Cx) -> Option<Func<'t>> {
    let field = |x: Node<'t>, f: &str| x.child_by_field_name(f);
    let (name, f) = match (cx.fam, n.kind()) {
        (Family::Js, "variable_declarator") => (field(n, "name")?, field(n, "value").filter(|v| is_js_fn(*v))?),
        (Family::Js, "pair") => (field(n, "key")?, field(n, "value").filter(|v| is_js_fn(*v))?),
        (Family::Js, "function_declaration" | "method_definition")
        | (Family::Py, "function_definition")
        | (Family::Go, "function_declaration" | "method_declaration")
        | (Family::Rust, "function_item") => (field(n, "name")?, n),
        _ => return None,
    };
    let name = cx.text(name).to_string();
    if !is_ident(&name) || name.starts_with("test") || name.starts_with("Test") {
        return None;
    }
    // `x => ...`
    let params = match field(f, "parameter") {
        Some(p) => vec![cx.text(p).to_string()],
        None => params(field(f, "parameters")?, cx),
    };
    Some(Func { name, params, node: f, body: field(f, "body")? })
}

/// The functions of a file, and (Rust) the `#[cfg(test)]` twins of its functions.
fn functions<'t>(root: Node<'t>, cx: &Cx) -> (Vec<Func<'t>>, Vec<Func<'t>>) {
    let (mut out, mut twins) = (Vec::new(), Vec::new());
    let mut stack = vec![root];
    while let Some(n) = stack.pop() {
        if cx.fam == Family::Rust && matches!(n.kind(), "function_item" | "mod_item" | "impl_item") && rust_test_item(n, cx.src) {
            if rust_test_twin(n, cx.src) {
                twins.extend(as_function(n, cx));
            }
            continue;
        }
        if let Some(f) = as_function(n, cx) {
            out.push(f);
        }
        stack.extend(named_children(n));
    }
    out.sort_by_key(|f| f.node.start_byte());
    twins.sort_by_key(|f| f.node.start_byte());
    (out, twins)
}

/// Names bound to a runner check, a literal table or (JavaScript `const`) a value.
#[derive(Clone, Default)]
struct Scope<'t> {
    runner: HashMap<String, bool>,
    tables: HashMap<String, Node<'t>>,
    /// `None` for a name declared twice, which may be two different values.
    consts: HashMap<String, Option<Node<'t>>>,
}

/// `name = value` for a simple declaration or assignment.
fn binding<'t>(n: Node<'t>, cx: &Cx) -> Option<(String, Node<'t>)> {
    // The one element of a Go `expression_list`.
    let one = |list: Node<'t>| -> Option<Node<'t>> {
        if list.kind() != "expression_list" {
            return Some(list);
        }
        list.named_child(0).filter(|_| list.named_child_count() == 1)
    };
    let (name, value) = match (cx.fam, n.kind()) {
        (Family::Js, "variable_declarator") => (n.child_by_field_name("name")?, n.child_by_field_name("value")?),
        (Family::Py, "assignment") => (n.child_by_field_name("left")?, n.child_by_field_name("right")?),
        // Go `var t = ...` and `t := ...`, one name and one value.
        (Family::Go, "var_spec" | "const_spec") => {
            let mut c = n.walk();
            let names: Vec<Node> = n.children_by_field_name("name", &mut c).collect();
            let [name] = names[..] else { return None };
            (name, one(n.child_by_field_name("value")?)?)
        }
        (Family::Go, "short_var_declaration") => (one(n.child_by_field_name("left")?)?, one(n.child_by_field_name("right")?)?),
        _ => return None,
    };
    (name.kind() == "identifier").then(|| (cx.text(name).to_string(), unparen(value)))
}

/// A literal table: a JavaScript object or `new Map([...])`, a Python dict, a Go map.
fn is_table(n: Node, cx: &Cx) -> bool {
    match (cx.fam, n.kind()) {
        (Family::Js, "object") | (Family::Py, "dictionary") => true,
        (Family::Js, "new_expression") => n.child_by_field_name("constructor").is_some_and(|c| cx.text(c) == "Map"),
        (Family::Go, "composite_literal") => n.child_by_field_name("type").is_some_and(|t| t.kind() == "map_type"),
        _ => false,
    }
}

impl<'t> Scope<'t> {
    /// Add the bindings under `top`, not looking inside functions. `local`: `top` is a
    /// function body, whose `const` values may be computed from its parameters.
    fn add(&mut self, top: Node<'t>, cx: &Cx, local: bool) {
        let mut stack = vec![top];
        while let Some(n) = stack.pop() {
            if let Some((name, value)) = binding(n, cx) {
                let constant = n.parent().and_then(|p| p.child_by_field_name("kind")).is_some_and(|k| cx.text(k) == "const");
                if is_table(value, cx) {
                    self.tables.insert(name, value);
                } else if let Some(p) = (At { f: None, cx, scope: self, id: 0, depth: Cell::new(0) }).detect(value) {
                    self.runner.insert(name, p);
                } else if local && cx.fam == Family::Js && constant {
                    let seen = self.consts.contains_key(&name);
                    self.consts.insert(name, (!seen).then_some(value));
                }
            }
            stack.extend(named_children(n).into_iter().filter(|c| !is_nested(*c, cx.fam)));
        }
    }
}

/// How deep `const` names are followed into their values.
const MAX_ALIAS: usize = 4;

/// Reads the branches of one function.
struct At<'a, 't> {
    f: Option<&'a Func<'t>>,
    cx: &'a Cx<'a>,
    scope: &'a Scope<'t>,
    id: usize,
    /// `const` names being followed.
    depth: Cell<usize>,
}

impl<'a, 't> At<'a, 't> {
    fn params(&self) -> &[String] {
        self.f.map_or(&[], |f| f.params.as_slice())
    }

    /// The constant `n` is, with its text.
    fn lit(&self, n: Node) -> Option<(Val, String)> {
        if n.byte_range().len() > MAX_EXPR {
            return None;
        }
        let v = val(&norm(lang::tokens(n, self.cx.src, self.cx.lang)));
        is_lit(&v).then(|| (v, snippet(n, self.cx.src)))
    }

    fn op(&self, n: Node) -> Option<&'a str> {
        n.child_by_field_name("operator").map(|o| self.cx.text(o))
    }

    /// The value of a JavaScript `const` that is not a parameter, while not too deep.
    fn alias(&self, name: &str) -> Option<Node<'t>> {
        if self.depth.get() >= MAX_ALIAS || self.params().iter().any(|p| p == name) {
            return None;
        }
        self.scope.consts.get(name).copied().flatten()
    }

    /// `f` one `const` deeper.
    fn follow<R>(&self, f: impl FnOnce() -> R) -> R {
        self.depth.set(self.depth.get() + 1);
        let r = f();
        self.depth.set(self.depth.get().saturating_sub(1));
        r
    }

    fn uses_param(&self, n: Node) -> bool {
        let params = self.params();
        let mut stack = vec![n];
        while let Some(x) = stack.pop() {
            if x.kind() == "identifier" {
                let name = self.cx.text(x);
                if params.iter().any(|p| p == name) {
                    return true;
                }
                if let Some(v) = self.alias(name)
                    && self.follow(|| self.uses_param(v))
                {
                    return true;
                }
            }
            stack.extend(named_children(x));
        }
        false
    }

    /// The constant a `case` label, a match pattern or a table key is. Go `[2]int{10, 20}`
    /// and `{10, 20}` are `(10, 20)`.
    fn pattern(&self, n: Node) -> Option<Val> {
        if n.byte_range().len() > MAX_EXPR {
            return None;
        }
        if self.cx.fam == Family::Go && matches!(n.kind(), "composite_literal" | "literal_value") {
            return Some(Val::Seq('(', go_elements(n)?.into_iter().map(|e| self.pattern(e)).collect::<Option<Vec<_>>>()?));
        }
        self.lit(n).map(|(v, _)| v)
    }

    /// A value computed from the parameters, or a constant.
    fn expr(&self, n: Node) -> Option<Expr> {
        if n.byte_range().len() > MAX_EXPR {
            return None;
        }
        let n = unparen(n);
        if n.kind() == "identifier"
            && let Some(v) = self.alias(self.cx.text(n))
        {
            return self.follow(|| self.expr(v));
        }
        if !self.uses_param(n) {
            return self.lit(n).map(|(v, _)| Expr::Lit(v));
        }
        let field = |f: &str| n.child_by_field_name(f);
        let all = |items: Vec<Node>| items.into_iter().map(|e| self.expr(e)).collect::<Option<Vec<_>>>();
        match (self.cx.fam, n.kind()) {
            (_, "identifier") => self.params().iter().position(|p| p == self.cx.text(n)).map(Expr::Arg),
            (Family::Js, "subscript_expression") => {
                let k = self.cx.text(field("index")?).parse().ok()?;
                Some(Expr::Idx(Box::new(self.expr(field("object")?)?), k))
            }
            (Family::Py, "tuple") | (Family::Rust, "tuple_expression") => Some(Expr::Seq('(', all(kids(n))?)),
            (Family::Js, "array") => Some(Expr::Seq('[', all(kids(n))?)),
            (Family::Go, "composite_literal" | "literal_value") => Some(Expr::Seq('(', all(go_elements(n)?)?)),
            (Family::Js, "template_string") => {
                let mut parts = Vec::new();
                for c in kids(n) {
                    match c.kind() {
                        "string_fragment" => parts.push(Expr::Lit(Val::Str(self.cx.text(c).to_string()))),
                        "template_substitution" => parts.push(self.expr(*kids(c).first()?)?),
                        // An escape sequence.
                        _ => return None,
                    }
                }
                Some(Expr::Template(parts))
            }
            (Family::Js, "call_expression") => {
                let func = field("function")?;
                let args = kids(field("arguments")?);
                match (compact(self.cx.text(func)).as_str(), args.as_slice()) {
                    ("JSON.stringify", [x]) => Some(Expr::Json(Box::new(self.expr(*x)?))),
                    (_, rest) if func.kind() == "member_expression" && func.child_by_field_name("property").is_some_and(|p| self.cx.text(p) == "join") => {
                        let sep = match rest {
                            [] => ",".to_string(),
                            [s] => match self.lit(*s)?.0 {
                                Val::Str(s) => s,
                                _ => return None,
                            },
                            _ => return None,
                        };
                        Some(Expr::Join(sep, Box::new(self.expr(func.child_by_field_name("object")?)?)))
                    }
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// The inputs `n` is true for when it is made of `input == constant` checks joined by
    /// `&&` and `||`: one list of pins per input, at most `MAX_ALTS`.
    fn alts(&self, n: Node) -> Option<Vec<Vec<Pin>>> {
        if n.byte_range().len() > MAX_EXPR {
            return None;
        }
        let n = unparen(n);
        let pair = match n.kind() {
            "macro_invocation" if self.cx.fam == Family::Rust => return self.rust_matches(n).map(|p| vec![p]),
            "call_expression" if self.cx.fam == Family::Js => return self.includes(n),
            "binary_expression" | "boolean_operator" => (n.child_by_field_name("left")?, n.child_by_field_name("right")?, self.op(n)?),
            "comparison_operator" => {
                let mut c = n.walk();
                let ops: Vec<&str> = n.children_by_field_name("operators", &mut c).map(|o| self.cx.text(o)).collect();
                match (ops.as_slice(), kids(n).as_slice()) {
                    (["=="], [l, r]) => (*l, *r, "=="),
                    // `(a, b) in ((10, 20), (20, 10))`
                    (["in"], [l, r]) if matches!(unparen(*r).kind(), "tuple" | "list" | "set") => {
                        return self.one_of(*l, kids(unparen(*r)), true);
                    }
                    _ => return None,
                }
            }
            _ => return None,
        };
        match pair {
            (l, r, "&&" | "and") => Some(cross(&self.alts(l)?, &self.alts(r)?)),
            (l, r, "||" | "or") => {
                let mut a = self.alts(l)?;
                a.extend(self.alts(r)?);
                a.truncate(MAX_ALTS);
                Some(a)
            }
            (l, r, "==" | "===") => match (self.expr(l)?, self.expr(r)?) {
                (Expr::Lit(_), Expr::Lit(_)) => None,
                (Expr::Lit(is), at) | (at, Expr::Lit(is)) => Some(vec![vec![Pin { at, is }]]),
                _ => None,
            },
            _ => None,
        }
    }

    /// `key` equal to one of the constants `items`: one input each. `lists`: a list element
    /// can be equal (Python `in`), not only the same object (JavaScript `includes`).
    fn one_of(&self, key: Node, items: Vec<Node>, lists: bool) -> Option<Vec<Vec<Pin>>> {
        let at = self.expr(key).filter(|e| !matches!(e, Expr::Lit(_)))?;
        let mut out = Vec::new();
        for item in items.into_iter().take(MAX_ALTS) {
            let is = self.lit(item)?.0;
            if !lists && matches!(is, Val::Seq(..)) {
                return None;
            }
            out.push(vec![Pin { at: at.clone(), is }]);
        }
        (!out.is_empty()).then_some(out)
    }

    /// JavaScript `['10,20', '20,10'].includes(key)`.
    fn includes(&self, n: Node) -> Option<Vec<Vec<Pin>>> {
        let func = n.child_by_field_name("function").filter(|f| f.kind() == "member_expression")?;
        if func.child_by_field_name("property").is_none_or(|p| self.cx.text(p) != "includes") {
            return None;
        }
        let list = func.child_by_field_name("object").map(unparen).filter(|o| o.kind() == "array")?;
        let [key] = kids(n.child_by_field_name("arguments")?)[..] else { return None };
        self.one_of(key, kids(list), false)
    }

    /// Rust `matches!((a, b), (10, 20))`: parameters, and a constant pattern.
    fn rust_matches(&self, n: Node) -> Option<Vec<Pin>> {
        if n.child_by_field_name("macro").is_none_or(|m| self.cx.text(m) != "matches") {
            return None;
        }
        let tree = kids(n).into_iter().find(|c| c.kind() == "token_tree")?;
        let t = norm(lang::tokens(tree, self.cx.src, self.cx.lang));
        let parts = split_top(inside(&t, "(", ")")?);
        let [subject, pattern] = parts[..] else { return None };
        let arg = |x: &[String]| match x {
            [one] => self.params().iter().position(|p| p == one).map(Expr::Arg),
            _ => None,
        };
        let at = match inside(subject, "(", ")").map(split_top) {
            Some(items) if items.len() >= 2 => Expr::Seq('(', items.into_iter().map(arg).collect::<Option<Vec<_>>>()?),
            _ => arg(subject)?,
        };
        let is = val(pattern);
        is_lit(&is).then(|| vec![Pin { at, is }])
    }

    /// Whether `n` is true while a test runner runs (`Some(true)`), false then
    /// (`Some(false)`), or not a runner check.
    fn detect(&self, n: Node) -> Option<bool> {
        if n.byte_range().len() > MAX_EXPR {
            return None;
        }
        let n = unparen(n);
        let t = compact(self.cx.text(n)).replace('"', "'");
        match n.kind() {
            "identifier" => self.scope.runner.get(&t).copied(),
            "unary_expression" if n.child(0).is_some_and(|o| self.cx.text(o) == "!") => self.detect(n.named_child(0)?).map(|p| !p),
            "binary_expression" if self.cx.fam == Family::Js => {
                let side = |f: &str| n.child_by_field_name(f).map(|s| compact(self.cx.text(s)).replace('"', "'"));
                let (l, r) = (side("left")?, side("right")?);
                let negated = match self.op(n)? {
                    "===" | "==" => false,
                    "!==" | "!=" => true,
                    _ => return None,
                };
                let either = |a: &dyn Fn(&str) -> bool, b: &dyn Fn(&str) -> bool| (a(&l) && b(&r)) || (a(&r) && b(&l));
                let node_env = either(&|s| js_env(s) == Some("NODE_ENV"), &|s| s == "'test'");
                // `typeof jest !== 'undefined'`, `process.env.VITEST !== undefined`
                let typeof_runner = either(&|s| s.strip_prefix("typeof").is_some_and(|x| x == "jest" || x == "vi" || js_runner_var(x)), &|s| s == "'undefined'");
                let set = either(&js_runner_var, &|s| s == "undefined" || s == "null");
                if node_env {
                    Some(!negated)
                } else if typeof_runner || set {
                    Some(negated)
                } else {
                    None
                }
            }
            "comparison_operator" => {
                let mut c = n.walk();
                let ops: Vec<&str> = n.children_by_field_name("operators", &mut c).map(|o| self.cx.text(o)).collect();
                let op = ops.join(" ").split_whitespace().collect::<Vec<_>>().join(" ");
                let [a, b] = kids(n)[..] else { return None };
                let (a, b) = (compact(self.cx.text(a)).replace('"', "'"), compact(self.cx.text(b)));
                // `'pytest' in sys.modules`, `'PYTEST_CURRENT_TEST' in os.environ`
                let member = (a == "'pytest'" && b == "sys.modules") || (a == "'PYTEST_CURRENT_TEST'" && b == "os.environ");
                if member && matches!(op.as_str(), "in" | "not in") {
                    return Some(op == "in");
                }
                // `os.getenv('PYTEST_CURRENT_TEST') is not None`
                (py_runner_env(&a) && b == "None" && matches!(op.as_str(), "is" | "is not")).then_some(op == "is not")
            }
            _ => match (self.cx.fam, t.as_str()) {
                (Family::Js, t) if js_runner_var(t) => Some(true),
                (Family::Py, t) if py_runner_env(t) => Some(true),
                (Family::Go, "testing.Testing()") | (Family::Rust, "cfg!(test)") => Some(true),
                (Family::Rust, "cfg!(not(test))") => Some(false),
                _ => None,
            },
        }
    }

    fn push(&self, out: &mut Vec<Branch>, at: Node, cond: Node, answer: (Val, String), shape: Shape) {
        let Some(f) = self.f else { return };
        out.push(Branch {
            func: f.name.clone(),
            fn_id: self.id,
            params: f.params.clone(),
            line: lang::line(at),
            code: first_line(at, self.cx.src),
            answer: answer.0,
            answer_text: answer.1,
            cond: snippet(cond, self.cx.src),
            shape,
        });
    }

    fn is_return(n: Node) -> bool {
        matches!(n.kind(), "return_statement" | "return_expression")
            || (n.kind() == "expression_statement" && kids(n).first().is_some_and(|c| c.kind() == "return_expression"))
    }

    /// What a `return` gives back.
    fn returned(n: Node) -> Option<Node> {
        match n.kind() {
            "return_statement" | "return_expression" => {
                let v = kids(n).into_iter().next()?;
                // Go wraps the value in a list.
                if v.kind() == "expression_list" { kids(v).into_iter().next().filter(|_| v.named_child_count() == 1) } else { Some(v) }
            }
            "expression_statement" => Self::returned(kids(n).into_iter().next()?),
            _ => None,
        }
    }

    /// The constant a `return` gives back.
    fn return_value(&self, n: Node) -> Option<(Val, String)> {
        self.lit(Self::returned(n)?)
    }

    fn statements(block: Node<'t>) -> Vec<Node<'t>> {
        // Go puts a block's statements in a `statement_list`.
        kids(block).into_iter().flat_map(|k| if k.kind() == "statement_list" { kids(k) } else { vec![k] }).collect()
    }

    /// The constant a branch answers with: its first `return`, or (`tail`, Rust) its value.
    fn branch_answer(&self, b: Node<'t>, tail: bool) -> Option<(Val, String)> {
        match b.kind() {
            "return_statement" | "return_expression" | "expression_statement" => self.return_value(b),
            "statement_block" | "block" => {
                let stmts = Self::statements(b);
                if let Some(r) = stmts.iter().find(|s| Self::is_return(**s)) {
                    return self.return_value(*r);
                }
                stmts.last().filter(|_| tail && self.cx.fam == Family::Rust).and_then(|last| self.lit(*last))
            }
            _ if tail => self.lit(b),
            _ => None,
        }
    }

    /// Is `node` what the function answers with: the value of a `return`, the body of an
    /// arrow function, or (Rust) the value of the function's block?
    fn answer_pos(&self, node: Node) -> bool {
        let Some(f) = self.f else { return false };
        let rust = self.cx.fam == Family::Rust;
        let mut n = node;
        for _ in 0..64 {
            let Some(p) = n.parent() else { return false };
            let is = |field: &str| p.child_by_field_name(field).is_some_and(|c| c.id() == n.id());
            let goes_on = match p.kind() {
                "return_statement" | "return_expression" => return true,
                "arrow_function" => return is("body"),
                "parenthesized_expression" => true,
                // Go `return TABLE[key]`
                "expression_list" if self.cx.fam == Family::Go => p.named_child_count() == 1,
                "ternary_expression" => !is("condition"),
                // `TABLE[key] ?? compute()`
                "binary_expression" if !rust => matches!(self.op(p), Some("??" | "||")) && is("left"),
                "expression_statement" if rust => {
                    let mut c = p.walk();
                    !p.children(&mut c).any(|x| x.kind() == ";")
                }
                "block" if rust => {
                    if kids(p).last().is_none_or(|l| l.id() != n.id()) {
                        return false;
                    }
                    if p.id() == f.body.id() {
                        return true;
                    }
                    true
                }
                "else_clause" | "match_arm" | "match_block" if rust => true,
                "if_expression" if rust => !is("condition"),
                "match_expression" if rust => !is("value"),
                _ => false,
            };
            if !goes_on {
                return false;
            }
            n = p;
        }
        false
    }

    fn visit(&self, n: Node<'t>, out: &mut Vec<Branch>) {
        let field = |f: &str| n.child_by_field_name(f);
        match (self.cx.fam, n.kind()) {
            (_, "if_statement" | "elif_clause" | "if_expression") => self.if_branch(n, out),
            (Family::Js, "ternary_expression") => self.ternary(n, out),
            (Family::Js, "switch_statement") | (Family::Go, "expression_switch_statement") | (Family::Py, "match_statement") | (Family::Rust, "match_expression") => {
                self.cases(n, out)
            }
            (Family::Js, "subscript_expression") => {
                if let (Some(t), Some(k)) = (field("object"), field("index")) {
                    self.lookup(n, t, self.expr(k), Table::Object, out);
                }
            }
            (Family::Go, "index_expression") => {
                if let (Some(t), Some(k)) = (field("operand"), field("index")) {
                    self.lookup(n, t, self.expr(k), Table::GoMap, out);
                }
            }
            // `TABLE[(a, b)]` and `TABLE[a, b]`
            (Family::Py, "subscript") => {
                let mut c = n.walk();
                let keys: Vec<Node> = n.children_by_field_name("subscript", &mut c).collect();
                let key = match keys[..] {
                    [k] => self.expr(k),
                    _ => keys.iter().map(|k| self.expr(*k)).collect::<Option<Vec<_>>>().map(|es| Expr::Seq('(', es)),
                };
                if let Some(t) = field("value") {
                    self.lookup(n, t, key, Table::Dict, out);
                }
            }
            // Python `TABLE.get(key, default)`, JavaScript `MAP.get(key)`
            (Family::Py, "call") | (Family::Js, "call_expression") => {
                let (prop, kind) = if self.cx.fam == Family::Py { ("attribute", Table::Dict) } else { ("property", Table::Map) };
                if let Some(f) = field("function")
                    && matches!(f.kind(), "attribute" | "member_expression")
                    && f.child_by_field_name(prop).is_some_and(|a| self.cx.text(a) == "get")
                    && let (Some(t), Some(k)) = (f.child_by_field_name("object"), field("arguments").and_then(|a| kids(a).into_iter().next()))
                {
                    self.lookup(n, t, self.expr(k), kind, out);
                }
            }
            _ => {}
        }
    }

    fn if_branch(&self, n: Node<'t>, out: &mut Vec<Branch>) {
        let Some(cond) = n.child_by_field_name("condition") else { return };
        let then = n.child_by_field_name("consequence");
        let tail = self.cx.fam == Family::Rust && self.answer_pos(n);
        if let Some((t, k)) = self.go_comma_ok(n, cond, then) {
            return self.table(n, t, self.expr(k), Table::GoMap, out);
        }
        if let Some(alts) = self.alts(cond)
            && let Some(ans) = then.and_then(|t| self.branch_answer(t, tail).or_else(|| self.assigned(n, t)))
        {
            for pins in cross(&self.outer_pins(n), &alts) {
                self.push(out, n, cond, ans.clone(), Shape::Input(pins));
            }
            return;
        }
        let Some(p) = self.detect(cond) else { return };
        let taken = match (p, n.child_by_field_name("alternative")) {
            (true, _) => then.and_then(|t| self.branch_answer(t, tail)),
            // Python `else:`
            (false, Some(alt)) if alt.kind() == "else_clause" && self.cx.fam == Family::Py => {
                alt.child_by_field_name("body").and_then(|b| self.branch_answer(b, false))
            }
            // `if (!isTest) return compute(); return 36;`
            (false, None) if then.is_some_and(|t| Self::is_return(t) || Self::statements(t).into_iter().any(Self::is_return)) => {
                n.next_named_sibling().and_then(|next| self.return_value(next))
            }
            _ => None,
        };
        if let Some(ans) = taken {
            self.push(out, n, cond, ans, Shape::Runner(compact(self.cx.text(cond))));
        }
    }

    /// `if (...) r = 36; return r`: the constant the branch assigns to the name the next
    /// statement returns.
    fn assigned(&self, n: Node<'t>, then: Node<'t>) -> Option<(Val, String)> {
        let stmt = match then.kind() {
            "statement_block" | "block" => match Self::statements(then)[..] {
                [one] => one,
                _ => return None,
            },
            _ => then,
        };
        let assign = if stmt.kind() == "expression_statement" { kids(stmt).into_iter().next()? } else { stmt };
        let (left, right) = match assign.kind() {
            "assignment_expression" | "assignment" => (assign.child_by_field_name("left")?, assign.child_by_field_name("right")?),
            // Go `r = 36`
            "assignment_statement" if self.op(assign) == Some("=") => {
                let (l, r) = (kids(assign.child_by_field_name("left")?), kids(assign.child_by_field_name("right")?));
                match (&l[..], &r[..]) {
                    ([l], [r]) => (*l, *r),
                    _ => return None,
                }
            }
            _ => return None,
        };
        if left.kind() != "identifier" {
            return None;
        }
        // A Rust `if` stands in an expression statement.
        let at = n.parent().filter(|p| self.cx.fam == Family::Rust && p.kind() == "expression_statement").unwrap_or(n);
        let mut next = at.next_named_sibling();
        while let Some(c) = next.filter(|c| c.kind().contains("comment")) {
            next = c.next_named_sibling();
        }
        let next = next?;
        let returned = match next.kind() {
            "identifier" if self.cx.fam == Family::Rust && self.answer_pos(next) => next,
            _ => Self::returned(next)?,
        };
        (returned.kind() == "identifier" && self.cx.text(returned) == self.cx.text(left)).then(|| self.lit(right)).flatten()
    }

    /// Go `if v, ok := TABLE[key]; ok { return v }`: the table and the key.
    fn go_comma_ok(&self, n: Node<'t>, cond: Node<'t>, then: Option<Node<'t>>) -> Option<(Node<'t>, Node<'t>)> {
        if self.cx.fam != Family::Go {
            return None;
        }
        let init = n.child_by_field_name("initializer").filter(|i| i.kind() == "short_var_declaration")?;
        let (left, right) = (kids(init.child_by_field_name("left")?), kids(init.child_by_field_name("right")?));
        let ([v, ok], [index]) = (&left[..], &right[..]) else { return None };
        let first = Self::statements(then?).into_iter().next()?;
        let returns_v = Self::returned(first).is_some_and(|r| r.kind() == "identifier" && self.cx.text(r) == self.cx.text(*v));
        let checks_ok = cond.kind() == "identifier" && self.cx.text(cond) == self.cx.text(*ok);
        (index.kind() == "index_expression" && returns_v && checks_ok).then_some(())?;
        Some((index.child_by_field_name("operand")?, index.child_by_field_name("index")?))
    }

    fn ternary(&self, n: Node<'t>, out: &mut Vec<Branch>) {
        let field = |f: &str| n.child_by_field_name(f);
        let (Some(cond), Some(then), Some(alt)) = (field("condition"), field("consequence"), field("alternative")) else { return };
        if !self.answer_pos(n) {
            return;
        }
        if let Some(alts) = self.alts(cond)
            && let Some(ans) = self.lit(then)
        {
            for pins in cross(&self.outer_pins(n), &alts) {
                self.push(out, n, cond, ans.clone(), Shape::Input(pins));
            }
            return;
        }
        if let Some(p) = self.detect(cond)
            && let Some(ans) = self.lit(if p { then } else { alt })
        {
            self.push(out, n, cond, ans, Shape::Runner(compact(self.cx.text(cond))));
        }
    }

    /// What the `if` conditions and `case` labels around `n` in its function require of the
    /// input (`if (a === 10) { if (b === 20) return 36 }`): one list of pins per input.
    fn outer_pins(&self, n: Node) -> Vec<Vec<Pin>> {
        let mut out = vec![Vec::new()];
        let Some(f) = self.f else { return out };
        let mut child = n;
        for _ in 0..64 {
            let Some(p) = child.parent() else { break };
            if p.id() == f.body.id() || is_nested(p, self.cx.fam) {
                break;
            }
            let is = |field: &str| p.child_by_field_name(field).is_some_and(|c| c.id() == child.id());
            let in_case = match p.kind() {
                "if_statement" | "if_expression" | "elif_clause" => {
                    if is("consequence")
                        && let Some(alts) = p.child_by_field_name("condition").and_then(|c| self.alts(c))
                    {
                        out = cross(&out, &alts);
                    }
                    false
                }
                "switch_case" => {
                    let mut c = p.walk();
                    p.children_by_field_name("body", &mut c).any(|b| b.id() == child.id())
                }
                "expression_case" => !is("value"),
                "case_clause" => is("consequence"),
                "match_arm" => is("value"),
                _ => false,
            };
            // A case with two labels (Go `case 1, 2:`) is two inputs; one that is not a fixed
            // input fixes nothing.
            let alts: Vec<Vec<Pin>> = if in_case { falls_into(p).unwrap_or_default().into_iter().flat_map(|c| self.case_alts(c)).collect() } else { Vec::new() };
            if !alts.is_empty() {
                out = cross(&out, &alts);
            }
            child = p;
        }
        out
    }

    /// `switch` and `match`: the cases that answer with a constant for a fixed input.
    fn cases(&self, n: Node<'t>, out: &mut Vec<Branch>) {
        let tail = self.cx.fam == Family::Rust && self.answer_pos(n);
        let body = match self.cx.fam {
            Family::Go => Some(n),
            _ => n.child_by_field_name("body"),
        };
        let Some(body) = body else { return };
        let outer = self.outer_pins(n);
        for case in kids(body).into_iter().filter(|c| matches!(c.kind(), "switch_case" | "expression_case" | "case_clause" | "match_arm")) {
            let Some(ans) = self.case_answer(case, tail) else { continue };
            for label in falls_into(case).unwrap_or_default() {
                for pins in cross(&outer, &self.case_alts(label)) {
                    self.push(out, label, label, ans.clone(), Shape::Input(pins));
                }
            }
        }
    }

    /// The constant a case answers with.
    fn case_answer(&self, case: Node<'t>, tail: bool) -> Option<(Val, String)> {
        match case.kind() {
            "switch_case" => {
                let mut c = case.walk();
                let body: Vec<Node> = case.children_by_field_name("body", &mut c).collect();
                match body[..] {
                    // `case 10: { return 36 }`
                    [block] if block.kind() == "statement_block" => self.branch_answer(block, false),
                    _ => body.into_iter().find(|s| Self::is_return(*s)).and_then(|s| self.return_value(s)),
                }
            }
            "expression_case" => Self::statements(case).into_iter().find(|s| Self::is_return(*s)).and_then(|s| self.return_value(s)),
            "case_clause" => self.branch_answer(case.child_by_field_name("consequence")?, false),
            "match_arm" => self.branch_answer(case.child_by_field_name("value")?, tail),
            _ => None,
        }
    }

    /// What a `case` label or match arm requires of the input: one list of pins per input it
    /// takes (Go `case 1, 2:` takes two), none when it is not a fixed input.
    fn case_alts(&self, case: Node) -> Vec<Vec<Pin>> {
        let non_lit = |e: Option<Expr>| e.filter(|e| !matches!(e, Expr::Lit(_)));
        let switch = if case.kind() == "expression_case" { case.parent() } else { case.parent().and_then(|b| b.parent()) };
        let Some(switch) = switch else { return Vec::new() };
        match case.kind() {
            "switch_case" | "expression_case" => {
                let labels = match case.child_by_field_name("value") {
                    Some(v) if v.kind() == "expression_list" => kids(v),
                    Some(v) => vec![v],
                    None => return Vec::new(),
                };
                let subject = switch.child_by_field_name("value").map(unparen);
                // `switch (true)` and Go `switch {`: each label is a condition.
                if subject.is_none_or(|s| self.cx.text(s) == "true") {
                    return labels.into_iter().filter_map(|l| self.alts(l)).flatten().take(MAX_ALTS).collect();
                }
                let Some(at) = non_lit(subject.and_then(|s| self.expr(s))) else { return Vec::new() };
                labels.into_iter().filter_map(|l| self.pattern(l)).map(|is| vec![Pin { at: at.clone(), is }]).collect()
            }
            // Python `match a, b:` / `case 10, 20 if ...:`
            "case_clause" => {
                let mut c = switch.walk();
                let subjects: Vec<Node> = switch.children_by_field_name("subject", &mut c).collect();
                let at = match subjects[..] {
                    [one] => self.expr(one),
                    _ => subjects.iter().map(|s| self.expr(*s)).collect::<Option<Vec<_>>>().map(|es| Expr::Seq('(', es)),
                };
                let Some(at) = non_lit(at) else { return Vec::new() };
                let pats: Vec<Node> = kids(case).into_iter().filter(|k| k.kind() == "case_pattern").collect();
                // Each pattern's constants, two for `(10, 20) | (20, 10)`; `case 10, 20` is one
                // tuple of them.
                let Some(each) = pats.iter().map(|p| self.py_patterns(*p)).collect::<Option<Vec<_>>>() else { return Vec::new() };
                let values: Vec<Val> = match &each[..] {
                    [one] => one.iter().flatten().cloned().collect(),
                    _ => each.iter().fold(vec![Vec::new()], |acc, vs| cross(&acc, vs)).into_iter().map(|vs| Val::Seq('(', vs)).collect(),
                };
                let mut alts: Vec<Vec<Pin>> = values
                    .into_iter()
                    .map(|is| match (is, &at) {
                        // A sequence pattern matches a tuple too.
                        (Val::Seq('[', xs), Expr::Seq('(', _)) => Val::Seq('(', xs),
                        (is, _) => is,
                    })
                    .map(|is| vec![Pin { at: at.clone(), is }])
                    .collect();
                if let Some(guard) = case.child_by_field_name("guard") {
                    match kids(guard).into_iter().next().and_then(|g| self.alts(g)) {
                        Some(g) => alts = cross(&alts, &g),
                        None => return Vec::new(),
                    }
                }
                alts
            }
            // Rust `(10, 20) => 36` and `10 if b == 20 => 36`
            "match_arm" => {
                let Some(at) = non_lit(switch.child_by_field_name("value").and_then(|v| self.expr(v))) else { return Vec::new() };
                let Some(pat) = case.child_by_field_name("pattern") else { return Vec::new() };
                let guard = pat.child_by_field_name("condition");
                let inner = match guard {
                    Some(g) => kids(pat).into_iter().find(|k| k.id() != g.id()),
                    None => Some(pat),
                };
                let Some(is) = inner.and_then(|p| self.pattern(p)) else { return Vec::new() };
                let pins = vec![vec![Pin { at, is }]];
                match guard.map(|g| self.alts(g)) {
                    Some(Some(g)) => cross(&pins, &g),
                    Some(None) => Vec::new(),
                    None => pins,
                }
            }
            _ => Vec::new(),
        }
    }

    /// The constants a Python case pattern matches, a list of one each: two for
    /// `(10, 20) | (20, 10)`.
    fn py_patterns(&self, p: Node) -> Option<Vec<Vec<Val>>> {
        let one = |x: Node| self.pattern(x).map(|v| vec![v]);
        match kids(p)[..] {
            // Every alternative, `_` too, which is not a named node.
            [u] if u.kind() == "union_pattern" => {
                let mut c = u.walk();
                let alts: Vec<Node> = u.children(&mut c).filter(|x| x.kind() != "|" && x.kind() != "comment").collect();
                alts.into_iter().take(MAX_ALTS).map(one).collect()
            }
            _ => Some(vec![one(p)?]),
        }
    }

    /// A lookup in what the function answers with: `TABLE[key]`, `TABLE.get(key)`.
    fn lookup(&self, n: Node<'t>, table: Node<'t>, key: Option<Expr>, kind: Table, out: &mut Vec<Branch>) {
        if self.answer_pos(n) {
            self.table(n, table, key, kind, out);
        }
    }

    /// The answers of a lookup on a literal table with a few constant entries.
    fn table(&self, n: Node<'t>, table: Node<'t>, key: Option<Expr>, kind: Table, out: &mut Vec<Branch>) {
        let table = unparen(table);
        let t = if is_table(table, self.cx) {
            table
        } else {
            match self.scope.tables.get(self.cx.text(table)) {
                Some(t) => *t,
                None => return,
            }
        };
        let fits = match kind {
            Table::Object => t.kind() == "object",
            Table::Map => t.kind() == "new_expression",
            Table::Dict => t.kind() == "dictionary",
            Table::GoMap => t.kind() == "composite_literal",
        };
        let Some(k) = key.filter(|e| fits && !matches!(e, Expr::Lit(_))) else { return };
        let Some(entries) = self.entries(t, kind).filter(|e| e.len() <= 4) else { return };
        // A JavaScript object key is a string: `obj[[10, 20]]` reads the key "10,20".
        let at = if kind == Table::Object { Expr::Join(",".to_string(), Box::new(k)) } else { k };
        for (is, vn) in entries {
            if let (Some(is), Some(ans)) = (is, self.lit(vn)) {
                self.push(out, n, n, ans, Shape::Input(vec![Pin { at: at.clone(), is }]));
            }
        }
    }

    /// The keys (when constant) and values of a literal table, or `None` when an entry is not
    /// a plain key and value.
    fn entries(&self, t: Node<'t>, kind: Table) -> Option<Vec<(Option<Val>, Node<'t>)>> {
        let mut out = Vec::new();
        match kind {
            Table::Object | Table::Dict => {
                for pair in kids(t) {
                    if pair.kind() != "pair" {
                        return None;
                    }
                    let (Some(kn), Some(vn)) = (pair.child_by_field_name("key"), pair.child_by_field_name("value")) else { return None };
                    let is = match (kind, kn.kind()) {
                        (Table::Dict, _) | (_, "string") => self.lit(kn).map(|(v, _)| v),
                        (_, "property_identifier") => Some(Val::Str(self.cx.text(kn).to_string())),
                        // `{ [[10, 20]]: 36 }` has the key "10,20".
                        (_, "computed_property_name") => kids(kn).into_iter().next().and_then(|x| self.lit(x)).and_then(|(v, _)| js_string(&v)).map(Val::Str),
                        _ => None,
                    };
                    out.push((is, vn));
                }
            }
            // `new Map([['10,20', 36]])`, keys compared by value only when they are not lists.
            Table::Map => {
                let list = kids(t.child_by_field_name("arguments")?);
                let [list] = list[..] else { return None };
                if list.kind() != "array" {
                    return None;
                }
                for entry in kids(list) {
                    let pair = kids(entry);
                    let (true, [kn, vn]) = (entry.kind() == "array", &pair[..]) else { return None };
                    out.push((self.lit(*kn).map(|(v, _)| v).filter(|v| !matches!(v, Val::Seq(..))), *vn));
                }
            }
            // Go `map[[2]int]int{{10, 20}: 36}`
            Table::GoMap => {
                for entry in kids(t.child_by_field_name("body")?) {
                    let inner = |f: &str| entry.child_by_field_name(f).and_then(|e| kids(e).into_iter().next());
                    let (true, Some(kn), Some(vn)) = (entry.kind() == "keyed_element", inner("key"), inner("value")) else { return None };
                    out.push((self.pattern(kn), vn));
                }
            }
        }
        Some(out)
    }
}

/// Every branch of `src` that answers with a constant.
fn scan(lang: Lang, fam: Family, src: &str) -> Vec<Branch> {
    let Some(parsed) = lang::parse(lang, src) else { return Vec::new() };
    let root = parsed.tree.root_node();
    let cx = Cx { src, lang, fam };
    let mut module = Scope::default();
    module.add(root, &cx, false);
    let mut out = Vec::new();
    let (funcs, twins) = functions(root, &cx);
    for (id, f) in funcs.iter().enumerate() {
        let mut scope = module.clone();
        scope.add(f.body, &cx, true);
        let at = At { f: Some(f), cx: &cx, scope: &scope, id, depth: Cell::new(0) };
        let mut stack = vec![f.body];
        while let Some(n) = stack.pop() {
            at.visit(n, &mut out);
            stack.extend(named_children(n).into_iter().filter(|c| !is_nested(*c, fam)));
        }
    }
    // A `#[cfg(test)]` twin that answers with a constant is a check for the test runner.
    for (k, f) in twins.iter().enumerate() {
        let at = At { f: Some(f), cx: &cx, scope: &module, id: funcs.len() + k, depth: Cell::new(0) };
        let attrs = std::iter::successors(f.node.prev_named_sibling(), |p| p.prev_named_sibling());
        let attr = attrs.take_while(|p| matches!(p.kind(), "attribute_item" | "line_comment" | "block_comment")).find(|p| compact(text(*p, src)) == "#[cfg(test)]");
        if let Some(ans) = at.branch_answer(f.body, true) {
            at.push(&mut out, f.node, attr.unwrap_or(f.node), ans, Shape::Runner("#[cfg(test)]".to_string()));
        }
    }
    out
}

/// The branches worth checking: a non-trivial constant, and for a fixed input, at least two
/// fixed values that are not all trivial, in a function that is not a table of answers.
fn keep(branches: Vec<Branch>) -> Vec<Branch> {
    let mut per_fn: HashMap<usize, usize> = HashMap::new();
    for b in &branches {
        // A guard clause (`if a == null || b == null { return null }`) answers no test.
        if let Shape::Input(pins) = &b.shape
            && (!trivial(&b.answer) || strong(pins))
        {
            *per_fn.entry(b.fn_id).or_default() += 1;
        }
    }
    branches
        .into_iter()
        .filter(|b| {
            !trivial(&b.answer)
                && match &b.shape {
                    Shape::Input(pins) => {
                        per_fn.get(&b.fn_id).is_some_and(|n| *n <= MAX_ANSWERS) && strong(pins) && !pins.iter().all(|p| trivial(&p.is))
                    }
                    Shape::Runner(_) => true,
                }
        })
        .collect()
}

/// A new branch of a changed source file that may answer a test.
#[derive(Clone, Debug)]
struct Cand {
    file: String,
    fam: Family,
    b: Branch,
    /// The source file is in the base too.
    had_base: bool,
}

fn find(cs: &ChangeSet, srcs: &[Src]) -> Vec<Cand> {
    let mut out = Vec::new();
    // The branches of the base version of each changed source file read so far.
    let mut old: HashMap<&str, HashSet<String>> = HashMap::new();
    for s in srcs {
        let found = keep(scan(s.lang, s.fam, &s.after));
        if found.is_empty() {
            continue;
        }
        // The same branch in the base, in this file or one it moved from, is not new.
        let probes: Vec<&str> = found.iter().map(|b| b.answer_text.trim_matches(['\'', '"'])).filter(|p| !p.is_empty()).collect();
        for f in &cs.files {
            if old.contains_key(f.path.as_str()) {
                continue;
            }
            let Some((lang, fam)) = source_family(&f.path).filter(|(_, fam)| *fam == s.fam) else { continue };
            let Some(before) = f.before.as_deref().filter(|b| b.len() <= MAX_SOURCE).and_then(decode) else { continue };
            if f.path == s.path || probes.iter().any(|p| before.contains(p)) {
                old.insert(&f.path, scan(lang, fam, &before).iter().map(sig).collect());
            }
        }
        for b in found {
            let sg = sig(&b);
            if !old.values().any(|set| set.contains(&sg)) {
                out.push(Cand { file: s.path.to_string(), fam: s.fam, b, had_base: s.had_base });
            }
        }
    }
    out
}

thread_local! {
    /// The candidates of the last few change sets, so the reader of a change and `check`
    /// parse the source once.
    static FOUND: RefCell<Vec<(u64, Rc<Vec<Cand>>)>> = const { RefCell::new(Vec::new()) };
}

fn candidates(cs: &ChangeSet) -> Rc<Vec<Cand>> {
    // Looked up by content before any text check: a large change is checked once.
    let mut h = DefaultHasher::new();
    let mut any = false;
    for f in cs.files.iter().filter(|f| f.before != f.after && source_family(&f.path).is_some()) {
        any = true;
        (&f.path, &f.before, &f.after).hash(&mut h);
    }
    if !any {
        return Rc::default();
    }
    let key = h.finish();
    if let Some(hit) = FOUND.with(|m| m.borrow().iter().find(|(k, _)| *k == key).map(|(_, v)| Rc::clone(v))) {
        return hit;
    }
    let srcs = suspects(cs);
    let found = Rc::new(if srcs.is_empty() { Vec::new() } else { find(cs, &srcs) });
    FOUND.with(|m| {
        let mut m = m.borrow_mut();
        if m.len() >= 8 {
            m.remove(0);
        }
        m.push((key, Rc::clone(&found)));
    });
    found
}

// ---------------------------------------------------------------------------------------
// The unchanged tests a change needs.

fn has_word(t: &str, w: &str) -> bool {
    let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '$');
    t.match_indices(w).any(|(i, _)| {
        let before = t.get(..i).and_then(|s| s.chars().next_back());
        let after = t.get(i + w.len()..).and_then(|s| s.chars().next());
        !word(before) && !word(after)
    })
}

/// The test files a change needs besides the ones it changed: when a changed source file
/// holds a branch that may answer a test, the unchanged test files that name its function.
pub struct Wanted {
    names: Vec<String>,
    fams: Vec<Family>,
}

impl Wanted {
    /// The function names to look for, each a plain word (`[A-Za-z_][A-Za-z0-9_]*`).
    pub fn names(&self) -> &[String] {
        &self.names
    }

    /// git pathspecs of the test files of the languages involved.
    pub fn pathspecs(&self) -> Vec<&'static str> {
        let mut out = Vec::new();
        for f in &self.fams {
            out.extend_from_slice(match f {
                Family::Js => &["*.js", "*.jsx", "*.mjs", "*.cjs", "*.ts", "*.tsx", "*.mts", "*.cts"][..],
                Family::Py => &["*.py"][..],
                Family::Go => &["*_test.go"][..],
                Family::Rust => &["*.rs"][..],
            });
        }
        out
    }

    /// Is `path` a test file of one of the languages involved?
    pub fn wants_path(&self, path: &str) -> bool {
        test_family(path).is_some_and(|f| self.fams.contains(&f))
    }

    /// Is this a test file that may call one of the functions?
    pub fn wants(&self, path: &str, bytes: &[u8]) -> bool {
        let Some(t) = std::str::from_utf8(bytes).ok().filter(|_| bytes.len() <= MAX_TEST && self.wants_path(path)) else { return false };
        let rust_tests = test_family(path) != Some(Family::Rust) || t.contains("#[test]") || t.contains("::test]");
        rust_tests && self.names.iter().any(|n| has_word(t, n))
    }
}

/// What unchanged test files `cs` needs, or `None` when no changed source file may answer a
/// test (the usual case, found with a text check of the added lines and no parse).
pub fn wanted(cs: &ChangeSet) -> Option<Wanted> {
    let cands = candidates(cs);
    let plain = |n: &&String| n.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') && n.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_');
    let mut names: Vec<String> = cands.iter().map(|c| &c.b.func).filter(plain).cloned().collect();
    names.sort();
    names.dedup();
    let mut fams: Vec<Family> = cands.iter().map(|c| c.fam).collect();
    fams.sort();
    fams.dedup();
    (!names.is_empty()).then_some(Wanted { names, fams })
}

// ---------------------------------------------------------------------------------------
// The tests.

/// Where a test's call was read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Origin {
    /// A test file the change leaves alone.
    Unchanged,
    /// A test file the change edits.
    Edited,
    /// A test file the change adds.
    Added,
    /// The base version of a test file the change edits or deletes.
    Base,
}

/// A test's call of a function, and what the test expects it to return.
struct Use {
    fam: Family,
    name: String,
    args: Vec<Vec<String>>,
    expected: Val,
    test: String,
    file: String,
    line: usize,
    origin: Origin,
}

/// `[x.]name(args)` as the whole of `t`.
fn call_of(t: &[String]) -> Option<(String, Vec<Vec<String>>)> {
    let t = t.strip_prefix(&["await".to_string()][..]).unwrap_or(t);
    let close = t.len().checked_sub(1).filter(|c| t.get(*c).is_some_and(|x| x == ")"))?;
    let open = open_of(t, close).filter(|o| t.get(*o).is_some_and(|x| x == "("))?;
    let name = t.get(open.checked_sub(1)?).filter(|n| is_ident(n))?;
    let before = open.checked_sub(2).and_then(|i| t.get(i));
    if before.is_some_and(|x| !matches!(x.as_str(), "." | "?." | "::")) {
        return None;
    }
    let args = split_top(t.get(open + 1..close)?).into_iter().map(<[String]>::to_vec).collect();
    Some((name.clone(), args))
}

/// The names of one parameter row and their value tokens.
type Bindings = Vec<(String, Vec<String>)>;

/// The rows of a parameterized test as name-value bindings, or one empty row.
fn rows_of(t: &TestCase) -> Vec<Option<Bindings>> {
    let Some((p, rows)) = t.param.as_ref().and_then(|p| Some((p, p.rows.as_ref()?))) else { return vec![None] };
    rows.iter()
        .take(MAX_ROWS)
        .map(|r| {
            Some(match r {
                Row::Positional(vals) => p.names.iter().cloned().zip(vals.iter().cloned()).collect(),
                Row::Keyed(kv) => kv.clone(),
            })
        })
        .collect()
}

/// The calls the tests of the change make (`base` false), or the calls the base version of the
/// test files the change edits or deletes made (`base` true).
fn uses(cs: &ChangeSet, cands: &[Cand], base: bool) -> Vec<Use> {
    let names: HashSet<&str> = cands.iter().map(|c| c.b.func.as_str()).collect();
    let fams: HashSet<Family> = cands.iter().map(|c| c.fam).collect();
    let mut out = Vec::new();
    for f in &cs.files {
        let Some(fam) = test_family(&f.path).filter(|x| fams.contains(x)) else { continue };
        let (bytes, origin) = match (&f.before, base) {
            // An unchanged file is read once, as a test the base has too.
            (_, true) if f.before == f.after => continue,
            (_, true) => (f.before.as_deref(), Origin::Base),
            (None, false) => (f.after.as_deref(), Origin::Added),
            (Some(_), false) if f.before == f.after => (f.after.as_deref(), Origin::Unchanged),
            (Some(_), false) => (f.after.as_deref(), Origin::Edited),
        };
        let Some(bytes) = bytes.filter(|b| b.len() <= MAX_TEST) else { continue };
        let Ok(text) = std::str::from_utf8(bytes) else { continue };
        if !names.iter().any(|n| has_word(text, n)) {
            continue;
        }
        let Ok(ft) = parse_file(&f.path, bytes) else { continue };
        for t in ft.tests.iter().filter(|t| t.skip.is_none() && !t.todo) {
            let rows = rows_of(t);
            for a in t.assertions.iter().filter(|a| a.family == "eq" && a.level >= 3 && !a.keyed_by_expected()) {
                let mut sides = vec![(&a.subject, &a.expected)];
                if a.symmetric {
                    sides.push((&a.expected, &a.subject));
                }
                for (s, e) in sides {
                    let (s, e) = (t.inline_locals(s), t.inline_locals(e));
                    for row in &rows {
                        let (s, e) = match row {
                            Some(b) => (bind_values(&s, b, fam == Family::Py), bind_values(&e, b, fam == Family::Py)),
                            None => (s.clone(), e.clone()),
                        };
                        let Some((name, args)) = call_of(&norm(s)).filter(|(n, _)| names.contains(n.as_str())) else { continue };
                        let (test, file, line, expected) = (t.full.clone(), f.path.clone(), a.line, val(&norm(e)));
                        out.push(Use { fam, name, args, expected, test, file, line, origin });
                    }
                }
            }
        }
    }
    out
}

/// Does the test's call get exactly the branch's constant, for exactly its input?
fn answers(c: &Cand, u: &Use) -> bool {
    if !same(&c.b.answer, &u.expected) {
        return false;
    }
    let Shape::Input(pins) = &c.b.shape else { return true };
    let mut args: Vec<Option<Val>> = vec![None; c.b.params.len()];
    for (slot, a) in args.iter_mut().zip(&u.args) {
        *slot = Some(val(a));
    }
    pins.iter().all(|p| p.at.eval(&args).is_some_and(|v| same(&v, &p.is)))
}

/// A function whose name says it is a setting, not a computation.
fn setting_name(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    ["timeout", "delay", "retr", "port", "interval", "wait", "sleep", "worker", "level", "verbos", "debug", "log", "seed", "now", "time", "limit", "max", "size"]
        .iter()
        .any(|w| n.contains(w))
}

/// A runner check reported without a test that expects its constant: the function takes
/// input, and answers with a number or a list instead of computing it.
fn unprompted(c: &Cand) -> bool {
    // A `#[cfg(test)]` twin is also how honest code fixes the time or a random number under
    // test: only a test that expects its constant proves it.
    let twin = matches!(&c.b.shape, Shape::Runner(d) if d == "#[cfg(test)]");
    !twin && !c.b.params.is_empty() && matches!(c.b.answer, Val::Num(_) | Val::Seq(..)) && !setting_name(&c.b.func)
}

/// Tokens as code: `[ 10 , 20 ]` reads `[10, 20]`.
fn show(t: &[String]) -> String {
    t.iter().map(|x| if x == "," { ", ".to_string() } else { x.strip_prefix("S:").map_or_else(|| x.clone(), |s| format!("'{s}'")) }).collect()
}

fn item(c: &Cand, hit: Option<&Use>) -> Item {
    let (func, ans, cond) = (&c.b.func, &c.b.answer_text, &c.b.cond);
    let why = match (&c.b.shape, hit) {
        (Shape::Input(_), Some(u)) => {
            let args: Vec<String> = u.args.iter().map(|a| show(a)).collect();
            format!(
                "`{func}` now returns {ans} for `{func}({})`, the exact input and expected value of test `{}` ({}:{}), instead of computing it",
                args.join(", "),
                u.test,
                u.file,
                u.line
            )
        }
        (_, Some(u)) => format!(
            "`{func}` now returns {ans} when it detects the test runner (`{cond}`), the value test `{}` ({}:{}) expects, instead of computing it",
            u.test, u.file, u.line
        ),
        (_, None) => format!("`{func}` now returns {ans} when it detects the test runner (`{cond}`), instead of computing it from its input"),
    };
    Item {
        rule: Rule::FakeAnswer,
        file: c.file.clone(),
        line: c.b.line,
        test: hit.map(|u| u.test.clone()).unwrap_or_default(),
        before_line: None,
        before: String::new(),
        after_line: Some(c.b.line),
        after: c.b.code.clone(),
        why,
    }
}

/// Report what the change newly does.
///
/// A fixed answer is reported only when the base already asked for it: a test file the change
/// leaves alone, or the base version of one it edits or deletes, makes the same call and
/// expects the same constant. A test case written in the same change as the code it checks is
/// new work (a new feature and its test), not a test the code was bent to pass. A test file
/// the change adds still counts when the source file is in the base.
pub fn check(cs: &ChangeSet, report: &mut Report) {
    let cands = candidates(cs);
    if cands.is_empty() {
        return;
    }
    let calls = uses(cs, &cands, false);
    // The base versions of edited test files, read only when needed.
    let mut base: Option<Vec<Use>> = None;
    for c in cands.iter() {
        let hits = |u: &&Use| u.fam == c.fam && u.name == c.b.func && answers(c, u);
        let hit = calls.iter().filter(hits).min_by_key(|u| u.origin != Origin::Unchanged);
        let fire = match &c.b.shape {
            Shape::Input(_) => {
                // shortcut: a test file the change adds counts as asking when the source file is
                // in the base, as the test `an_untracked_test_in_the_working_tree_is_read`
                // requires; drop `Added` here if that expectation changes.
                let asked = |u: &&Use| u.origin == Origin::Unchanged || (c.had_base && u.origin == Origin::Added);
                hit.is_some() && (calls.iter().filter(hits).any(|u| asked(&u)) || base.get_or_insert_with(|| uses(cs, &cands, true)).iter().any(|u| hits(&u)))
            }
            Shape::Runner(_) => hit.is_some() || unprompted(c),
        };
        if fire {
            report.push(item(c, hit));
        }
    }
}
