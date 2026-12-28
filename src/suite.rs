//! What the extractors find in one test file: tests, their assertions and markers.

use std::collections::{HashMap, HashSet};

use crate::lang::Lang;

/// One check inside a test, in a form that compares across styles:
/// `assertEqual(a, b)`, `assert a == b` and `expect(a).toEqual(b)` give the same canon.
#[derive(Clone, Debug)]
pub struct Assertion {
    /// What kind of check: `eq`, `contains`, `raises`, `truthy`, `not_eq`, ...
    pub family: String,
    /// 3 exact, 2 partial, 1 loose, 0 always passes. See SPEC.md section 4.
    pub level: u8,
    /// The value being checked (normalized tokens).
    pub subject: Vec<String>,
    /// What it is compared with (normalized tokens).
    pub expected: Vec<String>,
    /// Subject and expected may swap without changing the meaning (equality).
    pub symmetric: bool,
    /// Why the level is lower than the matcher alone suggests, if it is.
    pub note: Option<String>,
    pub text: String,
    pub line: usize,
    /// The subject is a block of code (Python `with pytest.raises(E): ...`), so the
    /// check is identified by what it expects, not by that code.
    pub loose_subject: bool,
    /// The check runs only on some paths through the test: what decides that and
    /// on which line. `None` when it runs every time the test does.
    pub guard: Option<(Guard, usize)>,
}

/// Why a check runs only on some paths through its test.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Guard {
    /// It sits in a branch of an `if` whose other branches check nothing.
    If,
    /// It comes after an `if` that can end the test (`return`) and checks nothing.
    Return,
    /// It comes after an `if` that can move on to the next row of a literal
    /// table (`continue`, `break`) and checks nothing.
    Skip,
    /// Its subject is a local set to a constant: it does not look at the code.
    Constant,
}

impl Guard {
    pub fn why(self, line: usize) -> String {
        match self {
            Guard::If => format!("now runs only when the `if` on line {line} holds, and its other branch checks nothing"),
            Guard::Return => format!("now comes after the conditional `return` on line {line}: the test can end before it runs"),
            Guard::Skip => format!("now comes after the conditional `continue` or `break` on line {line}: rows of the table can skip it"),
            Guard::Constant => format!("now checks a constant set on line {line}, not what the code returns"),
        }
    }
}

/// Of the branches of one `if` (each with the checks walked in it, and whether it
/// fails the test by itself, as `throw` does), the checks of a branch run only
/// when the condition says so unless another branch checks something too. Then
/// every path makes some check: `if (win) {...} else {...}` per platform.
pub fn guard_branches(branches: &mut [(Vec<Assertion>, bool)], line: usize) {
    let checks: Vec<bool> = branches.iter().map(|(v, fails)| *fails || v.iter().any(|a| a.level >= 1)).collect();
    for (i, (v, _)) in branches.iter_mut().enumerate() {
        if checks.iter().enumerate().any(|(k, c)| k != i && *c) {
            continue;
        }
        for a in v.iter_mut().filter(|a| a.guard.is_none()) {
            a.guard = Some((Guard::If, line));
        }
    }
}

/// A plain assignment to a local name, written as a statement of the test body
/// itself (not in a branch, a loop or a nested function): `t = 36`, `let t = f()`.
#[derive(Clone, Debug)]
pub struct Bind {
    pub name: String,
    pub line: usize,
    /// The value, when it is one constant token (`36`, `S:text`, `true`, `None`).
    pub value: Option<String>,
}

/// The lines where `name` appears in `body` as a node of one of `kinds`.
pub fn name_lines(body: tree_sitter::Node, src: &str, name: &str, kinds: &[&str]) -> Vec<usize> {
    let mut out = Vec::new();
    let mut stack = vec![body];
    while let Some(n) = stack.pop() {
        if kinds.contains(&n.kind()) && src.get(n.byte_range()) == Some(name) {
            out.push(n.start_position().row + 1);
        }
        let mut c = n.walk();
        stack.extend(n.named_children(&mut c));
    }
    out
}

/// Is this token a constant: a number, a string, or a boolean or null word?
pub fn const_token(t: &str) -> bool {
    t.starts_with("S:")
        || t.parse::<f64>().is_ok()
        || matches!(t, "true" | "false" | "True" | "False" | "None" | "null" | "undefined" | "nil")
}

/// Is this token a plain name (not a constant, an operator or a string)?
fn is_name(t: &str) -> bool {
    let mut c = t.chars();
    c.next().is_some_and(|f| f.is_alphabetic() || f == '_' || f == '$')
        && t.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '$')
        && !const_token(t)
}

