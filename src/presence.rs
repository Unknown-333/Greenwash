//! A removed check that a value is there (`assert r`, `r is not None`,
//! `isinstance(r, T)`, `toBeDefined()`; level 1 or 2), made by an exact equality
//! of the new test that reads a member or index of that value (`assert r.code ==
//! "A1"`, `r[0] == 3`): that read fails when the value is missing.

use crate::lang::{Lang, lang_of};
use crate::locals::{Settled, resolve};
use crate::suite::{Assertion, TestCase, const_token, depth_delta, is_name};

/// Sizes, which an empty value has too.
const SIZES: &[&str] = &["len", "Len", "length", "Length", "size", "Size", "count", "Count"];

/// A check that a value is there (truthy, not null or undefined, an instance of
/// a type), of level 1 or 2. `toBeVisible()` and `toBeInTheDocument()` read as
/// `defined` but check more than that.
pub fn is_presence(x: &Assertion) -> bool {
    const PRESENCE: &[&str] = &["truthy", "not_none", "not_null", "defined", "not_undefined", "instance"];
    const MORE_THAN_PRESENCE: &[&str] = &["toBeVisible", "toBeInTheDocument"];
    (1..=2).contains(&x.level)
        && PRESENCE.contains(&x.family.as_str())
        && !x.keyed_by_expected()
        && !x.subject.is_empty()
        && !MORE_THAN_PRESENCE.iter().any(|m| x.text.contains(m))
}

/// The reads of one pair of tests that can make a presence check, built once,
/// only from what both tests can be trusted to mean:
/// - the settled locals of each test are written out (see `Settled`), and a
///   name either test binds otherwise is not trusted;
/// - the removed check is on one value (`single_value`), never a size;
/// - the read is a plain member or index (`r?.x` is not), never a size, and is
///   compared with neither a falsy constant (`r.name == ""`), which a falsy
///   value can give, nor `true` or `false` (`r.is_empty() == true` says the
///   opposite);
/// - in JS and Go the read is compared with a literal: a member of `0` or `""`
///   is `undefined` and an index of a nil Go map is a zero value, which an
///   unknown other side may hold as well;
/// - in Rust the read unwraps or indexes: `Option` methods work on `None`.
pub struct Presence {
    old: Settled,
    py: bool,
    rust: bool,
    reads: Vec<Vec<String>>,
}

impl Presence {
    pub fn new(bt: &TestCase, at: &TestCase) -> Presence {
        let lang = lang_of(&at.file);
        let py = lang.is_some_and(Lang::is_py);
        let literal_only = matches!(lang, Some(Lang::Js | Lang::Ts | Lang::Tsx | Lang::Go));
        let new = at.settled();
        let trusted = |v: &[String]| !new.names_a_local(v) && !new.names_a_param(v);
        let mut reads = Vec::new();
        for y in at.assertions.iter().filter(|y| y.family == "eq" && y.level >= 3 && y.guard.is_none()) {
            let sides = [(&y.subject, &y.expected), (&y.expected, &y.subject)];
            for (read, other) in sides.iter().take(if y.symmetric { 2 } else { 1 }) {
                let (read, other) = (resolve(&new.locals, read, py), resolve(&new.locals, other, py));
                let known = if literal_only { literal(&other) } else { trusted(&other) };
                let compared_ok = known && !falsy_const(&other) && !bool_const(&other);
                if compared_ok && trusted(&read) && !read.iter().any(|t| SIZES.contains(&t.as_str())) {
                    reads.push(read);
                }
            }
        }
        let old = if reads.is_empty() { Settled::default() } else { bt.settled() };
        Presence { old, py: lang_of(&bt.file).is_some_and(Lang::is_py), rust: lang == Some(Lang::Rust), reads }
    }

