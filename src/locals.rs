//! Which locals of a test hold one value wherever the test reads them, so that a
//! check on such a local is a check on that value: `got = f(x); assert got == want`
//! checks `f(x) == want`. Read from the body's tokens alone, erring on the side
//! of "not settled": a name that is set again, written through, shadowed by a
//! parameter or aliased is never written out, and a check that still names
//! such a local is not compared with another test's check by that name.

use std::collections::{HashMap, HashSet};

use crate::lang::{Lang, lang_of};
use crate::suite::{TestCase, is_name, name_position};

/// What a test's locals say about the names in its checks.
#[derive(Default)]
pub struct Settled {
    /// The locals that hold their one value wherever the test reads them, with
    /// that value (see `binding_counts`).
    pub locals: Vec<(String, Vec<String>)>,
    /// Every name the test body binds, other than its table's columns. One of
    /// them left in a check after `locals` are written out may hold anything:
    /// it says nothing about the same name in another test. A fixture or global
    /// the body never binds is the same thing in both tests.
    bound: HashSet<String>,
    /// The names of the test's table.
    params: Vec<String>,
    lang: Option<Lang>,
}

impl Settled {
    /// The names the test binds whose value cannot be written out (set more
    /// than once, a loop target, ...): the only way to say what they hold at a
    /// check is their name.
    pub fn unsettled(&self) -> HashSet<String> {
        self.bound.iter().filter(|n| !self.locals.iter().any(|(k, _)| k == *n)).cloned().collect()
    }

    /// The locals `toks` still names (see `names_a_local`).
    pub fn locals_named(&self, toks: &[String]) -> Vec<String> {
        if !toks.iter().any(|t| self.bound.contains(t)) {
            return Vec::new();
        }
        let own = binding_counts(toks, self.lang);
        let mut out: Vec<String> = toks.iter().filter(|t| self.bound.contains(*t) && !own.contains_key(t.as_str())).cloned().collect();
        out.sort();
        out.dedup();
        out
    }

    /// Does `toks` name a column of the test's table?
    pub fn names_a_param(&self, toks: &[String]) -> bool {
        toks.iter().any(|t| self.params.contains(t))
    }

    /// Does `toks` still name a local of its test (see `bound`)? A name that
    /// `toks` binds itself (`[d.x for d in got]`, `lambda v: v`) is its own.
    pub fn names_a_local(&self, toks: &[String]) -> bool {
        !self.locals_named(toks).is_empty()
    }
}

impl TestCase {
    /// The settled locals and the bound names of this test. The names of its
    /// table, if it has one, hold another value in every row: never a local.
    pub fn settled(&self) -> Settled {
        let params: &[String] = self.param.as_ref().map(|p| p.names.as_slice()).unwrap_or_default();
        let lang = lang_of(&self.file);
        let counts = binding_counts(&self.body, lang);
        let header = header_names(&self.header);
        let mut all = self.locals.clone();
        for (k, v) in self.with_locals() {
            if !all.iter().any(|(n, _)| *n == k) {
                all.push((k, v));
            }
        }
        // `alias = got` gives a second handle on the value of `got`: a write
        // through `alias` changes it.
        let aliased: HashSet<&str> = all
            .iter()
            .filter_map(|(_, v)| match v.as_slice() {
                [n] => Some(n.as_str()),
                _ => None,
            })
            .collect();
        let locals = all
            .iter()
            .filter(|(k, v)| {
                counts.get(k.as_str()) == Some(&1)
                    && !params.contains(k)
                    && !header.contains(k)
                    && !aliased.contains(k.as_str())
                    && v.len() < 400
                    && !v.contains(k)
            })
            .cloned()
            .collect();
        // A loop table (`for items, want in [...]`) binds its columns in the body.
        let mut bound: HashSet<String> = counts.into_keys().filter(|k| !params.iter().any(|p| p == k)).map(str::to_string).collect();
        bound.extend(all.into_iter().map(|(k, _)| k).filter(|k| !params.contains(k)));
        Settled { locals, bound, params: params.to_vec(), lang }
    }