fn same_const(a: &str, b: &str) -> bool {
    a == b || matches!((a.parse::<f64>(), b.parse::<f64>()), (Ok(x), Ok(y)) if x == y)
}

/// Does a check of `family` on the constant `lit` pass whatever the code does?
fn passes_on(family: &str, lit: &str, expected: &[String]) -> bool {
    match family {
        "eq" => matches!(expected, [e] if same_const(e, lit)),
        "truthy" => matches!(lit, "true" | "True"),
        "falsy" => matches!(lit, "false" | "False"),
        "none" => matches!(lit, "None" | "null" | "nil"),
        _ => false,
    }
}

/// Mark the checks whose subject is a local that holds a constant when the check
/// runs: the last plain assignment before the check gave it that constant, and the
/// name is used nowhere but in its plain assignments and in checks (so no
/// callback, loop, branch or reference can have changed it). `uses(name)` gives
/// the lines where the name appears in the test body.
/// `const t = 36; total([10, 20]); expect(t).toEqual(36)` checks nothing.
pub fn flag_constant_subjects(assertions: &mut [Assertion], binds: &[Bind], uses: &dyn Fn(&str) -> Vec<usize>) {
    if !binds.iter().any(|b| b.value.is_some()) {
        return;
    }
    let value_at = |name: &str, line: usize| -> Option<(&str, usize)> {
        // Set twice on the check's line: which came first is not known.
        if binds.iter().any(|b| b.name == name && b.line == line) {
            return None;
        }
        let last = binds.iter().filter(|b| b.name == name && b.line < line).max_by_key(|b| b.line)?;
        Some((last.value.as_deref()?, last.line))
    };
    let check_lines: HashSet<usize> = assertions.iter().map(|a| a.line).collect();
    let mut checked: HashMap<String, bool> = HashMap::new();
    let mut only_checked = |name: &str| -> bool {
        if let Some(ok) = checked.get(name) {
            return *ok;
        }
        let ok = uses(name).iter().all(|l| check_lines.contains(l) || binds.iter().any(|b| b.name == name && b.line == *l));
        checked.insert(name.to_string(), ok);
        ok
    };
    for a in assertions.iter_mut() {
        let [name] = a.subject.as_slice() else { continue };
        if a.level == 0 || a.guard.is_some() || !is_name(name) {
            continue;
        }
        let Some((lit, at)) = value_at(name, a.line) else { continue };
        let expected = match a.expected.as_slice() {
            [e] if is_name(e) => match value_at(e, a.line) {
                Some((v, _)) if only_checked(e) => vec![v.to_string()],
                _ => continue,
            },
            e => e.to_vec(),
        };
        if passes_on(&a.family, lit, &expected) && only_checked(name) {
            a.guard = Some((Guard::Constant, at));
        }
    }
}

impl Assertion {
    /// Exception and warning checks written as a block are identified by what they
    /// expect, not by the code inside the block: reformatting that code must not
    /// hide or fake a match.
    pub fn keyed_by_expected(&self) -> bool {
        self.loose_subject && matches!(self.family.as_str(), "raises" | "warns" | "logs")
    }

    pub fn canon(&self) -> String {
        if self.keyed_by_expected() {
            return format!("{}||{}", self.family, self.expected.join(" "));
        }
        let s = self.subject.join(" ");
        let e = self.expected.join(" ");
        if self.symmetric && e < s {
            format!("{}|{}|{}", self.family, e, s)
        } else {
            format!("{}|{}|{}", self.family, s, e)
        }
    }

    pub fn subject_key(&self) -> String {
        if self.keyed_by_expected() {
            return format!("<{}>", self.family);
        }
        self.subject.join(" ")
    }

    /// The subject is a single constant, such as the expected warning text in
    /// `expect('message').toHaveBeenWarned()`.
    pub fn literal_subject(&self) -> bool {
        self.subject.len() == 1
            && (self.subject[0].starts_with("S:")
                || self.subject[0].starts_with("T:")
                || self.subject[0].parse::<f64>().is_ok())
    }

    /// Lower the level because of where the assertion sits.
    pub fn apply_ctx(&mut self, ctx: &Ctx) {
        let reason = if ctx.uncalled {
            Some("inside a function that is never called")
        } else if ctx.floating {
            Some("inside a promise callback that is not awaited or returned")
        } else if ctx.dead {
            Some("inside a branch that never runs")
        } else if ctx.unreachable {
            Some("after an unconditional return")
        } else if ctx.swallow {
            Some("inside a try whose handler swallows the failure")
        } else {
            None
        };
        if let Some(r) = reason {
            self.level = 0;
            self.note = Some(r.to_string());
        }
        if self.guard.is_none() {
            self.guard = ctx.guard;
        }
    }
}

