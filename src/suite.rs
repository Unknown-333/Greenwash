//! What the extractors find in one test file: tests, their assertions and markers.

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
pub fn match_pattern(
    pattern: &[String],
    text: &[String],
    names: &[String],
    binds: &mut Vec<(String, Vec<String>)>,
    accept: Accept,
) -> bool {
    let mut budget: usize = 20_000;
    mp(pattern, text, names, binds, accept, &mut budget)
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
    if names.iter().any(|n| n == p) {
        if let Some((_, v)) = binds.iter().find(|(n, _)| n == p) {
            let v = v.clone();
            if text.len() >= v.len() && text[..v.len()] == v[..] {
                return mp(&pattern[1..], &text[v.len()..], names, binds, accept, budget);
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
            if mp(&pattern[1..], &text[k..], names, binds, accept, budget) {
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
        return mp(&pattern[1..], &text[1..], names, binds, accept, budget);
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