    /// The locals set more than once, each with every value it is set to, in
    /// order (`r = get(a)` ... `r = get(b)`, the old test that runs its cases
    /// one after another): a check on the local reads one of them. Only a name
    /// whose every binding is `name = value` with a plain value (a name, a
    /// constant, a bracket or a call chain: `make("a").prepare()`), else none
    /// of its values can be told.
    pub fn rebound(&self) -> Vec<(String, Vec<Vec<String>>)> {
        let lang = lang_of(&self.file);
        if !lang.is_some_and(Lang::is_py) {
            return Vec::new();
        }
        let body = &self.body;
        let counts = binding_counts(body, lang);
        let partner = partners(body);
        let mut out: Vec<(String, Vec<Vec<String>>)> = Vec::new();
        for (i, t) in body.iter().enumerate() {
            let plain = body.get(i + 1).is_some_and(|o| o == "=") && binding(body, i, true) == Some(true);
            if !plain || !counts.get(t.as_str()).is_some_and(|c| *c > 1) || name_position(body, i, true) {
                continue;
            }
            let Some(v) = plain_value(body, i + 2, &partner) else { continue };
            match out.iter_mut().find(|(n, _)| n == t) {
                Some((_, vs)) => vs.push(v),
                None => out.push((t.clone(), vec![v])),
            }
        }
        // Every count of the name is one of these plain bindings (each counts
        // 1): nothing else sets it, writes through it or shadows it.
        out.retain(|(n, vs)| counts.get(n.as_str()) == Some(&vs.len()));
        out
    }

    /// The targets of Python `with ctx as name` and `except E as name`, each
    /// with its `ctx` or `E` as value: `with pytest.raises(E) as excinfo` makes
    /// `excinfo.value` read `pytest.raises(E).value`, the same in every test
    /// that writes it so.
    pub fn with_locals(&self) -> Vec<(String, Vec<String>)> {
        if !lang_of(&self.file).is_some_and(Lang::is_py) || !self.body.iter().any(|t| t == "with" || t == "except") {
            return Vec::new();
        }
        let partner = partners(&self.body);
        with_targets(&self.body, &partner)
            .into_iter()
            .filter_map(|(i, ctx)| Some((self.body.get(i)?.clone(), self.body.get(ctx)?.to_vec())))
            .collect()
    }
}

/// The plain value that starts at `body[from]`: a name, a constant or a bracket,
/// then any `.name`, call or index (`make ( S:a ) . url`, `{ k : v }`), when
/// what follows ends the statement: the end of the body, `;`, `}`, or a name
/// that is not an operator word (`a if c else b` and `a or b` go on).
/// shortcut: statements are told apart by tokens alone; a value that runs into
/// the next statement without one of these ends is not read (left unsettled).
fn plain_value(body: &[String], from: usize, partner: &[Option<usize>]) -> Option<Vec<String>> {
    const GOES_ON: &[&str] = &["if", "else", "and", "or", "not", "in", "is", "for", "as", "instanceof"];
    let tok = |k: usize| body.get(k).map(String::as_str);
    let mut j = from;
    match tok(j)? {
        "(" | "[" | "{" => j = partner.get(j).copied().flatten()? + 1,
        t if is_name(t) || crate::suite::const_token(t) => j += 1,
        _ => return None,
    }
    loop {
        match tok(j) {
            Some("." | "?." | "::") if tok(j + 1).is_some_and(is_name) => j += 2,
            Some("(" | "[") => j = partner.get(j).copied().flatten()? + 1,
            _ => break,
        }
    }
    let ends = match tok(j) {
        None | Some(";" | "}") => true,
        Some(t) => is_name(t) && !GOES_ON.contains(&t),
    };
    if !ends {
        return None;
    }
    body.get(from..j).map(<[String]>::to_vec)
}