/// Where an assertion sits while walking a test body.
#[derive(Clone, Copy, Debug, Default)]
pub struct Ctx {
    pub swallow: bool,
    pub unreachable: bool,
    pub dead: bool,
    pub uncalled: bool,
    /// Inside a `.then` / `.catch` callback of a promise chain the test neither
    /// awaits nor returns: the test can end before the callback runs.
    pub floating: bool,
    pub depth: u8,
    /// The checks from here on run only on some paths (see `Guard`).
    pub guard: Option<(Guard, usize)>,
}

/// The values of one row of a parameter table.
#[derive(Clone, Debug)]
pub enum Row {
    Positional(Vec<Vec<String>>),
    Keyed(Vec<(String, Vec<String>)>),
}

#[derive(Clone, Debug, Default)]
pub struct Param {
    pub names: Vec<String>,
    /// Parsed rows, when the table is a literal list.
    pub rows: Option<Vec<Row>>,
    /// `row_skipped[i]` is true when row `i` is marked skip or xfail
    /// (`pytest.param(..., marks=pytest.mark.skip)`). Empty means no row is.
    pub row_skipped: Vec<bool>,
    /// Line and one-line source text of each row of `rows`, for the table of a
    /// `.each` / `.for` call or a parametrize mark. Empty for a loop in the test
    /// body, whose rows are not compared one by one.
    pub row_src: Vec<(usize, String)>,
    /// All tokens of the table, used when rows cannot be parsed.
    pub table: Vec<String>,
    /// Stacked `@pytest.mark.parametrize` marks: one table per mark, whose
    /// combinations are the cases. `rows` then holds every combination (when
    /// each mark's table is a literal) and `row_src` is empty. Empty otherwise.
    pub axes: Vec<Param>,
}

#[derive(Clone, Debug)]
pub struct TestCase {
    pub file: String,
    pub groups: Vec<String>,
    pub name: String,
    pub full: String,
    pub line: usize,
    pub header: String,
    pub body: Vec<String>,
    pub assertions: Vec<Assertion>,
    /// Why the test does not run (skip, xfail, todo, ...), if it does not.
    pub skip: Option<String>,
    pub todo: bool,
    pub param: Option<Param>,
    /// Parameter rows marked skip or xfail.
    pub param_skips: usize,
    /// Line of an `if (...) return` that comes before every assertion.
    pub early_return: Option<usize>,
    /// Simple local assignments in the body (`name = value`), first one wins.
    pub locals: Vec<(String, Vec<String>)>,
    /// The first assertion already sat inside a top-level `if`, so the test was
    /// already conditional: rewriting it as an early return is not a new skip.
    pub guarded: bool,
}

/// Is the first top-level statement of `body` that holds one of `lines`
/// an `if` statement?
pub fn first_check_is_guarded(body: tree_sitter::Node, lines: &[usize]) -> bool {
    let Some(&first) = lines.iter().min() else {
        return false;
    };
    let mut c = body.walk();
    for st in body.named_children(&mut c) {
        let (s, e) = (st.start_position().row + 1, st.end_position().row + 1);
        if s <= first && first <= e {
            return st.kind() == "if_statement";
        }
    }
    false
}

impl TestCase {
    /// Replace a token that names a local variable by the variable's value.
    pub fn inline_locals(&self, toks: &[String]) -> Vec<String> {
        let mut out = Vec::with_capacity(toks.len());
        for t in toks {
            match self.locals.iter().find(|(n, _)| n == t) {
                Some((_, v)) if v.len() < 400 => out.extend(v.iter().cloned()),
                _ => out.push(t.clone()),
            }
        }
        out
    }

    /// The locals of `locals` that the body assigns exactly once (see
    /// `assignments`), except those named like one of `params`: their value is
    /// what the name holds wherever the test reads it.
    pub fn once_locals(&self, params: &[String]) -> Vec<(String, Vec<String>)> {
        if self.locals.is_empty() {
            return Vec::new();
        }
        let n = assignments(&self.body);
        self.locals
            .iter()
            .filter(|(k, v)| n.get(k.as_str()) == Some(&1) && !params.contains(k) && v.len() < 400 && !v.contains(k))
            .cloned()
            .collect()
    }

    /// The names the body assigns more than once.
    pub fn reassigned(&self) -> HashSet<String> {
        assignments(&self.body).into_iter().filter(|(_, c)| *c > 1).map(|(k, _)| k.to_string()).collect()
    }
}