    /// Is the presence check `x` of the old test made by one of the reads?
    pub fn covers(&self, x: &Assertion) -> bool {
        if self.reads.is_empty() || !is_presence(x) {
            return false;
        }
        let e = resolve(&self.old.locals, &x.subject, self.py);
        let untrusted = self.old.names_a_local(&e) || self.old.names_a_param(&e);
        if untrusted || !single_value(&e) || e.iter().any(|t| SIZES.contains(&t.as_str())) {
            return false;
        }
        self.reads.iter().any(|read| match read.strip_prefix(e.as_slice()) {
            Some([b, ..]) if b == "[" => true,
            Some([d, m, p, ..]) if self.rust => d == "." && matches!(m.as_str(), "unwrap" | "expect") && p == "(",
            Some([d, m, ..]) => !self.rust && d == "." && is_name(m),
            _ => false,
        })
    }
}

/// A constant that a missing or empty value can give: `""`, `0`, `None`, `[]`,
/// ... or nothing at all.
fn falsy_const(toks: &[String]) -> bool {
    match toks {
        [] => true,
        [t] => {
            matches!(t.as_str(), "S:" | "None" | "null" | "undefined" | "nil" | "false" | "False" | "NaN")
                || t.parse::<f64>().is_ok_and(|f| f == 0.0)
        }
        [a, b] => {
            (a == "-" && b.parse::<f64>().is_ok_and(|f| f == 0.0))
                || matches!((a.as_str(), b.as_str()), ("[", "]") | ("{", "}") | ("(", ")"))
        }
        _ => false,
    }
}

/// `true` or `false`: what any predicate gives.
fn bool_const(toks: &[String]) -> bool {
    matches!(toks, [t] if matches!(t.as_str(), "true" | "false" | "True" | "False"))
}

/// A value written out in full: constants, brackets, commas and object keys
/// (`"A1"`, `[1, 2]`, `{code: "A1"}`), with at least one constant.
fn literal(toks: &[String]) -> bool {
    let fits = |i: usize, t: &str| {
        const_token(t)
            || matches!(t, "[" | "]" | "{" | "}" | "(" | ")" | "," | ":" | "-")
            || (is_name(t) && toks.get(i + 1).is_some_and(|n| n == ":"))
    };
    toks.iter().any(|t| const_token(t)) && toks.iter().enumerate().all(|(i, t)| fits(i, t))
}

/// One value read off a name or a bracket, with no operator outside brackets
/// (`r`, `loads(s).items[0]`, `(a or b)`): what follows it then reads a member
/// of that value. `a + b` is not one (`a + b.x` reads `b.x`), nor `not r`.
fn single_value(toks: &[String]) -> bool {
    const PREFIX_WORDS: &[&str] = &["not", "await", "new", "typeof", "void", "delete", "yield", "lambda", "return"];
    let mut depth = 0i32;
    let mut last: Option<&str> = None;
    for t in toks.iter().map(String::as_str) {
        let opens = matches!(t, "(" | "[");
        if depth == 0 {
            let fits = match last {
                None => opens || (is_name(t) && !PREFIX_WORDS.contains(&t)),
                Some("." | "?." | "::") => is_name(t),
                Some(_) => opens || matches!(t, "." | "?." | "::"),
            };
            if !fits {
                return false;
            }
            last = Some(t);
        }
        depth += depth_delta(t);
        if depth < 0 {
            return false;
        }
    }
    depth == 0 && last.is_some_and(|l| !matches!(l, "." | "?." | "::"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn toks(s: &str) -> Vec<String> {
        s.split_whitespace().map(str::to_string).collect()
    }

    #[test]
    fn single_value_is_a_name_or_bracket_read_with_no_operator_outside() {
        for v in ["r", "pickle . loads ( r )", "r . items [ 0 ]", "( a or b )", "f ( a + b ) . c"] {
            assert!(single_value(&toks(v)), "{v}");
        }
        for v in ["a + b", "not r", "await f ( )", "r .", "a b", "S:x", "( a", "a )", "new Foo ( )"] {
            assert!(!single_value(&toks(v)), "{v}");
        }
    }

    #[test]
    fn a_literal_holds_constants_and_object_keys_only() {
        for v in ["S:A1", "[ 1 , 2 ]", "{ code : S:A1 }", "- 3"] {
            assert!(literal(&toks(v)), "{v}");
        }
        for v in ["o . code", "[ ]", "Order { Code : S:A1 }", "want"] {
            assert!(!literal(&toks(v)), "{v}");
        }
    }
}