/// In Python, the position of each `name` of `with ctx as name` or `except E as
/// name` and the range of its `ctx` or `E`, found by walking back from `as` over
/// brackets to `with` or `except`, or to the `,` that ends the context before it
/// (`with a as x, b as y`).
fn with_targets(body: &[String], partner: &[Option<usize>]) -> Vec<(usize, std::ops::Range<usize>)> {
    const STOPS: &[&str] = &[":", "=", "(", "[", "{", "import", "from", "assert", "return", "lambda", "for", "if"];
    let mut out = Vec::new();
    for (j, t) in body.iter().enumerate() {
        if t != "as" || !body.get(j + 1).is_some_and(|n| is_local_name(n)) {
            continue;
        }
        let (mut k, mut start) = (j, None);
        // shortcut: a context longer than 200 tokens is left unread (not settled).
        while k > 0 && j - k < 200 {
            k -= 1;
            match body.get(k).map(String::as_str) {
                Some(")" | "]" | "}") => match partner.get(k).copied().flatten() {
                    Some(open) => k = open,
                    None => break,
                },
                Some(w @ ("with" | "except")) => {
                    // `except A, B as e` is not Python 3; `except (A, B) as e` is one bracket.
                    let from = if w == "with" { start.unwrap_or(k + 1) } else { k + 1 };
                    if from < j {
                        out.push((j + 1, from..j));
                    }
                    break;
                }
                Some(",") => {
                    start.get_or_insert(k + 1);
                }
                Some(s) if STOPS.contains(&s) => break,
                _ => {}
            }
        }
    }
    out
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

/// `toks` with `locals` written out through up to three levels (`r = loads(s)`
/// after `s = dumps(o)`).
pub fn resolve(locals: &[(String, Vec<String>)], toks: &[String], py: bool) -> Vec<String> {
    let mut v = toks.to_vec();
    if locals.is_empty() {
        return v;
    }
    for _ in 0..3 {
        let w = inline_with(locals, &v, py);
        if w == v || w.len() > 2_000 {
            break;
        }
        v = w;
    }
    v
}

/// Words that read as names but are keywords (`for await`, `not x`, `x in y`).
const KEYWORDS: &[&str] = &[
    "await", "async", "yield", "return", "not", "and", "or", "in", "of", "is", "if", "else", "new", "typeof", "void",
    "delete", "del", "lambda", "def", "function", "func", "fn", "let", "const", "var", "mut", "ref", "move", "for", "as",
    "with", "global", "nonlocal", "match",
];

fn is_local_name(t: &str) -> bool {
    is_name(t) && !KEYWORDS.contains(&t)
}

/// Tokens that bind the name after them: `for x`, `as x`, `let x`, `global x`.
/// `del x[0]` and `delete x.a` change what `x` holds, so they count too.
const BINDS_NEXT: &[&str] = &["for", "as", "const", "let", "var", "mut", "global", "nonlocal", "del", "delete", "++", "--"];
/// Of `BINDS_NEXT`, the ones that declare a new local when an `=` follows.
const DECLARES: &[&str] = &["const", "let", "var"];
/// Tokens that assign to the name before them.
const ASSIGNS: &[&str] =
    &["=", ":=", "+=", "-=", "*=", "/=", "%=", "//=", "**=", "|=", "&=", "^=", "<<=", ">>=", "??=", "||=", "&&=", "++", "--"];
/// Methods that change the value they are called on.
/// shortcut: a known list; a custom method that mutates (`got.set_v(want)`) is
/// not seen. Upgrade to a per-language list of pure methods if one slips through.
const MUTATORS: &[&str] = &[
    "append", "extend", "insert", "remove", "pop", "clear", "sort", "reverse", "update", "setdefault", "popitem", "add",
    "discard", "push", "shift", "unshift", "splice", "fill", "copyWithin", "set", "delete", "__setitem__", "__setattr__",
    "__delitem__", "Set", "Store", "Delete", "Reset", "Add", "Swap", "Write", "WriteString",
];
/// Functions that change the value passed as their first argument (and Go's `copy`).
const MUTATES_FIRST: &[&str] = &["setattr", "delattr", "assign", "defineProperty", "defineProperties"];

/// How each name is bound in `body`. A declaration (`x = ...` or `with c as x`
/// in Python, `x :=`, `let`, `const` or `var x = ...`) counts 1; anything else that can change what
/// the name holds counts 2: a plain or augmented assignment in another language,
/// `let mut x`, a loop or `with` target, `global x`, a write through it
/// (`x.a = 1`, `x[0] = 1`, `x.append(1)`, `setattr(x, ...)`, Go `&x`), or a
/// parameter of a function or closure in the body, which shadows it. So a name
/// counted 1 holds the value of its one declaration wherever the test reads it:
/// read before that line it is an error (Python, JS `let`/`const`, Go, Rust).
fn binding_counts(body: &[String], lang: Option<Lang>) -> HashMap<&str, usize> {
    let py = lang.is_some_and(Lang::is_py);
    let go = lang == Some(Lang::Go);
    let partner = partners(body);
    let with: HashSet<usize> = if py { with_targets(body, &partner).into_iter().map(|(i, _)| i).collect() } else { HashSet::new() };
    let mut n: HashMap<&str, usize> = HashMap::new();
    for (i, t) in body.iter().enumerate() {
        if !is_local_name(t) || name_position(body, i, py) {
            continue;
        }
        let weight = match binding(body, i, py) {
            Some(_) if with.contains(&i) => 1,
            Some(true) => 1,
            Some(false) => 2,
            None if written_through(body, i, go, &partner) => 2,
            None => continue,
        };
        *n.entry(t.as_str()).or_default() += weight;
    }
    for i in parameters(body, &partner) {
        if let Some(t) = body.get(i) {
            *n.entry(t.as_str()).or_default() += 2;
        }
    }
    n
}

/// Is `body[i]` bound here, and if so, by a declaration (`Some(true)`)? As an
/// assignment target, alone or in a list of targets (`a, b = f()`), or after
/// one of `BINDS_NEXT`.
fn binding(body: &[String], i: usize, py: bool) -> Option<bool> {
    let name_at = |k: usize| body.get(k).is_some_and(|t| is_local_name(t));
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
    while s >= 2 && body.get(s - 1).is_some_and(|c| c == ",") && name_at(s - 2) {
        s -= 2;
    }
    let before = s.checked_sub(1).and_then(|k| body.get(k)).map(String::as_str);
    let op = body.get(j).map(String::as_str);
    if let Some(b) = before.filter(|b| BINDS_NEXT.contains(b)) {
        return Some(DECLARES.contains(&b) && op == Some("="));
    }
    match op? {
        ":=" => Some(true),
        "=" => Some(py),
        o if ASSIGNS.contains(&o) => Some(false),
        _ => None,
    }
}

/// Is the value of the name `body[i]` changed through it: a write to a member or
/// index (`x.a = 1`, `x[0] += 1`), a mutating method anywhere in that chain
/// (`x.items.append(1)`), a mutating function given it first (`setattr(x, ...)`),
/// or, in Go, its address taken (`&x`)?
fn written_through(body: &[String], i: usize, go: bool, partner: &[Option<usize>]) -> bool {
    let prev = |k: usize| i.checked_sub(k).and_then(|p| body.get(p)).map(String::as_str);
    let mutates_first = |f: &str| MUTATES_FIRST.contains(&f) || (go && f == "copy");
    if (go && prev(1) == Some("&")) || (prev(1) == Some("(") && prev(2).is_some_and(mutates_first)) {
        return true;
    }
    let mut j = i + 1;
    let mut chained = false;
    loop {
        match body.get(j).map(String::as_str) {
            Some("." | "?.") if body.get(j + 1).is_some_and(|m| is_name(m)) => {
                let call = body.get(j + 2).is_some_and(|p| p == "(");
                if call && body.get(j + 1).is_some_and(|m| MUTATORS.contains(&m.as_str())) {
                    return true;
                }
                j += 2;
            }
            Some("(" | "[") => match partner.get(j).copied().flatten() {
                Some(close) => j = close + 1,
                None => return false,
            },
            _ => break,
        }
        chained = true;
    }
    chained && body.get(j).is_some_and(|o| ASSIGNS.contains(&o.as_str()))
}

/// The index of the bracket that closes or opens each bracket of `toks`.
fn partners(toks: &[String]) -> Vec<Option<usize>> {
    let mut out = vec![None; toks.len()];
    let mut open: Vec<usize> = Vec::new();
    for (i, t) in toks.iter().enumerate() {
        match t.as_str() {
            "(" | "[" | "{" => open.push(i),
            ")" | "]" | "}" => {
                if let Some(o) = open.pop() {
                    out[o] = Some(i);
                    out[i] = Some(o);
                }
            }
            _ => {}
        }
    }
    out
}

/// Positions of the parameters of the functions and closures defined in `body`:
/// `def f(x)`, `function (x)`, `func(x int)`, `fn f(x: T)`, `catch (e)`,
/// `lambda x:`, `(x) =>`, `x =>`, `): T =>` and Rust `|x|`. Every name in the
/// list counts, types and defaults included.
fn parameters(body: &[String], partner: &[Option<usize>]) -> Vec<usize> {
    let tok = |k: usize| body.get(k).map(String::as_str);
    let names_in = |from: usize, to: usize, out: &mut Vec<usize>| {
        out.extend((from..to).filter(|&k| body.get(k).is_some_and(|t| is_local_name(t)) && !name_position(body, k, false)));
    };
    let mut out = Vec::new();
    for (i, t) in body.iter().enumerate() {
        match t.as_str() {
            "def" | "function" | "func" | "fn" | "catch" => {
                let mut k = i + 1;
                if tok(k) == Some("*") {
                    k += 1;
                }
                if tok(k).is_some_and(is_name) && tok(k + 1) == Some("(") {
                    k += 1;
                }
                if tok(k) == Some("(")
                    && let Some(close) = partner.get(k).copied().flatten()
                {
                    names_in(k + 1, close, &mut out);
                }
            }
            "lambda" => {
                let end = (i + 1..body.len()).find(|&k| tok(k) == Some(":")).unwrap_or(body.len());
                names_in(i + 1, end, &mut out);
            }
            // `for (a, b) in` (Python, Rust) and `for (x of xs)` (JS): the targets.
            "for" if tok(i + 1) == Some("(") => {
                let Some(close) = partner.get(i + 1).copied().flatten() else { continue };
                let end = if tok(close + 1) == Some("in") {
                    close
                } else {
                    (i + 2..close).find(|&k| matches!(tok(k), Some("in" | "of"))).unwrap_or(i + 2)
                };
                names_in(i + 2, end, &mut out);
            }
            "=>" => {
                let mut k = i;
                // `(x: T): R =>`: the return type sits between the list and the arrow.
                if k >= 3 && tok(k - 1).is_some_and(is_name) && tok(k - 2) == Some(":") && tok(k - 3) == Some(")") {
                    k -= 2;
                }
                match k.checked_sub(1).and_then(tok) {
                    Some(")") => {
                        if let Some(open) = partner.get(k - 1).copied().flatten() {
                            names_in(open + 1, k - 1, &mut out);
                        }
                    }
                    Some(p) if is_local_name(p) => out.push(k - 1),
                    _ => {}
                }
            }
            "|" if i.checked_sub(1).and_then(tok).is_none_or(|p| matches!(p, "(" | "," | "=" | "move" | "{" | ";" | "return" | "=>" | ":")) => {
                if let Some(end) = (i + 1..body.len()).find(|&k| tok(k) == Some("|")) {
                    names_in(i + 1, end, &mut out);
                }
            }
            _ => {}
        }
    }
    out
}

/// The names in a test's first line outside string literals: in `def test_x(a, b):`
/// the fixtures `a` and `b`, which an assignment in a branch may or may not replace.
fn header_names(header: &str) -> HashSet<String> {
    let mut out = HashSet::new();
    let mut word = String::new();
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for c in header.chars().chain(std::iter::once(' ')) {
        if let Some(q) = quote {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == q {
                quote = None;
            }
            continue;
        }
        if c.is_alphanumeric() || c == '_' || c == '$' {
            word.push(c);
            continue;
        }
        if is_local_name(&word) {
            out.insert(std::mem::take(&mut word));
        }
        word.clear();
        if matches!(c, '\'' | '"' | '`') {
            quote = Some(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn toks(s: &str) -> Vec<String> {
        s.split_whitespace().map(str::to_string).collect()
    }

    fn count(body: &str, lang: Lang, name: &str) -> usize {
        let b = toks(body);
        binding_counts(&b, Some(lang)).get(name).copied().unwrap_or(0)
    }

    #[test]
    fn a_declaration_counts_once_and_anything_else_twice() {
        assert_eq!(count("got = f ( x ) assert got == want", Lang::Py, "got"), 1);
        assert_eq!(count("const got = f ( x ) ; expect ( got )", Lang::Js, "got"), 1);
        assert_eq!(count("got := f ( x ) if got != want {", Lang::Go, "got"), 1);
        assert_eq!(count("let got = f ( x ) ; assert_eq ! ( got , want )", Lang::Rust, "got"), 1);
        // Set again, augmented, `let mut`, a loop target, `global`.
        assert_eq!(count("got = f ( x ) got = want", Lang::Py, "got"), 2);
        assert_eq!(count("got = f ( x ) got += 1", Lang::Py, "got"), 3);
        assert_eq!(count("let mut got = f ( x ) ;", Lang::Rust, "got"), 2);
        assert_eq!(count("for got in xs : pass", Lang::Py, "got"), 2);
        assert_eq!(count("global got got = f ( x )", Lang::Py, "got"), 3);
        // A plain `=` outside Python sets a name declared elsewhere.
        assert_eq!(count("got = f ( x )", Lang::Go, "got"), 2);
        // A keyword argument or a property of that name binds nothing.
        assert_eq!(count("got = f ( x ) g ( got = got ) h . got = 1", Lang::Py, "got"), 1);
    }

    #[test]
    fn a_write_through_the_name_counts() {
        assert_eq!(count("got = f ( x ) got [ : ] = want", Lang::Py, "got"), 3);
        assert_eq!(count("got = f ( x ) got . v = want", Lang::Py, "got"), 3);
        assert_eq!(count("got = f ( x ) got . items [ 0 ] += 1", Lang::Py, "got"), 3);
        assert_eq!(count("got = f ( x ) got . items . append ( 1 )", Lang::Py, "got"), 3);
        assert_eq!(count("got = f ( x ) setattr ( got , S:v , 1 )", Lang::Py, "got"), 3);
        assert_eq!(count("const got = f ( x ) ; Object . assign ( got , want )", Lang::Js, "got"), 3);
        assert_eq!(count("got := f ( x ) p := & got", Lang::Go, "got"), 3);
        // Reads are not writes.
        assert_eq!(count("got = f ( x ) assert got . v == want and got [ 0 ] >= 1", Lang::Py, "got"), 1);
        assert_eq!(count("let got = f ( x ) ; assert_eq ! ( & got , & want )", Lang::Rust, "got"), 1);
    }

    #[test]
    fn a_parameter_of_a_nested_function_counts() {
        assert_eq!(count("got = f ( x ) def check ( got ) : assert got == want", Lang::Py, "got"), 3);
        assert_eq!(count("got = f ( x ) check = lambda got : got == want", Lang::Py, "got"), 3);
        assert_eq!(count("const got = f ( x ) ; xs . forEach ( ( got ) => expect ( got ) )", Lang::Js, "got"), 3);
        assert_eq!(count("const got = f ( x ) ; xs . forEach ( got => expect ( got ) )", Lang::Js, "got"), 3);
        assert_eq!(count("const got = f ( x ) ; xs . forEach ( ( got : number ) : void => g ( ) )", Lang::Ts, "got"), 3);
        assert_eq!(count("const got = f ( x ) ; xs . forEach ( function ( got ) { } )", Lang::Js, "got"), 3);
        assert_eq!(count("got := f ( x ) func ( got int ) { } ( want )", Lang::Go, "got"), 3);
        assert_eq!(count("let got = f ( x ) ; let c = | got : i32 | got ;", Lang::Rust, "got"), 3);
        // `a | b` is not a closure.
        assert_eq!(count("let got = f ( x ) ; let c = a | got ;", Lang::Rust, "got"), 1);
        // Tuple loop targets.
        assert_eq!(count("got = f ( x ) for ( got , _ ) in xs : pass", Lang::Py, "got"), 3);
        assert_eq!(count("let got = f ( x ) ; for ( got , _ ) in xs { }", Lang::Rust, "got"), 3);
        assert_eq!(count("let got = f ( x ) ; for ( got of xs ) { }", Lang::Js, "got"), 3);
        // Keywords are not names.
        assert_eq!(count("for await ( const [ x , y ] of xs ) { }", Lang::Js, "await"), 0);
        // A C-style loop names its bound, which it does not bind.
        assert_eq!(count("const n = f ( x ) ; for ( let i = 0 ; i < n ; i ++ ) { }", Lang::Js, "n"), 1);
    }

    #[test]
    fn a_with_target_holds_its_context() {
        let b = toks("x = 1 with pytest . raises ( E ) as e , open ( p ) as fh : pass except E as err : pass");
        let found: Vec<(String, String)> = with_targets(&b, &partners(&b))
            .into_iter()
            .map(|(i, r)| (b[i].clone(), b[r].join(" ")))
            .collect();
        let want = [("e", "pytest . raises ( E )"), ("fh", "open ( p )"), ("err", "E")].map(|(n, v)| (n.to_string(), v.to_string()));
        assert_eq!(found, want);
        assert_eq!(count("with open ( p ) as fh : fh . read ( )", Lang::Py, "fh"), 1);
        assert_eq!(count("with a ( ) as fh : pass with b ( ) as fh : pass", Lang::Py, "fh"), 2);
    }

    #[test]
    fn a_plain_value_ends_where_the_statement_does() {
        let b = toks("r = make ( S:a ) . prepare ( ) assert r == 1 x = a if c else b y = [ 1 , 2 ]");
        let p = partners(&b);
        assert_eq!(plain_value(&b, 2, &p).map(|v| v.join(" ")), Some("make ( S:a ) . prepare ( )".into()));
        assert_eq!(plain_value(&b, 16, &p), None);
        assert_eq!(plain_value(&b, 23, &p).map(|v| v.join(" ")), Some("[ 1 , 2 ]".into()));
    }

    #[test]
    fn header_names_skip_strings() {
        let h = header_names("def test_x(a, got=None):");
        assert!(h.contains("got") && h.contains("a") && !h.contains("None"));
        let h = header_names("it('returns got', async ({ page }) => {");
        assert!(h.contains("page") && !h.contains("got") && !h.contains("returns"));
        let h = header_names(r#"test("a \" got", () => {"#);
        assert!(!h.contains("got"));
    }
}