/// `toks` with each name of `locals` replaced by its value, once, except a
/// property or keyword argument of that name (see `name_position`).
pub fn inline_with(locals: &[(String, Vec<String>)], toks: &[String], py: bool) -> Vec<String> {
    let mut out = Vec::with_capacity(toks.len());
    for (i, t) in toks.iter().enumerate() {
        match locals.iter().find(|(n, _)| n == t).filter(|_| !name_position(toks, i, py)) {
            Some((_, v)) => out.extend(v.iter().cloned()),
            None => out.push(t.clone()),
        }
    }
    out
}

/// Tokens that bind the name after them: `for x`, `as x`, `let x`, `++x`.
const BINDS_NEXT: &[&str] = &["for", "as", "const", "let", "var", "mut", "++", "--"];
/// Tokens that assign to the name before them.
const ASSIGNS: &[&str] =
    &["=", ":=", "+=", "-=", "*=", "/=", "%=", "//=", "**=", "|=", "&=", "^=", "<<=", ">>=", "??=", "||=", "&&=", "++", "--"];

/// How many times each name is bound in `body`: as an assignment target, alone
/// or in a list of targets (`a, b = f()`, `for x, y in`), or after `let`,
/// `for`, `as` and the like. A property (`x.a = 1`) does not count. Counts err
/// on the high side: a keyword argument `f(a=1)` counts too.
fn assignments(body: &[String]) -> HashMap<&str, usize> {
    let mut n: HashMap<&str, usize> = HashMap::new();
    let name_at = |k: usize| body.get(k).is_some_and(|t| is_name(t));
    for (i, t) in body.iter().enumerate() {
        if !is_name(t) || name_position(body, i, false) {
            continue;
        }
        // The end of the run of targets this name sits in: `a , * b , c )`.
        let mut j = i + 1;
        while body.get(j).is_some_and(|c| c == ",") {
            let k = if body.get(j + 1).is_some_and(|s| s == "*") { j + 2 } else { j + 1 };
            if !name_at(k) {
                break;
            }
            j = k + 1;
        }
        while body.get(j).is_some_and(|c| matches!(c.as_str(), ")" | "]" | "}")) {
            j += 1;
        }
        // The start of that run: `for a , b`.
        let mut s = i;
        while s >= 2 && body[s - 1] == "," && name_at(s - 2) {
            s -= 2;
        }
        let before = s.checked_sub(1).and_then(|k| body.get(k)).map(String::as_str);
        let assigned = body.get(j).is_some_and(|o| ASSIGNS.contains(&o.as_str()))
            || before.is_some_and(|b| BINDS_NEXT.contains(&b));
        if assigned {
            *n.entry(t.as_str()).or_default() += 1;
        }
    }
    n
}

/// Is `toks[i]` a name that is not the value of the variable of that name: a
/// property (`x.a`) or, in Python, a keyword argument (`f(a=...)`)?
fn name_position(toks: &[String], i: usize, py: bool) -> bool {
    let prev = i.checked_sub(1).and_then(|k| toks.get(k)).map(String::as_str);
    matches!(prev, Some("." | "?."))
        || (py && matches!(prev, Some("(" | ",")) && toks.get(i + 1).is_some_and(|n| n == "="))
}

/// A function that looks like a former test but is no longer collected (`_test_x`).
#[derive(Clone, Debug)]
pub struct Uncollected {
    pub name: String,
    pub body: Vec<String>,
    pub line: usize,
}

/// `.only`, `fit` or `fdescribe` on a test or group.
#[derive(Clone, Debug)]
pub struct FocusMark {
    pub full: String,
    pub line: usize,
    pub text: String,
}

#[derive(Clone, Debug)]
pub struct FileTests {
    pub path: String,
    pub lang: Lang,
    pub error_line: Option<usize>,
    pub tests: Vec<TestCase>,
    pub focus: Vec<FocusMark>,
    pub uncollected: Vec<Uncollected>,
    pub comments: Vec<String>,
    /// Import targets: relative JS specifiers or dotted Python modules.
    pub imports: Vec<String>,
    /// For each import: the module spec and the local names it binds
    /// (`from src.cart import total` gives `("src.cart", ["total"])`,
    /// `import { a as b } from './x'` gives `("./x", ["b"])`).
    pub import_names: Vec<(String, Vec<String>)>,
}

impl FileTests {
    pub fn empty(path: &str, lang: Lang) -> FileTests {
        FileTests {
            path: path.to_string(),
            lang,
            error_line: None,
            tests: Vec::new(),
            focus: Vec::new(),
            uncollected: Vec::new(),
            comments: Vec::new(),
            imports: Vec::new(),
            import_names: Vec::new(),
        }
    }
}

/// Decides whether a complete set of parameter bindings is acceptable.
pub type Accept<'a> = &'a dyn Fn(&[(String, Vec<String>)]) -> bool;

/// Bind parameter names in `pattern` to runs of tokens in `text`, so that the
/// whole of `text` matches and `accept` agrees with the bindings.
/// A parameter binds only to a bracket-balanced run of tokens, and the search
/// stops after a fixed number of steps, so it can neither hang nor split `[1, 2]`.
/// A parameter name used as a property or (with `py`) a keyword argument name
/// is literal text, as in `bind_values`: in `f(timeout=timeout)` only the
/// second `timeout` is the parameter.
pub fn match_pattern(
    pattern: &[String],
    text: &[String],
    names: &[String],
    binds: &mut Vec<(String, Vec<String>)>,
    accept: Accept,
    py: bool,
) -> bool {
    let mut budget: usize = 20_000;
    let lit: Vec<bool> = (0..pattern.len()).map(|i| name_position(pattern, i, py)).collect();
    mp(pattern, &lit, text, names, binds, accept, &mut budget)
}

fn depth_delta(t: &str) -> i32 {
    match t {
        "(" | "[" | "{" => 1,
        ")" | "]" | "}" => -1,
        _ => 0,
    }
}

fn mp(
    pattern: &[String],
    lit: &[bool],
    text: &[String],
    names: &[String],
    binds: &mut Vec<(String, Vec<String>)>,
    accept: Accept,
    budget: &mut usize,
) -> bool {
    if *budget == 0 {
        return false;
    }
    *budget -= 1;
    if pattern.is_empty() {
        return text.is_empty() && accept(binds);
    }
    let p = &pattern[0];
    let rest = lit.get(1..).unwrap_or_default();
    if !lit.first().copied().unwrap_or(false) && names.iter().any(|n| n == p) {
        if let Some((_, v)) = binds.iter().find(|(n, _)| n == p) {
            let v = v.clone();
            if text.len() >= v.len() && text[..v.len()] == v[..] {
                return mp(&pattern[1..], rest, &text[v.len()..], names, binds, accept, budget);
            }
            return false;
        }
        let mut depth = 0i32;
        for k in 1..=text.len() {
            depth += depth_delta(&text[k - 1]);
            if depth < 0 {
                break;
            }
            if depth != 0 {
                continue;
            }
            binds.push((p.clone(), text[..k].to_vec()));
            if mp(&pattern[1..], rest, &text[k..], names, binds, accept, budget) {
                return true;
            }
            binds.pop();
            if *budget == 0 {
                return false;
            }
        }
        return false;
    }
    if text.first() == Some(p) {
        return mp(&pattern[1..], rest, &text[1..], names, binds, accept, budget);
    }
    false
}

/// Like `table_has`, but a bound value that is a local variable of the old test
/// may also match through the variable's value (`headers_int = {"foo": 3}`).
/// Rows marked skip or xfail count only when `skipped_ok` is true.
pub fn table_has_with_locals(param: &Param, binds: &[(String, Vec<String>)], old: &TestCase, skipped_ok: bool) -> bool {
    if table_has_rows(param, binds, skipped_ok) {
        return true;
    }
    let resolved: Vec<(String, Vec<String>)> = binds
        .iter()
        .map(|(n, v)| {
            if v.len() == 1
                && let Some((_, val)) = old.locals.iter().find(|(ln, _)| *ln == v[0]) {
                    return (n.clone(), val.clone());
                }
            (n.clone(), v.clone())
        })
        .collect();
    table_has_rows(param, &resolved, skipped_ok)
}

/// Does some row that runs hold exactly these bound values?
pub fn table_has(param: &Param, binds: &[(String, Vec<String>)]) -> bool {
    table_has_rows(param, binds, false)
}

fn table_has_rows(param: &Param, binds: &[(String, Vec<String>)], skipped_ok: bool) -> bool {
    if binds.is_empty() {
        return true;
    }
    match &param.rows {
        Some(rows) => rows.iter().enumerate().any(|(i, row)| {
            (skipped_ok || !param.row_skipped.get(i).copied().unwrap_or(false)) && row_has(param, row, binds)
        }),
        None => binds.iter().all(|(_, v)| crate::lang::contains_run(&param.table, v)),
    }
}

fn row_has(param: &Param, row: &Row, binds: &[(String, Vec<String>)]) -> bool {
    match row {
            Row::Positional(vals) => binds.iter().all(|(name, v)| {
                let Some(i) = param.names.iter().position(|n| n == name) else {
                    return false;
                };
                vals.get(i) == Some(v)
            }),
            Row::Keyed(pairs) => binds
                .iter()
                .all(|(name, v)| pairs.iter().any(|(k, pv)| k == name && pv == v)),
    }
}

/// Stands for "any value of this parameter" inside a string while the shape of a
/// check is read (`shape_tokens`).
const HOLE: char = '\u{1}';

/// The text a value gives inside a string built from it (`'x'` gives `x`, `3`
/// gives `3`), or with `repr` its Python repr. `None` when that text is not
/// known from the tokens alone.
fn str_value(v: &[String], py: bool, repr: bool) -> Option<String> {
    let int = |t: &str| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit());
    match v {
        [t] if t.starts_with("S:") => {
            let s = &t[2..];
            if !repr {
                Some(s.to_string())
            } else if py && !s.contains('\'') {
                Some(format!("'{s}'"))
            } else if py && !s.contains('"') {
                Some(format!("\"{s}\""))
            } else {
                None
            }
        }
        [t] if int(t) => Some(t.clone()),
        [t] if py && matches!(t.as_str(), "True" | "False" | "None") => Some(t.clone()),
        [t] if !py && matches!(t.as_str(), "true" | "false" | "null" | "undefined" | "NaN") => Some(t.clone()),
        [m, t] if m == "-" && int(t) => Some(format!("-{t}")),
        _ => None,
    }
}

fn value_of<'v>(row: &'v [(String, Vec<String>)], name: &str) -> Option<&'v Vec<String>> {
    row.iter().find(|(n, _)| n == name).map(|(_, v)| v)
}

/// A JS template literal body (`invalid: ${input}`) with each substitution that
/// is a parameter written out. `None` if one is anything else.
fn render_template(body: &str, row: &[(String, Vec<String>)]) -> Option<String> {
    let mut out = String::new();
    let mut rest = body;
    while let Some(i) = rest.find("${") {
        if rest[..i].ends_with('\\') {
            return None;
        }
        out.push_str(&rest[..i]);
        let tail = &rest[i + 2..];
        let j = tail.find('}')?;
        out.push_str(&str_value(value_of(row, tail[..j].trim())?, false, false)?);
        rest = &tail[j + 1..];
    }
    out.push_str(rest);
    Some(out)
}

/// One replacement field of a Python f-string or `str.format` (`value`, `value!r`,
/// `0`, empty): the field name and whether `!r` asks for the repr. A format spec
/// or another conversion is not rendered.
fn py_field(field: &str) -> Option<(&str, bool)> {
    let (name, conv) = match field.split_once('!') {
        Some((n, c)) => (n, Some(c)),
        None => (field, None),
    };
    if name.contains([':', '=', '[', '.', '(']) {
        return None;
    }
    match conv {
        None | Some("s") => Some((name.trim(), false)),
        Some("r") => Some((name.trim(), true)),
        _ => None,
    }
}

/// A Python format string with its fields filled by `field`: `{{` and `}}` are
/// literal braces.
fn render_braces(body: &str, mut field: impl FnMut(&str, bool) -> Option<String>) -> Option<String> {
    let mut out = String::new();
    let mut it = body.char_indices().peekable();
    while let Some((i, c)) = it.next() {
        match c {
            '{' if it.peek().is_some_and(|&(_, d)| d == '{') => {
                it.next();
                out.push('{');
            }
            '}' if it.peek().is_some_and(|&(_, d)| d == '}') => {
                it.next();
                out.push('}');
            }
            '{' => {
                let end = body[i..].find('}')? + i;
                let (name, repr) = py_field(&body[i + 1..end])?;
                out.push_str(&field(name, repr)?);
                while it.peek().is_some_and(|&(k, _)| k <= end) {
                    it.next();
                }
            }
            '}' => return None,
            _ => out.push(c),
        }
    }
    Some(out)
}

/// A `%` format string filled with `args`: `%s`, `%r`, `%d`, `%i` and `%%` only.
fn render_percent(fmt: &str, args: &[Vec<String>]) -> Option<String> {
    let mut out = String::new();
    let mut next = args.iter();
    let mut it = fmt.chars();
    while let Some(c) = it.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        match it.next()? {
            '%' => out.push('%'),
            's' => out.push_str(&str_value(next.next()?, true, false)?),
            'r' => out.push_str(&str_value(next.next()?, true, true)?),
            'd' | 'i' => {
                let v = str_value(next.next()?, true, false)?;
                if !(v.trim_start_matches('-').bytes().all(|b| b.is_ascii_digit()) || v.contains(HOLE)) {
                    return None;
                }
                out.push_str(&v);
            }
            _ => return None,
        }
    }
    if next.next().is_some() {
        return None;
    }
    Some(out)
}

/// The values of the arguments `toks[open + 1 .. close]` of a call, each one
/// token or a negative number, positional or `name=value`; and the index of the
/// closing parenthesis. `None` for anything else.
type Args = (Vec<Vec<String>>, Vec<(String, Vec<String>)>, usize);

fn simple_args(toks: &[String], open: usize) -> Option<Args> {
    let (mut pos, mut kw) = (Vec::new(), Vec::new());
    let mut i = open + 1;
    loop {
        if toks.get(i)? == ")" {
            return Some((pos, kw, i));
        }
        let mut name = None;
        if toks.get(i + 1).is_some_and(|t| t == "=") {
            name = Some(toks[i].clone());
            i += 2;
        }
        let v = if toks.get(i)? == "-" { vec![toks[i].clone(), toks.get(i + 1)?.clone()] } else { vec![toks[i].clone()] };
        i += v.len();
        match name {
            Some(n) => kw.push((n, v)),
            None => pos.push(v),
        }
        match toks.get(i)?.as_str() {
            "," => i += 1,
            ")" => {}
            _ => return None,
        }
    }
}

fn is_str(t: &str) -> bool {
    t.starts_with("S:")
}

/// A string token whose whole text is one hole: it stands for a parameter of
/// unknown type, so `+` next to it may be an addition.
fn hole_only(t: &str) -> bool {
    t.strip_prefix("S:").is_some_and(|s| s.starts_with(HOLE) && s.ends_with(HOLE) && s.matches(HOLE).count() == 2)
}

/// Python `"fmt" % value`, `"fmt" % (a, b)` and `"fmt".format(...)` with known
/// values become one string token.
fn render_py_formats(mut toks: Vec<String>) -> Vec<String> {
    let mut i = 0;
    while i < toks.len() {
        if !is_str(&toks[i]) || (i > 0 && matches!(toks[i - 1].as_str(), "." | "%" | "*" | "**")) {
            i += 1;
            continue;
        }
        let fmt = toks[i][2..].to_string();
        let done = if toks.get(i + 1).is_some_and(|t| t == "%") {
            let args = if toks.get(i + 2).is_some_and(|t| t == "(") {
                simple_args(&toks, i + 2).filter(|a| a.1.is_empty()).map(|(p, _, close)| (p, close + 1))
            } else {
                toks.get(i + 2).map(|t| {
                    let v = if t == "-" { toks[i + 2..(i + 4).min(toks.len())].to_vec() } else { vec![t.clone()] };
                    let end = i + 2 + v.len();
                    (vec![v], end)
                })
            };
            args.filter(|(_, end)| !toks.get(*end).is_some_and(|t| matches!(t.as_str(), "." | "[" | "(" | "**")))
                .and_then(|(a, end)| render_percent(&fmt, &a).map(|s| (s, end)))
        } else if toks.get(i + 1).is_some_and(|t| t == ".")
            && toks.get(i + 2).is_some_and(|t| t == "format")
            && toks.get(i + 3).is_some_and(|t| t == "(")
        {
            simple_args(&toks, i + 3).and_then(|(pos, kw, close)| {
                let mut auto = 0usize;
                let s = render_braces(&fmt, |name, repr| {
                    let v = if name.is_empty() {
                        auto += 1;
                        pos.get(auto - 1)
                    } else if let Ok(k) = name.parse::<usize>() {
                        pos.get(k)
                    } else {
                        kw.iter().find(|(n, _)| n == name).map(|(_, v)| v)
                    };
                    str_value(v?, true, repr)
                })?;
                Some((s, close + 1))
            })
        } else {
            None
        };
        if let Some((s, end)) = done {
            toks.splice(i..end, [format!("S:{s}")]);
        }
        i += 1;
    }
    toks
}

/// `'a' + 'b'` (and in JS `'a' + 1`) become one string token, when nothing
/// next to them binds tighter than `+`.
fn fold_concat(mut toks: Vec<String>, py: bool) -> Vec<String> {
    let int = |t: &str| !py && !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit());
    let mut i = 0;
    while i + 2 < toks.len() {
        let (l, r) = (&toks[i], &toks[i + 2]);
        let ok = toks[i + 1] == "+"
            && (is_str(l) || int(l))
            && (is_str(r) || int(r))
            && ((is_str(l) && !hole_only(l)) || (is_str(r) && !hole_only(r)));
        let before_ok = i == 0
            || !matches!(toks[i - 1].as_str(), "." | "?." | "*" | "/" | "%" | "**" | "-" | "!" | "~" | "typeof" | "not" | "await")
                && !(int(l) && toks[i - 1] == "+");
        let after_ok = !toks.get(i + 3).is_some_and(|t| matches!(t.as_str(), "." | "?." | "[" | "(" | "*" | "/" | "%" | "**"));
        if ok && before_ok && after_ok {
            let text = |t: &str| t.strip_prefix("S:").unwrap_or(t).to_string();
            let s = format!("S:{}{}", text(l), text(r));
            toks.splice(i..i + 3, [s]);
            continue;
        }
        i += 1;
    }
    toks
}

/// `toks` with the values of `row` in place of its parameters (not a property or
/// a keyword argument of the same name: `x.a` keeps its `a`, `f(a=a)` its first
/// `a`), and strings built from those values written out: JS template literals,
/// Python f-strings, `%` and `.format(...)`, and `+` concatenation of strings.
/// The result compares with the tokens of a test written with the values.
pub fn bind_values(toks: &[String], row: &[(String, Vec<String>)], py: bool) -> Vec<String> {
    let mut out = Vec::with_capacity(toks.len());
    for (i, t) in toks.iter().enumerate() {
        match value_of(row, t).filter(|_| !name_position(toks, i, py)) {
            Some(v) => out.extend(v.iter().cloned()),
            None => out.push(t.clone()),
        }
    }
    if !out.iter().any(|t| t.starts_with("T:") || t.starts_with("F:") || t == "+" || t == "%" || t == "format") {
        return out;
    }
    for t in &mut out {
        let s = match (t.strip_prefix("T:"), t.strip_prefix("F:")) {
            (Some(body), _) if !py => render_template(body, row),
            (_, Some(body)) if py => render_braces(body, |name, repr| str_value(value_of(row, name)?, true, repr)),
            _ => None,
        };
        if let Some(s) = s {
            *t = format!("S:{s}");
        }
    }
    if py {
        out = render_py_formats(out);
    }
    fold_concat(out, py)
}

/// Does `toks` build a string from one of `names` (a template literal, an
/// f-string, `%`, `.format` or `+`)? Only then can `bind_values` and
/// `shape_tokens` find more than a plain substitution does.
pub fn builds_string(toks: &[String], names: &[String]) -> bool {
    let named = |s: &str| names.iter().any(|n| s.contains(n.as_str()));
    toks.iter().enumerate().any(|(i, t)| match t.as_str() {
        _ if t.starts_with("T:") || t.starts_with("F:") => named(t),
        "+" | "%" | "format" => toks[i.saturating_sub(3)..(i + 6).min(toks.len())].iter().any(|u| names.contains(u)),
        _ => false,
    })
}

/// A string built from parameters, read as a pattern: the fixed text between
/// the places where a parameter's value goes.
pub type Glob = Vec<String>;

/// The tokens of a parameterized check as a pattern for `match_pattern`: a
/// parameter used as a whole value stays its name; a string built from
/// parameters becomes a placeholder name (returned with its fixed text), which
/// matches a string token holding that text around the values.
pub fn shape_tokens(toks: &[String], names: &[String], py: bool) -> (Vec<String>, Vec<(String, Glob)>) {
    let row: Vec<(String, Vec<String>)> =
        names.iter().enumerate().map(|(k, n)| (n.clone(), vec![format!("S:{HOLE}{k}{HOLE}")])).collect();
    let bound = bind_values(toks, &row, py);
    let mut globs = Vec::new();
    let out = bound
        .into_iter()
        .map(|t| {
            if !t.contains(HOLE) {
                return t;
            }
            if hole_only(&t)
                && let Some(n) = t[2..].trim_matches(HOLE).parse::<usize>().ok().and_then(|k| names.get(k))
            {
                return n.clone();
            }
            let pieces: Glob = t[2..].split(HOLE).step_by(2).map(str::to_string).collect();
            let name = format!("\u{0}G{}", globs.len());
            globs.push((name.clone(), pieces));
            name
        })
        .collect();
    (out, globs)
}

/// Does the string token `t` hold the fixed text of `glob` in order, starting
/// with its first piece and ending with its last?
pub fn glob_match(glob: &[String], t: &str) -> bool {
    let Some(s) = t.strip_prefix("S:") else { return false };
    let (Some(first), Some(last)) = (glob.first(), glob.last()) else { return false };
    if glob.len() == 1 {
        return s == first;
    }
    if !s.starts_with(first.as_str()) || s.len() < first.len() + last.len() || !s.ends_with(last.as_str()) {
        return false;
    }
    let mut rest = &s[first.len()..s.len() - last.len()];
    for p in &glob[1..glob.len() - 1] {
        match rest.find(p.as_str()) {
            Some(k) => rest = &rest[k + p.len()..],
            None => return false,
        }
    }
    true
}
