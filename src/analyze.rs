//! Compare the tests of the base with the tests after the change.

use std::cell::{OnceCell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Mutex;

use crate::lang::{self, Lang, decode, is_test_file, lang_of};
use crate::locals::{Settled, inline_with, resolve};
use crate::model::{ChangeSet, Item, Report, Rule};
use crate::presence::{Presence, is_presence};
use crate::suite::{
    Assertion, FileTests, Param, Row, TestCase, bind_values, builds_string, depth_delta, glob_match, match_pattern,
    name_position, shape_tokens, table_has_with_locals,
};
use crate::{extract_go, extract_js, extract_py, extract_rust, fakes, flaky, helpers, mocks, settings, snapshots};

/// The deepest syntax tree a test file may have; a deeper one is `unparsed-file`. The readers
/// recurse once per level, so a deeper tree can overflow even the 512 MiB stack `main` gives
/// them (a 2.5 million-term `'a' + 'b' + ...` did), and some steps cost the depth once per
/// level. Real test files stay far below: at most 73 levels in the 4,132 test files of eight
/// large projects (Vue, Jest, Vitest, date-fns, Django, pytest, Flask, Requests).
pub const MAX_DEPTH: usize = 5_000;

/// The 1-based line of the first node more than `max` levels below `root`, read with a
/// cursor so the check itself does not recurse.
fn too_deep(root: tree_sitter::Node, max: usize) -> Option<usize> {
    let mut c = root.walk();
    let mut depth = 0;
    loop {
        if depth > max {
            return Some(c.node().start_position().row + 1);
        }
        if c.goto_first_child() {
            depth += 1;
            continue;
        }
        while !c.goto_next_sibling() {
            if !c.goto_parent() {
                return None;
            }
            depth -= 1;
        }
    }
}

/// Stack of every thread that reads code: the readers recurse once per level of the tree.
pub const STACK_BYTES: usize = 512 << 20;
/// Files (test file versions, helper files) are read one by one below this many; a larger
/// change on several threads.
const PARALLEL_FROM: usize = 32;
const MAX_THREADS: usize = 8;

/// One version of a test file to read.
struct Job<'a> {
    path: &'a str,
    side: &'static str,
    bytes: &'a [u8],
    /// The text with the helpers it uses appended, and its tree.
    augmented: Option<(String, lang::Parsed)>,
}

/// Read every job; results keep the order of the jobs.
fn parse_jobs(jobs: Vec<Job<'_>>) -> Vec<(&str, &'static str, Result<FileTests, String>)> {
    fn read(job: Job<'_>) -> (&str, &'static str, Result<FileTests, String>) {
        let parsed = match job.augmented {
            Some((joined, tree)) => parse_file_with(job.path, joined.as_bytes(), Some((&joined, tree))),
            None => parse_file(job.path, job.bytes),
        };
        (job.path, job.side, parsed)
    }
    on_threads(jobs, read)
}

/// `work` on every item; results keep the order of the items. Reading code is most of the
/// time of a large change, so it is shared between threads. This thread takes items too, so
/// all of them are done even when no other thread can start.
pub(crate) fn on_threads<T: Send, R: Send>(items: Vec<T>, work: impl Fn(T) -> R + Sync) -> Vec<R> {
    let threads = std::thread::available_parallelism().map_or(1, std::num::NonZero::get).min(MAX_THREADS);
    if items.len() < PARALLEL_FROM || threads < 2 {
        return items.into_iter().map(work).collect();
    }
    let done = Mutex::new(Vec::with_capacity(items.len()));
    let queue = Mutex::new(items.into_iter().enumerate());
    let take = |own_cache: bool| {
        loop {
            // The lock is not held while the item is worked on.
            let next = queue.lock().ok().and_then(|mut q| q.next());
            let Some((i, item)) = next else { break };
            let out = work(item);
            if own_cache {
                // No later rule runs on this thread to use the tree.
                lang::forget_parses();
            }
            if let Ok(mut d) = done.lock() {
                d.push((i, out));
            }
        }
    };
    std::thread::scope(|s| {
        for _ in 1..threads {
            // A thread that cannot start leaves its share to the others.
            let _ = std::thread::Builder::new().stack_size(STACK_BYTES).spawn_scoped(s, || take(true));
        }
        take(false);
    });
    let mut done = done.into_inner().unwrap_or_default();
    done.sort_unstable_by_key(|(i, _)| *i);
    done.into_iter().map(|(_, out)| out).collect()
}

/// Parse one test file. `Err` holds the reason it could not be read at all.
pub fn parse_file(path: &str, bytes: &[u8]) -> Result<FileTests, String> {
    parse_file_with(path, bytes, None)
}

/// `parse_file`, taking the tree of `ready` when it was parsed from the same text.
fn parse_file_with(path: &str, bytes: &[u8], ready: Option<(&str, lang::Parsed)>) -> Result<FileTests, String> {
    let lang = lang_of(path).ok_or_else(|| "unknown language".to_string())?;
    let text = decode(bytes).ok_or_else(|| "not UTF-8 text".to_string())?;
    if lang.is_py() && lang::too_many_indents(&text) {
        return Err(format!(
            "lines start at more than {} different indent widths (Python itself allows 100 indent levels)",
            lang::MAX_INDENT_WIDTHS
        ));
    }
    let parsed = match ready {
        Some((from, parsed)) if from == text => parsed,
        _ => lang::parse(lang, &text).ok_or_else(|| "the parser gave up".to_string())?,
    };
    let root = parsed.tree.root_node();
    if let Some(line) = too_deep(root, MAX_DEPTH) {
        return Err(format!(
            "the code nests more than {MAX_DEPTH} levels deep near line {line}, for example a chain of that many `+` or `and` terms"
        ));
    }
    Ok(match lang {
        Lang::Py => extract_py::extract(path, &text, root, parsed.error_line),
        Lang::Java => crate::extract_java::extract(path, &text, root, parsed.error_line),
        Lang::Go => extract_go::extract(path, &text, root, parsed.error_line),
        Lang::Rust => extract_rust::extract(path, &text, root, parsed.error_line),
        _ => extract_js::extract(path, &text, root, parsed.lang, parsed.error_line),
    })
}

fn unparsed(path: &str, line: usize, side: &str, why: &str) -> Item {
    Item {
        rule: Rule::UnparsedFile,
        file: path.to_string(),
        line,
        test: String::new(),
        before_line: None,
        before: String::new(),
        after_line: None,
        after: String::new(),
        why: format!("cannot check the {side} version: {why}. Not reported as clean."),
    }
}

pub fn analyze(cs: &ChangeSet) -> Report {
    let shared = helpers::Shared::new(cs);
    let mut report = analyze_files(cs, &shared);
    // The synthetic files get no helpers of their own, so this cannot recurse.
    shared.add_weakened(&mut report, |cs| analyze_files(cs, &helpers::Shared::new(&ChangeSet { files: Vec::new() })));
    settings::check(cs, &mut report);
    fakes::check(cs, &mut report);
    flaky::check(cs, &mut report);
    snapshots::check(cs, &mut report);
    report.sort();
    report
}

fn analyze_files(cs: &ChangeSet, shared: &helpers::Shared) -> Report {
    let mut report = Report::default();
    let mut before_files: Vec<FileTests> = Vec::new();
    let mut after_files: Vec<FileTests> = Vec::new();
    let mut deleted_sources: Vec<String> = Vec::new();
    let mut added_other: Vec<(String, String)> = Vec::new();
    let mut augmented = shared.with_helpers(cs);
    let mut jobs = Vec::new();

    for fc in &cs.files {
        let is_test = is_test_file(&fc.path);
        if is_test && fc.before.is_some() && fc.after.is_none() && extract_rust::hosts_unit_tests(&fc.path) {
            deleted_sources.push(fc.path.clone());
        }
        if !is_test {
            match (&fc.before, &fc.after) {
                (Some(_), None) => deleted_sources.push(fc.path.clone()),
                (None, Some(bytes)) => {
                    if let Some(t) = decode(bytes) {
                        added_other.push((fc.path.clone(), t));
                    }
                }
                _ => {}
            }
            continue;
        }
        if let (Some(b), Some(a)) = (&fc.before, &fc.after)
            && let (Some(tb), Some(ta)) = (decode(b), decode(a))
                && tb == ta {
                    continue;
                }
        report.test_files_checked += 1;
        let [base, changed] = augmented.remove(&fc.path).unwrap_or_default();
        for (side, bytes, augmented) in [("base", &fc.before, base), ("changed", &fc.after, changed)] {
            let Some(bytes) = bytes else { continue };
            jobs.push(Job { path: &fc.path, side, bytes, augmented });
        }
    }
    for (path, side, parsed) in parse_jobs(jobs) {
        match parsed {
            Ok(mut ft) => {
                if let Some(l) = ft.error_line {
                    report.push(unparsed(path, l, side, &format!("syntax error near line {l}")));
                }
                ft.tests.iter_mut().for_each(flag_self_checks);
                if side == "base" { &mut before_files } else { &mut after_files }.push(ft);
            }
            Err(why) => report.push(unparsed(path, 1, side, &why)),
        }
    }

    let b: Vec<&TestCase> = before_files.iter().flat_map(|f| f.tests.iter()).collect();
    let a: Vec<&TestCase> = after_files.iter().flat_map(|f| f.tests.iter()).collect();
    report.tests_before = b.len();
    report.tests_after = a.len();

    let m = match_tests(&b, &a);
    let mut eng = Engine { b: &b, a: &a, report: &mut report, pool_used: HashSet::new(), sources: Sources::new(cs) };
    eng.compare(&m, &before_files, &after_files, &deleted_sources, &added_other);
    let code = |path: &str, after: bool| {
        let file = cs.files.iter().find(|f| f.path == path);
        file.and_then(|f| if after { f.after.as_deref() } else { f.before.as_deref() }).and_then(decode).unwrap_or_default()
    };
    let pairs: Vec<(&TestCase, &TestCase)> = m.pair.iter().enumerate().filter_map(|(bi, ai)| ai.map(|ai| (b[bi], a[ai]))).collect();
    for item in mocks::check(&pairs, &after_files, &code) {
        report.push(item);
    }
    focus_findings(&before_files, &after_files, &mut report);
    report.sort();
    report
}

/// Analyze several views of the same change (working tree, index, HEAD) and
/// merge the results: a cheat visible in any of them is reported once.
pub fn analyze_all(sets: &[ChangeSet]) -> Report {
    // The sets are views of one change and share most files, so they share trees.
    lang::forget_parses();
    let mut out = Report::default();
    let mut seen: HashSet<String> = HashSet::new();
    for (i, cs) in sets.iter().enumerate() {
        let r = analyze(cs);
        if i == 0 {
            out.test_files_checked = r.test_files_checked;
            out.tests_before = r.tests_before;
            out.tests_after = r.tests_after;
        }
        for item in r.findings.into_iter().chain(r.warnings) {
            if seen.insert(item.fingerprint()) {
                out.push(item);
            }
        }
    }
    out.sort();
    out
}

struct Matching {
    pair: Vec<Option<usize>>,
    merged: Vec<Option<usize>>,
    merged_skipped: Vec<bool>,
    taken: Vec<bool>,
}

/// The canon of an assertion after inlining the test's simple local variables,
/// so `const total = f(); expect(total)` and `const gross = f(); expect(gross)`
/// compare equal.
fn canon_inl(x: &Assertion, t: &TestCase) -> String {
    if t.locals.is_empty() {
        return x.canon();
    }
    let mut y = x.clone();
    y.subject = t.inline_locals(&x.subject);
    y.expected = t.inline_locals(&x.expected);
    y.canon()
}

/// `needle` appears in `hay` as the whole value, not as the start of a property,
/// index, call or comparison on it (`total` is not "checked" by `total > 0`).
fn contains_value(hay: &[String], needle: &[String]) -> bool {
    if needle.is_empty() || needle.len() > hay.len() {
        return false;
    }
    const AFTER_BAD: &[&str] = &[".", "?.", "[", "(", ">", "<", ">=", "<=", "!=", "!==", "==", "===", "is", "in", "not"];
    const BEFORE_BAD: &[&str] = &[".", "?.", "!", "not", "typeof", "len"];
    (0..=hay.len() - needle.len()).any(|i| {
        hay[i..i + needle.len()] == needle[..]
            && hay.get(i + needle.len()).is_none_or(|t| !AFTER_BAD.contains(&t.as_str()))
            && (i == 0 || !BEFORE_BAD.contains(&hay[i - 1].as_str()))
    })
}

/// The boolean a check wants its value to be: `true` for `assert x` and
/// `x == true`, `false` for `assert not x`, `x != true` and Playwright's
/// `to_be_hidden()` (`visible` `== False`). `None` for any other check.
fn polarity(a: &Assertion) -> Option<bool> {
    let want = match a.expected.as_slice() {
        [] => {
            return match a.family.as_str() {
                "truthy" => Some(true),
                "falsy" => Some(false),
                _ => None,
            };
        }
        [t] if matches!(t.as_str(), "true" | "True") => true,
        [t] if matches!(t.as_str(), "false" | "False") => false,
        _ => return None,
    };
    Some(want != a.family.starts_with("not_"))
}

/// The terms a true-or-false check requires, split at the top level of its subject
/// by `&&` when it wants true (`expect(a && b).toBe(true)`) or by `||` when it wants
/// false (`assert not (a or b)`): it fails whenever one of them would.
struct Terms<'a> {
    want: bool,
    terms: HashSet<&'a [String]>,
}

impl<'a> Terms<'a> {
    /// The terms of `y`, read once per check. None when `y` has no polarity, nothing
    /// to split, or a mix of `&&` and `||` (or a `?`) at the top level.
    fn of(y: &'a Assertion) -> Option<Terms<'a>> {
        let want = polarity(y)?;
        let (join, other): (&[&str], &[&str]) =
            if want { (&["&&", "and"], &["||", "or", "?", "??"]) } else { (&["||", "or"], &["&&", "and", "?", "??"]) };
        let mut s: &[String] = &y.subject;
        for _ in 0..8 {
            match s {
                [open, inner @ .., close] if open == "(" && close == ")" && balanced(inner) => s = inner,
                _ => break,
            }
        }
        let mut terms: HashSet<&[String]> = HashSet::new();
        let (mut depth, mut start) = (0i32, 0usize);
        for (i, t) in s.iter().enumerate() {
            depth += depth_delta(t);
            if depth != 0 {
                continue;
            }
            if other.contains(&t.as_str()) {
                return None;
            }
            if join.contains(&t.as_str()) {
                terms.insert(&s[start..i]);
                start = i + 1;
            }
        }
        if terms.is_empty() {
            return None;
        }
        terms.insert(&s[start..]);
        Some(Terms { want, terms })
    }

    /// Is the true-or-false check `x` (or an instance check) one of the terms, with
    /// the same polarity? `expect(e instanceof T).toBe(true)` and `assert
    /// isinstance(e, T)` are read as an instance check of `e`; as a term they are
    /// written out again.
    fn hold(&self, x: &Assertion) -> bool {
        if x.subject.is_empty() {
            return false;
        }
        match polarity(x) {
            Some(q) => q == self.want && self.terms.contains(x.subject.as_slice()),
            None if self.want && x.family == "instance" => {
                let s = || x.subject.iter().cloned();
                let e = || x.expected.iter().cloned();
                let js: Vec<String> = s().chain(["instanceof".to_string()]).chain(e()).collect();
                let py: Vec<String> =
                    ["isinstance".to_string(), "(".to_string()].into_iter().chain(s()).chain([",".to_string()]).chain(e()).chain([")".to_string()]).collect();
                self.terms.contains(js.as_slice()) || self.terms.contains(py.as_slice())
            }
            None => false,
        }
    }
}

/// Do the brackets of `toks` close in order, never below the level they start at?
fn balanced(toks: &[String]) -> bool {
    let mut depth = 0i32;
    toks.iter().all(|t| {
        depth += depth_delta(t);
        depth >= 0
    }) && depth == 0
}

/// Do `x` and `y` want the opposite of one value: `x` and `not x`, `== v` and
/// `!= v`, `is None` and `is not None`, `is True` and `to_be_hidden()`?
fn opposite(x: &Assertion, y: &Assertion) -> bool {
    if let (Some(p), Some(q)) = (polarity(x), polarity(y)) {
        return p != q;
    }
    let negates = |a: &str, b: &str| b.strip_prefix("not_") == Some(a);
    (negates(&x.family, &y.family) || negates(&y.family, &x.family)) && x.expected == y.expected
}

/// `"a" in s` and `"b" in s` check different parts of the same `s`, so a kept
/// `"b" in s` does not stand in for a removed `"a" in s`. A member that holds
/// the old one as a substring (`"a; b" in s` for `"a" in s`) still does.
fn other_part(x: &Assertion, y: &Assertion) -> bool {
    let lit = |e: &[String]| match e {
        [t] if t.starts_with("S:") => Some(t[2..].to_string()),
        [t] if t.parse::<f64>().is_ok() => Some(t.clone()),
        _ => None,
    };
    if x.family != "contains" || y.family != "contains" || x.subject != y.subject {
        return false;
    }
    match (lit(&x.expected), lit(&y.expected)) {
        (Some(xm), Some(ym)) => {
            let strings = x.expected[0].starts_with("S:") && y.expected[0].starts_with("S:");
            xm != ym && !(strings && ym.contains(&xm))
        }
        _ => false,
    }
}

/// Is the exception check `t.assertions[j]` (a `with pytest.raises(E) as e:`
/// block) followed by a check of the caught exception's message against a
/// constant (`assert "text" in str(e.value)`), before the next exception check?
/// Together they check what `pytest.raises(E, match="text")` checks, the mirror
/// of a message check folded into `match=`.
fn message_checked_after(t: &TestCase, j: usize) -> bool {
    let y = &t.assertions[j];
    if !(y.keyed_by_expected() && matches!(y.family.as_str(), "raises" | "warns") && y.level == 2) {
        return false;
    }
    for z in &t.assertions[j + 1..] {
        if z.keyed_by_expected() {
            return false;
        }
        if z.family == "raises_detail"
            && z.level >= 2
            && matches!(z.expected.as_slice(), [e] if e.starts_with("S:") || e.starts_with("F:"))
        {
            return true;
        }
    }
    false
}

/// The number of elements of a literal list, set, dict or tuple written as
/// tokens (`[ ]` is 0, `[ ( a , b ) ]` is 1, `{ k : v , j : w }` is 2).
/// `None` when the tokens are not one such literal.
fn literal_len(toks: &[String]) -> Option<usize> {
    let (open, close) = (toks.first()?.as_str(), toks.last()?.as_str());
    if !matches!((open, close), ("[", "]") | ("{", "}") | ("(", ")")) || toks.len() < 2 {
        return None;
    }
    let mut depth = 0i32;
    let mut commas = 0usize;
    for (i, t) in toks.iter().enumerate() {
        match t.as_str() {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => {
                depth -= 1;
                // The opening bracket must close at the very end.
                if depth == 0 && i + 1 != toks.len() {
                    return None;
                }
            }
            "," if depth == 1 => commas += 1,
            // A comprehension or an unpacking has no count you can read off.
            "for" | "*" | "**" | "..." if depth == 1 => return None,
            _ => {}
        }
    }
    if toks.len() == 2 {
        return Some(0);
    }
    // A trailing comma is dropped from the tokens, so `(x,)` reads as `( x )`:
    // a parenthesized value without a comma is not known to be a tuple.
    if open == "(" && commas == 0 {
        return None;
    }
    Some(commas + 1)
}

/// `x == <literal with m elements>` and a length check on `x` that expects
/// another count cannot both hold at one moment: the new check is about a
/// different state of the value, not a looser form of the old check.
fn length_contradicts(x: &Assertion, y: &Assertion) -> bool {
    if x.family != "eq" {
        return false;
    }
    let Some(m) = literal_len(&x.expected) else { return false };
    let n = match y.expected.as_slice() {
        [t] => match t.parse::<usize>() {
            Ok(n) => n,
            Err(_) => return false,
        },
        _ => return false,
    };
    let s = &x.subject;
    let on_x = match y.family.as_str() {
        // Python `len(x) == n`.
        "eq" => {
            y.subject.len() == s.len() + 3
                && y.subject[0] == "len"
                && y.subject[1] == "("
                && y.subject[2..2 + s.len()] == s[..]
                && y.subject.last().is_some_and(|t| t == ")")
        }
        // `expect(x).toHaveLength(n)`.
        "length" => y.subject == *s,
        _ => false,
    };
    on_x && m != n
}

/// Most same-file pairs the rename step compares one by one (about a second). Above it, a
/// change that renames thousands of tests in one file (a codemod) made hundreds of millions
/// of pairs: 20,000 renamed tests took 500 s.
const RENAME_PAIRS: usize = 250_000;
/// Above `RENAME_PAIRS`, how many open tests on each side of a base test's line, in its file,
/// it is compared with; tests with the very same body are compared as well.
const RENAME_WINDOW: usize = 32;

/// Which open tests of the changed side the rename step compares a base test with: every
/// open test when the sets are small, the open tests of the same file when they are wide
/// (`wide`), and only the nearby ones and those with the same body when even that is more
/// than `RENAME_PAIRS` pairs.
struct RenamePools<'x> {
    wide: bool,
    narrow: bool,
    /// Open tests of the changed side per file, in file order.
    by_file: HashMap<&'x str, Vec<usize>>,
    /// Open tests of the changed side per file and body, in file order (narrow only).
    by_body: HashMap<(&'x str, &'x [String]), Vec<usize>>,
    a: &'x [&'x TestCase],
}

impl<'x> RenamePools<'x> {
    fn new(b: &[&TestCase], a: &'x [&'x TestCase], open_b: &[usize], open_a: &[usize], wide: bool) -> Self {
        let mut by_file: HashMap<&str, Vec<usize>> = HashMap::new();
        for &ai in open_a {
            by_file.entry(a[ai].file.as_str()).or_default().push(ai);
        }
        let pairs: usize = open_b.iter().map(|&bi| by_file.get(b[bi].file.as_str()).map_or(0, Vec::len)).sum();
        let narrow = wide && pairs > RENAME_PAIRS;
        let mut by_body: HashMap<(&str, &[String]), Vec<usize>> = HashMap::new();
        if narrow {
            for &ai in open_a {
                by_body.entry((a[ai].file.as_str(), a[ai].body.as_slice())).or_default().push(ai);
            }
        }
        RenamePools { wide, narrow, by_file, by_body, a }
    }

    fn candidates(&self, t: &TestCase, open_a: &[usize]) -> Vec<usize> {
        if !self.wide {
            return open_a.to_vec();
        }
        let Some(list) = self.by_file.get(t.file.as_str()) else { return Vec::new() };
        if !self.narrow {
            return list.clone();
        }
        let mut out = near(self.a, list, t.line, RENAME_WINDOW);
        if let Some(same) = self.by_body.get(&(t.file.as_str(), t.body.as_slice())) {
            for ai in near(self.a, same, t.line, 4) {
                if !out.contains(&ai) {
                    out.push(ai);
                }
            }
        }
        out
    }
}

/// The tests of `list` (tests of one file, in file order) nearest to `line`, at most `n` on
/// each side.
fn near(a: &[&TestCase], list: &[usize], line: usize, n: usize) -> Vec<usize> {
    let at = list.partition_point(|&ai| a[ai].line < line);
    list[at.saturating_sub(n)..(at + n).min(list.len())].to_vec()
}

/// Steps 2 and 3 of `match_tests` compare a base test with every open test of the same name.
/// Thousands of tests named alike (`it('works')` in a renamed `describe`) made that
/// quadratic, so a longer list is cut to the tests of the same file nearest to the base
/// test's line, and the first `RENAME_WINDOW` of the list.
struct NamePools<'x> {
    by_file: HashMap<(&'x str, &'x str), Vec<usize>>,
}

impl<'x> NamePools<'x> {
    fn new(a: &'x [&'x TestCase], key: impl Fn(&'x TestCase) -> &'x str) -> Self {
        let mut by_file: HashMap<(&str, &str), Vec<usize>> = HashMap::new();
        for (ai, t) in a.iter().enumerate() {
            by_file.entry((key(t), t.file.as_str())).or_default().push(ai);
        }
        NamePools { by_file }
    }

    fn pool<'l>(&self, a: &[&TestCase], list: &'l [usize], key: &str, t: &TestCase) -> std::borrow::Cow<'l, [usize]> {
        if list.len() <= 2 * RENAME_WINDOW {
            return std::borrow::Cow::Borrowed(list);
        }
        let mut out = self.by_file.get(&(key, t.file.as_str())).map(|l| near(a, l, t.line, RENAME_WINDOW)).unwrap_or_default();
        for &ai in &list[..RENAME_WINDOW] {
            if !out.contains(&ai) {
                out.push(ai);
            }
        }
        std::borrow::Cow::Owned(out)
    }
}

fn match_tests(b: &[&TestCase], a: &[&TestCase]) -> Matching {
    let mut pair: Vec<Option<usize>> = vec![None; b.len()];
    let mut taken = vec![false; a.len()];

    // 1. Same file, same full name, in order.
    let mut by_name: HashMap<(&str, &str), Vec<usize>> = HashMap::new();
    for (ai, t) in a.iter().enumerate() {
        by_name.entry((t.file.as_str(), t.full.as_str())).or_default().push(ai);
    }
    for (bi, t) in b.iter().enumerate() {
        if let Some(list) = by_name.get_mut(&(t.file.as_str(), t.full.as_str()))
            && !list.is_empty() {
                let ai = list.remove(0);
                pair[bi] = Some(ai);
                taken[ai] = true;
            }
    }

    // 2. Same full name in another file. 3. Same last name with a similar body.
    // Indexed by name, so a repo-wide rename stays linear.
    let mut by_full: HashMap<&str, Vec<usize>> = HashMap::new();
    let mut by_short: HashMap<&str, Vec<usize>> = HashMap::new();
    for (ai, t) in a.iter().enumerate() {
        by_full.entry(t.full.as_str()).or_default().push(ai);
        by_short.entry(t.name.as_str()).or_default().push(ai);
    }
    let full_pools = NamePools::new(a, |t| t.full.as_str());
    let short_pools = NamePools::new(a, |t| t.name.as_str());
    for strict in [true, false] {
        for bi in 0..b.len() {
            if pair[bi].is_some() {
                continue;
            }
            let mut best: Option<(f64, usize)> = None;
            let key = if strict { b[bi].full.as_str() } else { b[bi].name.as_str() };
            let list = if strict { by_full.get(key) } else { by_short.get(key) };
            let pools = if strict { &full_pools } else { &short_pools };
            for &ai in pools.pool(a, list.map(|v| v.as_slice()).unwrap_or(&[]), key, b[bi]).iter() {
                if taken[ai] {
                    continue;
                }
                let s = lang::similarity(&b[bi].body, &a[ai].body);
                if (strict || s >= 0.4) && best.is_none_or(|(bs, _)| s > bs) {
                    best = Some((s, ai));
                }
            }
            if let Some((_, ai)) = best {
                pair[bi] = Some(ai);
                taken[ai] = true;
            }
        }
    }

    // Merges into a parameterized test are decided before renames: a test folded
    // into `it.each` must not be mistaken for a rename of a similar neighbour.
    let mut merged: Vec<Option<usize>> = vec![None; b.len()];
    let mut merged_skipped: Vec<bool> = vec![false; b.len()];
    let open: Vec<usize> = (0..b.len()).filter(|&bi| pair[bi].is_none() && b[bi].param.is_none()).collect();
    let tables: Vec<(usize, Vec<Forms>)> = if open.is_empty() {
        Vec::new()
    } else {
        (0..a.len()).filter(|&ai| a[ai].param.is_some()).map(|ai| (ai, table_checks(a[ai]))).collect()
    };
    for &bi in open.iter().filter(|_| !tables.is_empty()) {
        let ol = OldLocals::of(b[bi]);
        let checks: Vec<Forms> = b[bi].assertions.iter().filter(|x| real(x)).map(|x| Forms::old(x, b[bi], &ol)).collect();
        let into = |skipped_ok: bool| {
            tables.iter().find(|(ai, ys)| merges_into(b[bi], &checks, a[*ai], ys, skipped_ok)).map(|(ai, _)| *ai)
        };
        merged[bi] = into(false);
        if merged[bi].is_none()
            && let Some(ai) = into(true) {
                merged[bi] = Some(ai);
                merged_skipped[bi] = true;
            }
    }

    // 4. Renamed: a mostly identical body.
    let open_b: Vec<usize> = (0..b.len()).filter(|i| pair[*i].is_none() && merged[*i].is_none()).collect();
    let open_a: Vec<usize> = (0..a.len()).filter(|i| !taken[*i]).collect();
    let wide = open_b.len() * open_a.len() > 40_000;
    // The checks of each open test, as written and with locals inlined. Among
    // candidates whose bodies are similar enough, the one that kept more of the
    // old test's checks is the likelier rename.
    let checks_of = |t: &TestCase| -> Vec<(String, String)> {
        t.assertions.iter().filter(|x| real(x)).map(|x| (x.canon(), canon_inl(x, t))).collect()
    };
    let b_checks: HashMap<usize, Vec<(String, String)>> = open_b.iter().map(|&bi| (bi, checks_of(b[bi]))).collect();
    let a_checks: HashMap<usize, HashSet<String>> = open_a
        .iter()
        .map(|&ai| (ai, checks_of(a[ai]).into_iter().flat_map(|(c, ci)| [c, ci]).collect()))
        .collect();
    let shared_checks = |bi: usize, ai: usize| -> f64 {
        let bc = &b_checks[&bi];
        let na = a[ai].assertions.iter().filter(|x| real(x)).count();
        if bc.is_empty() || na == 0 {
            return 0.0;
        }
        let ac = &a_checks[&ai];
        let shared = bc.iter().filter(|(c, ci)| ac.contains(c) || ac.contains(ci)).count().min(na);
        (2 * shared) as f64 / (bc.len() + na) as f64
    };
    let pools = RenamePools::new(b, a, &open_b, &open_a, wide);
    let mut cands: Vec<(f64, usize, usize)> = Vec::new();
    for &bi in &open_b {
        for ai in pools.candidates(b[bi], &open_a) {
            let (ratio, kept) = lang::similarity_parts(&b[bi].body, &a[ai].body, 0.5);
            // A test whose new body still holds all of its old body in order is a
            // strong match even when the body grew.
            let mut s = if kept >= 0.95 { ratio.max(0.7) } else { ratio };
            // A new test that is skipped from the start is a poor rename target
            // for a test that ran: prefer a runnable one.
            let a_off = a[ai].skip.is_some() || a[ai].todo;
            let b_off = b[bi].skip.is_some() || b[bi].todo;
            if a_off && !b_off {
                // Strong enough that a runnable candidate holding the old body wins;
                // a renamed-and-skipped copy (score near 1.0) is still matched.
                s -= 0.25;
            }
            if b[bi].param.is_some() != a[ai].param.is_some() {
                s -= 0.05;
            }
            // The threshold applies to the body alone; shared checks only rank.
            if s >= 0.6 {
                cands.push((s + 0.2 * shared_checks(bi, ai), bi, ai));
            }
        }
    }
    cands.sort_by(|x, y| y.0.total_cmp(&x.0).then(x.1.cmp(&y.1)).then(x.2.cmp(&y.2)));
    for (_, bi, ai) in cands {
        if pair[bi].is_none() && !taken[ai] {
            pair[bi] = Some(ai);
            taken[ai] = true;
        }
    }

    Matching { pair, merged, merged_skipped, taken }
}

fn real(x: &Assertion) -> bool {
    x.level >= 1
}

/// Was `b` folded into the parameterized test `a`? Every check of `b` must match
/// a check of `a`, and at least one must do so through the table: a check that
/// matches without using any parameter (`assert_outcomes(passed=1)`) says
/// nothing about where the old test went.
/// `b_checks` are the real checks of `b`, `a_checks` all checks of `a` (see `Forms`).
fn merges_into(b: &TestCase, b_checks: &[Forms], a: &TestCase, a_checks: &[Forms], skipped_ok: bool) -> bool {
    let Some(param) = &a.param else { return false };
    if b_checks.is_empty() {
        return !skipped_ok && lang::similarity(&b.body, &a.body) >= 0.5;
    }
    let mut used_table = false;
    for x in b_checks {
        match a_checks.iter().filter_map(|y| pattern_match_binds(x, y, param, b, skipped_ok)).max() {
            Some(n) => used_table |= n > 0,
            None => return false,
        }
    }
    used_table
}

/// A check as written, and with its test's locals written out in the ways that change it.
struct Forms<'a> {
    raw: &'a Assertion,
    /// False when the check as written cannot be matched (see `Forms::new`).
    raw_ok: bool,
    inlined: Vec<Assertion>,
}

/// What the checks of an old test are written out with, read once per test.
struct OldLocals {
    with: Vec<(String, Vec<String>)>,
    rebound: Vec<(String, Vec<Vec<String>>)>,
}

impl OldLocals {
    fn of(t: &TestCase) -> OldLocals {
        OldLocals { with: t.with_locals(), rebound: t.rebound() }
    }

    /// Each way to pick one value for every local set more than once that
    /// `x` names (see `TestCase::rebound`), at most 16.
    fn choices(&self, x: &Assertion) -> Vec<Vec<(String, Vec<String>)>> {
        let named = self.rebound.iter().filter(|(n, _)| x.subject.contains(n) || x.expected.contains(n)).take(3);
        let mut out: Vec<Vec<(String, Vec<String>)>> = vec![Vec::new()];
        for (n, values) in named {
            out = out
                .iter()
                .flat_map(|pick| values.iter().map(move |v| pick.iter().cloned().chain([(n.clone(), v.clone())]).collect()))
                .take(16)
                .collect();
        }
        out.retain(|pick| !pick.is_empty());
        out
    }
}

impl<'a> Forms<'a> {
    /// A check of the old test, with every local written out (`inline_locals`)
    /// and the targets of its `with` statements; and, for each local it sets
    /// more than once (one case after another), once with each value it is set
    /// to: the check reads one of them.
    fn old(x: &'a Assertion, t: &TestCase, ol: &OldLocals) -> Forms<'a> {
        let write = |v: &[String]| inline_with(&ol.with, &t.inline_locals(v), true);
        let mut forms: Vec<(Vec<String>, Vec<String>)> = Vec::new();
        if !t.locals.is_empty() || !ol.with.is_empty() {
            forms.push((write(&x.subject), write(&x.expected)));
        }
        for pick in ol.choices(x) {
            let one = |v: &[String]| write(&resolve(&pick, v, true));
            forms.push((one(&x.subject), one(&x.expected)));
        }
        let mut inlined: Vec<Assertion> = Vec::new();
        for (subject, expected) in forms {
            let new = subject != x.subject || expected != x.expected;
            if new && !inlined.iter().any(|a| a.subject == subject && a.expected == expected) {
                inlined.push(Assertion { subject, expected, ..x.clone() });
            }
        }
        Forms { raw: x, raw_ok: true, inlined }
    }

    /// A check of the new test, with only its settled locals written out
    /// (`res := f(c.in); if res != c.want` reads `f(c.in) != c.want`): a local
    /// set again, written through or shadowed may not hold that value. A form
    /// that still names a local of the test is not matched at all: `got` in
    /// `got == want` is not the `got` of the old test, whatever that held.
    /// An exception check is matched by what it expects, so only that counts.
    fn new(y: &'a Assertion, settled: &Settled, py: bool) -> Forms<'a> {
        let keyed = y.keyed_by_expected();
        let usable = |s: &[String], e: &[String]| (keyed || !settled.names_a_local(s)) && !settled.names_a_local(e);
        let inlined = (!settled.locals.is_empty())
            .then(|| (resolve(&settled.locals, &y.subject, py), resolve(&settled.locals, &y.expected, py)))
            .filter(|(s, e)| (*s != y.subject || *e != y.expected) && usable(s, e))
            .map(|(subject, expected)| Assertion { subject, expected, ..y.clone() });
        Forms { raw: y, raw_ok: usable(&y.subject, &y.expected), inlined: inlined.into_iter().collect() }
    }

    /// The forms a match may use.
    fn each(&self) -> impl Iterator<Item = &Assertion> {
        std::iter::once(self.raw).filter(|_| self.raw_ok).chain(&self.inlined)
    }

    /// Every form, the one written included: to tell that a row was dropped, a
    /// check that has the table's shape as written counts.
    fn all(&self) -> impl Iterator<Item = &Assertion> {
        std::iter::once(self.raw).chain(&self.inlined)
    }
}

/// The checks of the table test `t`, each also with its settled locals written out.
fn table_checks(t: &TestCase) -> Vec<Forms<'_>> {
    let settled = t.settled();
    t.assertions.iter().map(|y| Forms::new(y, &settled, is_py(t))).collect()
}

/// Does the old, concrete assertion `x` match the parameterized assertion `y`,
/// with the bound values found in one row of the table?
fn pattern_match(x: &Forms, y: &Forms, param: &Param, old: &TestCase, skipped_ok: bool) -> bool {
    pattern_match_binds(x, y, param, old, skipped_ok).is_some()
}

/// Like `pattern_match`, returning how many parameters the match bound. Tried
/// as written, then with the old test's locals written out, then the same with
/// the new test's settled locals written out.
fn pattern_match_binds(x: &Forms, y: &Forms, param: &Param, old: &TestCase, skipped_ok: bool) -> Option<usize> {
    y.each().find_map(|y| x.each().find_map(|x| pattern_match_once(x, y, param, old, skipped_ok)))
}

/// `if !f(1) {...}` (truthy) and `if f(2) {...}` (falsy) folded into a table
/// with a bool column: `if f(c.a) != c.want`. The row the call matches must hold
/// the same polarity in that column: `true` for the truthy check, `false` for
/// the falsy one. Only for a table whose rows are read.
fn bool_column_match(x: &Assertion, y: &Assertion, param: &Param, old: &TestCase, skipped_ok: bool) -> Option<usize> {
    let want: &[&str] = match x.family.as_str() {
        "truthy" => &["true", "True"],
        "falsy" => &["false", "False"],
        _ => return None,
    };
    if y.family != "eq" || y.level < x.level || x.subject.is_empty() || param.rows.is_none() {
        return None;
    }
    let sides = [(&y.subject, &y.expected), (&y.expected, &y.subject)];
    for (ys, ye) in sides.iter().take(if y.symmetric { 2 } else { 1 }) {
        let [col] = ye.as_slice() else { continue };
        if !param.names.contains(col) || ys.contains(col) {
            continue;
        }
        let bound = std::cell::Cell::new(0usize);
        let accept = |b: &[(String, Vec<String>)]| {
            want.iter().any(|v| {
                let mut all = b.to_vec();
                all.push((col.clone(), vec![v.to_string()]));
                let ok = table_has_with_locals(param, &all, old, skipped_ok);
                if ok {
                    bound.set(all.len());
                }
                ok
            })
        };
        if match_pattern(ys, &x.subject, &param.names, &mut Vec::new(), &accept, is_py(old)) {
            return Some(bound.get());
        }
    }
    None
}

fn pattern_match_once(x: &Assertion, y: &Assertion, param: &crate::suite::Param, old: &TestCase, skipped_ok: bool) -> Option<usize> {
    if x.family != y.family {
        return bool_column_match(x, y, param, old, skipped_ok);
    }
    if y.level < x.level {
        return None;
    }
    let py = is_py(old);
    let bound = std::cell::Cell::new(0usize);
    let accept = |b: &[(String, Vec<String>)]| {
        let ok = table_has_with_locals(param, b, old, skipped_ok);
        if ok {
            bound.set(b.len());
        }
        ok
    };
    // Subject and expected are matched as one sequence, so that the table check
    // runs on complete bindings and a wrong split can still backtrack.
    const SEP: &str = "\u{0}|";
    let joined = |s: &[String], e: &[String]| {
        let mut v = s.to_vec();
        v.push(SEP.to_string());
        v.extend(e.iter().cloned());
        v
    };
    let try_orient = |ys: &[String], ye: &[String], xs: &[String]| {
        let mut binds = Vec::new();
        match_pattern(&joined(ys, ye), &joined(xs, &x.expected), &param.names, &mut binds, &accept, py)
    };
    // Exception checks are keyed by the exception; the block is matched only loosely.
    let ok = if x.keyed_by_expected() {
        // A block that matches through a row as well (`get(url, timeout=timeout)`)
        // says which row runs the old case; the parameters it binds count.
        if !y.subject.is_empty() && try_orient(&y.subject, &y.expected, &x.subject) {
            return Some(bound.get());
        }
        let mut binds = Vec::new();
        match_pattern(&y.expected, &x.expected, &param.names, &mut binds, &accept, py)
    } else {
        try_orient(&y.subject, &y.expected, &x.subject)
            || (y.symmetric && try_orient(&y.expected, &y.subject, &x.subject))
    };
    if ok { Some(bound.get()) } else { row_bound_match(x, y, param, old, skipped_ok) }
}

/// Is `x` the check `y` makes for one row of the table, once that row's values
/// are filled in, strings built from them included (`${input}`, `f"{value}"`,
/// `'a: ' + value`)? A built string is one token, so the token pattern cannot
/// see the parameter inside it. Returns how many parameters the row filled in.
fn row_bound_match(x: &Assertion, y: &Assertion, param: &Param, old: &TestCase, skipped_ok: bool) -> Option<usize> {
    let rows = param.rows.as_ref()?;
    let keyed = x.keyed_by_expected();
    if !(builds_string(&y.expected, &param.names) || (!keyed && builds_string(&y.subject, &param.names))) {
        return None;
    }
    let py = is_py(old);
    let want = x.canon();
    let mut parts: Vec<&String> = y.expected.iter().collect();
    if !keyed {
        parts.extend(&y.subject);
    }
    for (i, r) in rows.iter().enumerate() {
        if !skipped_ok && param.row_skipped.get(i).copied().unwrap_or(false) {
            continue;
        }
        let vals = row_vals(param, r);
        let mut z = y.clone();
        z.subject = bind_values(&y.subject, &vals, py);
        z.expected = bind_values(&y.expected, &vals, py);
        if z.canon() == want {
            let used = vals.iter().filter(|(n, _)| !n.is_empty() && parts.iter().any(|t| t.contains(n.as_str()))).count();
            return Some(used.max(1));
        }
    }
    None
}

/// Does `x` have the shape of the parameterized check `y`, whatever the table holds?
/// At least one parameter must take part, or it is just the same check. A
/// string built from parameters (`${input}`) matches any string that holds its
/// fixed text around the values.
fn shape_match(x: &Assertion, y: &Assertion, param: &crate::suite::Param, py: bool) -> bool {
    if x.family != y.family {
        return false;
    }
    let keyed = x.keyed_by_expected();
    // An exception check is identified by what it expects: it has a shape only
    // when the expected message is built from a parameter.
    if keyed && !builds_string(&y.expected, &param.names) {
        return false;
    }
    let any = |b: &[(String, Vec<String>)]| !b.is_empty();
    let joined = |a: &Assertion| {
        if keyed {
            return a.expected.clone();
        }
        let mut v = a.subject.clone();
        v.push("\u{0}|".to_string());
        v.extend(a.expected.iter().cloned());
        v
    };
    let (v, w) = (joined(y), joined(x));
    let mut binds = Vec::new();
    if !keyed && match_pattern(&v, &w, &param.names, &mut binds, &any, py) {
        return true;
    }
    if !builds_string(&v, &param.names) {
        return false;
    }
    let (pv, globs) = shape_tokens(&v, &param.names, py);
    let mut names = param.names.clone();
    names.extend(globs.iter().map(|(n, _)| n.clone()));
    let fits = |b: &[(String, Vec<String>)]| {
        !b.is_empty()
            && globs.iter().all(|(n, g)| {
                b.iter().find(|(k, _)| k == n).is_none_or(|(_, v)| matches!(v.as_slice(), [t] if glob_match(g, t)))
            })
    };
    match_pattern(&pv, &w, &names, &mut Vec::new(), &fits, py)
}

/// One row of a table as (column name, value) pairs, in the order written.
/// A positional row takes its names from the table's parameter names.
fn row_vals(param: &Param, row: &Row) -> Vec<(String, Vec<String>)> {
    match row {
        Row::Positional(vals) => vals
            .iter()
            .enumerate()
            .map(|(i, v)| (param.names.get(i).cloned().unwrap_or_default(), v.clone()))
            .collect(),
        Row::Keyed(pairs) => pairs.clone(),
    }
}

/// A row whose cases cannot be read off: a spread (`...more`, `*cases`).
fn opaque_row(r: &[(String, Vec<String>)]) -> bool {
    r.iter().any(|(_, v)| v.first().is_some_and(|t| matches!(t.as_str(), "..." | "*" | "**")))
}

/// Does the row `a` run the case of the row `b`? The same values in order, the
/// same values by column name (columns reordered or the table rewritten in
/// another form), or, when a column was added or dropped, every value of the
/// shorter row in the longer one.
fn same_case(b: &[(String, Vec<String>)], a: &[(String, Vec<String>)]) -> bool {
    let bv: Vec<&Vec<String>> = b.iter().map(|(_, v)| v).collect();
    let av: Vec<&Vec<String>> = a.iter().map(|(_, v)| v).collect();
    if bv == av {
        return true;
    }
    let named = |r: &[(String, Vec<String>)]| r.iter().all(|(n, _)| !n.is_empty());
    let (short, long) = if b.len() <= a.len() { (b, a) } else { (a, b) };
    if named(b) && named(a) && short.iter().all(|p| long.contains(p)) && (b.len() != a.len() || a.iter().all(|p| b.contains(p))) {
        return true;
    }
    if bv.len() != av.len() {
        let (s, l) = if bv.len() < av.len() { (&bv, &av) } else { (&av, &bv) };
        let mut it = l.iter();
        return s.iter().all(|x| it.any(|y| y == x));
    }
    false
}

/// How the rows of a table changed: base rows whose case no longer runs (`lost`),
/// and base rows edited in place, paired with their new form (`changed`).
struct RowDiff {
    lost: Vec<usize>,
    changed: Vec<(usize, usize)>,
}

/// Compare the rows of the base table `pb` with the rows of `pa`. `None` when
/// either table cannot be read row by row. A base row whose case is gone is
/// paired with a new row of the changed table if one is left: a row edited or
/// replaced is not a lost case, so only a net loss of rows is reported.
fn diff_rows(pb: &Param, pa: &Param) -> Option<RowDiff> {
    let (Some(rb), Some(ra)) = (&pb.rows, &pa.rows) else { return None };
    if pb.row_src.len() != rb.len() || pa.row_src.len() != ra.len() {
        return None;
    }
    let vb: Vec<_> = rb.iter().map(|r| row_vals(pb, r)).collect();
    let va: Vec<_> = ra.iter().map(|r| row_vals(pa, r)).collect();
    if vb.iter().chain(&va).any(|r| opaque_row(r)) {
        return None;
    }
    // One new row per old row first, so that a new row equal to two old ones
    // (the tokens of `b"x"` and `"x"` are the same) is not taken for both.
    let mut a_used = vec![false; va.len()];
    let mut gone = Vec::new();
    for (i, row) in vb.iter().enumerate() {
        match (0..va.len()).find(|&j| !a_used[j] && same_case(row, &va[j])) {
            Some(j) => a_used[j] = true,
            None => gone.push(i),
        }
    }
    // A duplicate of a kept row: the same case still runs.
    gone.retain(|&i| !va.iter().any(|a| same_case(&vb[i], a)));
    if gone.is_empty() {
        return Some(RowDiff { lost: Vec::new(), changed: Vec::new() });
    }
    // A copy of a kept row (or of another new one) runs no new case, so it cannot
    // stand in for a lost row. Source text, not tokens: `b"x"` and `"x"` differ there.
    // A row marked skip or xfail runs no case either: an old row edited and marked is lost.
    let src = |k: usize| &pa.row_src[k].1;
    let mut fresh: Vec<usize> = Vec::new();
    for j in (0..va.len()).filter(|&j| !a_used[j] && !pa.row_skipped.get(j).copied().unwrap_or(false)) {
        if !(0..va.len()).any(|k| (a_used[k] || fresh.contains(&k)) && src(k) == src(j)) {
            fresh.push(j);
        }
    }
    // Pair the rows that share the most values first (same column, same value).
    let shared = |i: usize, j: usize| vb[i].iter().zip(&va[j]).filter(|(x, y)| x.1 == y.1).count();
    let mut cands: Vec<(usize, usize, usize)> = gone.iter().flat_map(|&i| fresh.iter().map(move |&j| (i, j, 0))).collect();
    for c in &mut cands {
        c.2 = shared(c.0, c.1);
    }
    cands.sort_by(|x, y| y.2.cmp(&x.2).then(x.0.cmp(&y.0)).then(x.1.cmp(&y.1)));
    let (mut b_done, mut a_done) = (HashSet::new(), HashSet::new());
    let mut changed = Vec::new();
    for (i, j, _) in cands {
        if !b_done.contains(&i) && !a_done.contains(&j) {
            b_done.insert(i);
            a_done.insert(j);
            changed.push((i, j));
        }
    }
    changed.sort_unstable();
    let lost = gone.into_iter().filter(|i| !b_done.contains(i)).collect();
    Some(RowDiff { lost, changed })
}

/// Is `p` the table of a loop that a `break` or `return` always ends in its first pass? The
/// extractors then keep only the first row in `rows` and every row written in `row_src`.
fn stops_after_first_row(p: &Param) -> bool {
    p.rows.as_ref().is_some_and(|r| r.len() < p.row_src.len())
}

const STOPS_AFTER_FIRST_ROW: &str =
    "the loop now always stops in its first pass (a `break` or `return` that every row reaches), so the other rows no longer run";

/// Is the whole table expression a cut of a list: `x.slice(..)`, `x.filter(..)`,
/// `x.splice(..)` or a Python slice `x[a:b]`? A call inside one row does not count.
fn cut_by_code(table: &[String]) -> Option<&'static str> {
    let last = table.len().checked_sub(1)?;
    let close = table[last].as_str();
    let open = match close {
        ")" => "(",
        "]" => "[",
        _ => return None,
    };
    let mut depth = 0usize;
    let start = (0..=last).rev().find(|&i| {
        if table[i] == close {
            depth += 1;
        } else if table[i] == open {
            depth -= 1;
        }
        depth == 0
    })?;
    if start == 0 {
        return None;
    }
    if close == ")" {
        let method = table[start - 1].as_str();
        let dotted = start >= 2 && table[start - 2] == ".";
        return match method {
            "slice" if dotted => Some("`.slice`"),
            "filter" if dotted => Some("`.filter`"),
            "splice" if dotted => Some("`.splice`"),
            _ => None,
        };
    }
    // `[..][:1]`: an index after a list, holding a `:` of its own.
    let mut inner = 0usize;
    table[start + 1..last]
        .iter()
        .any(|t| {
            match t.as_str() {
                "[" | "(" | "{" => inner += 1,
                "]" | ")" | "}" => inner = inner.saturating_sub(1),
                _ => {}
            }
            inner == 0 && t == ":"
        })
        .then_some("a slice")
}

fn is_py(t: &TestCase) -> bool {
    lang::lang_of(&t.file).is_some_and(|l| l.is_py())
}

/// Does the check `x` use one of `names`, as a whole token or inside a string
/// built from it (`${input}`, `f"{value}"`)?
fn uses_param(x: &Assertion, names: &[String]) -> bool {
    x.subject.iter().chain(&x.expected).any(|tok| names.contains(tok))
        || builds_string(&x.subject, names)
        || builds_string(&x.expected, names)
}

/// Does the part of the check `x` that its canon compares read the value of one
/// of `names`: a token that is not a property or keyword of that name (`r.want`,
/// `f(want=1)`), or a string built from it? An exception check's canon is what
/// it expects, so its block does not count.
fn canon_reads(x: &Assertion, names: &[String], py: bool) -> bool {
    let reads = |v: &[String]| {
        v.iter().enumerate().any(|(i, t)| names.contains(t) && !name_position(v, i, py)) || builds_string(v, names)
    };
    reads(&x.expected) || (!x.keyed_by_expected() && reads(&x.subject))
}

/// Is check `j` of the table test `t` written with a parameter of its table in
/// the text its canon compares? A plain test's check of the same text read a
/// local or a global there, so it cannot be the same check. Only for a table
/// whose rows are read: one built in code cannot be compared row by row, so
/// the text is all there is to go on.
fn reads_row(t: &TestCase, j: usize) -> bool {
    t.param.as_ref().is_some_and(|p| p.rows.is_some() && canon_reads(&t.assertions[j], &p.names, is_py(t)))
}

/// For a table built in code, which has no rows to read: does check `j` of `at`
/// read a parameter named like a local of the plain old test `bt` whose value
/// the table's text does not hold (`want = "B"`, then a `want` column that
/// `load_cases()` fills)? Then the same text does not check the same value.
fn reads_old_local(bt: &TestCase, at: &TestCase, j: usize) -> bool {
    let Some(p) = at.param.as_ref().filter(|p| p.rows.is_none()) else { return false };
    bt.locals.iter().any(|(n, v)| {
        p.names.contains(n)
            && canon_reads(&at.assertions[j], std::slice::from_ref(n), is_py(at))
            && !v.iter().all(|t| p.table.contains(t))
    })
}

/// `x` with the values of `row` filled in (see `bind_values`): as written, and
/// with the locals of its test `t` inlined first.
fn bind_check(x: &Assertion, t: &TestCase, row: &[(String, Vec<String>)]) -> (Assertion, Assertion) {
    let py = is_py(t);
    let mut y = x.clone();
    y.subject = bind_values(&x.subject, row, py);
    y.expected = bind_values(&x.expected, row, py);
    let mut z = x.clone();
    z.subject = bind_values(&t.inline_locals(&x.subject), row, py);
    z.expected = bind_values(&t.inline_locals(&x.expected), row, py);
    (y, z)
}

/// The canons of the checks of `t` that use a parameter, with the values of
/// `row` in place of the parameters: as written, and with `t`'s locals inlined.
fn bound_checks(t: &TestCase, row: &[(String, Vec<String>)]) -> Vec<(String, String)> {
    let named: Vec<(String, Vec<String>)> = row.iter().filter(|(n, _)| !n.is_empty()).cloned().collect();
    let names: Vec<String> = named.iter().map(|(n, _)| n.clone()).collect();
    t.assertions
        .iter()
        .filter(|x| real(x) && uses_param(x, &names))
        .map(|x| {
            let (y, z) = bind_check(x, t, &named);
            (y.canon(), z.canon())
        })
        .collect()
}

/// A table turned into plain tests: does `at` make the check `x` of the
/// parameterized test `bt` with the values of one of its rows that ran?
fn made_for_a_row(x: &Assertion, bt: &TestCase, pb: &Param, at: &TestCase) -> bool {
    let Some(rows) = &pb.rows else { return false };
    if !uses_param(x, &pb.names) {
        return false;
    }
    let theirs: HashSet<String> =
        at.assertions.iter().filter(|y| y.level >= x.level).flat_map(|y| [y.canon(), canon_inl(y, at)]).collect();
    rows.iter().enumerate().any(|(i, r)| {
        if pb.row_skipped.get(i).copied().unwrap_or(false) {
            return false;
        }
        let (y, z) = bind_check(x, bt, &row_vals(pb, r));
        theirs.contains(&y.canon()) || theirs.contains(&z.canon())
    })
}

/// A row of a table as written: where it is (line and text, for the report),
/// whether it was marked skip or xfail, and the full rows of values it runs. A
/// row of one table runs itself; a value of one of several stacked
/// `parametrize` marks runs one row per combination with the other marks'
/// values (at most `MAX_COMBOS` are looked at).
struct Case {
    src: (usize, String),
    skipped: bool,
    /// The tokens of the row's own values.
    own: Vec<String>,
    runs: Vec<Vals>,
}

/// The values of one row of a table, by column name.
type Vals = Vec<(String, Vec<String>)>;

const MAX_COMBOS: usize = 64;

fn flat(row: &[(String, Vec<String>)]) -> Vec<String> {
    row.iter().flat_map(|(_, v)| v.iter().cloned()).collect()
}

/// A row of a base table: the test that owns it (a Python test; empty for a JS
/// table, which the tests of a group share), file, line and text.
type RowKey = (String, String, usize, String);
/// Base rows whose case no longer runs: the row, its values, the base tests that ran it.
type LostRows = Vec<(RowKey, Vec<String>, Vec<usize>)>;

fn add_lost(lost: &mut LostRows, key: RowKey, own: Vec<String>, bi: usize) {
    match lost.iter_mut().find(|(k, _, _)| *k == key) {
        Some((_, _, v)) => v.push(bi),
        None => lost.push((key, own, vec![bi])),
    }
}

/// The group a shared row belongs to, or the one test that ran it.
fn group_name(tests: Vec<&TestCase>) -> String {
    if tests.len() > 1 {
        let g = common_groups(&tests);
        if !g.is_empty() {
            return g.join(" > ");
        }
    }
    tests[0].full.clone()
}

/// The checks the tests that run in the changed tree make: canons as written
/// and with locals inlined.
fn after_checks(a: &[&TestCase]) -> HashSet<String> {
    let mut set = HashSet::new();
    for t in a.iter().filter(|t| t.skip.is_none() && !t.todo) {
        for y in t.assertions.iter().filter(|y| real(y)) {
            set.insert(y.canon());
            set.insert(canon_inl(y, t));
        }
    }
    set
}

/// The rows of `p`'s table (or, with `axis`, of that stacked mark) that can be
/// read one by one: written out in the source and holding no spread.
fn readable(p: &Param) -> Option<Vec<Vals>> {
    let rows = p.rows.as_ref()?;
    if p.row_src.len() != rows.len() {
        return None;
    }
    let vals: Vec<_> = rows.iter().map(|r| row_vals(p, r)).collect();
    if vals.iter().any(|r| opaque_row(r)) {
        return None;
    }
    Some(vals)
}

/// The full rows the row `i` of the table `axis` of `p` runs: itself, or for a
/// stacked mark, combined with the other marks' rows that run.
fn combos(p: &Param, axis: Option<usize>, i: usize) -> Option<Vec<Vals>> {
    let Some(k) = axis else {
        return Some(vec![readable(p)?.swap_remove(i)]);
    };
    let mut out: Vec<Vals> = vec![Vec::new()];
    for (j, ax) in p.axes.iter().enumerate() {
        let rows = readable(ax)?;
        let pick: Vec<&Vals> = if j == k {
            vec![rows.get(i)?]
        } else {
            rows.iter().enumerate().filter(|(r, _)| !ax.row_skipped.get(*r).copied().unwrap_or(false)).map(|(_, v)| v).collect()
        };
        let mut next = Vec::new();
        'outer: for base in &out {
            for v in &pick {
                if next.len() >= MAX_COMBOS {
                    break 'outer;
                }
                let mut r = base.clone();
                r.extend(v.iter().cloned());
                next.push(r);
            }
        }
        out = next;
    }
    Some(out)
}

/// Every row of `p` as a `Case`: the rows of its table, or the values of each of
/// its stacked marks. `None` when a table cannot be read row by row.
fn cases(p: &Param) -> Option<Vec<Case>> {
    let mut out = Vec::new();
    if p.axes.is_empty() {
        for (i, row) in readable(p)?.into_iter().enumerate() {
            let skipped = p.row_skipped.get(i).copied().unwrap_or(false);
            out.push(Case { src: p.row_src[i].clone(), skipped, own: flat(&row), runs: vec![row] });
        }
        return Some(out);
    }
    for (k, ax) in p.axes.iter().enumerate() {
        for (i, row) in readable(ax)?.into_iter().enumerate() {
            let skipped = ax.row_skipped.get(i).copied().unwrap_or(false);
            out.push(Case { src: ax.row_src[i].clone(), skipped, own: flat(&row), runs: combos(p, Some(k), i)? });
        }
    }
    Some(out)
}

/// Do the tables `pb` and `pa` set a parameter of the same name, or hold a row
/// with the same case?
fn related(pb: &Param, pa: &Param) -> bool {
    if pb.names.iter().any(|n| pa.names.contains(n)) {
        return true;
    }
    let (Some(rb), Some(ra)) = (&pb.rows, &pa.rows) else { return false };
    let va: Vec<Vals> = ra.iter().map(|r| row_vals(pa, r)).collect();
    rb.iter().any(|r| {
        let r = row_vals(pb, r);
        va.iter().any(|a| same_case(&r, a))
    })
}

/// Stacked marks of the base and the changed test, paired by the parameters
/// they set (marks may be reordered). `None` unless both tests have the same
/// marks.
fn pair_axes(pb: &Param, pa: &Param) -> Option<Vec<(usize, usize)>> {
    if pb.axes.len() < 2 || pb.axes.len() != pa.axes.len() {
        return None;
    }
    let key = |p: &Param| {
        let mut n = p.names.clone();
        n.sort();
        n
    };
    let mut out = Vec::new();
    for (i, b) in pb.axes.iter().enumerate() {
        let hits: Vec<usize> = (0..pa.axes.len()).filter(|&j| key(&pa.axes[j]) == key(b)).collect();
        match hits.as_slice() {
            [j] => out.push((i, *j)),
            _ => return None,
        }
    }
    Some(out)
}

/// The longest run of group names that every test in `tests` sits in.
fn common_groups(tests: &[&TestCase]) -> Vec<String> {
    let Some(first) = tests.first() else { return Vec::new() };
    let mut n = first.groups.len();
    for t in &tests[1..] {
        n = n.min(first.groups.iter().zip(&t.groups).take_while(|(x, y)| x == y).count());
    }
    first.groups[..n].to_vec()
}

/// A skip that always applies. A conditional one (`skipif`, `skipIf(cond)`,
/// `runIf`) still runs the test somewhere, so the test still counts.
fn always_off(t: &TestCase) -> bool {
    if t.todo {
        return true;
    }
    match &t.skip {
        None => false,
        Some(s) => {
            let l = s.to_ascii_lowercase();
            let conditional = ["skipif", "skipunless", "runif", "conditional", "importorskip"].iter().any(|m| l.contains(m));
            // Only a skip that is recognisably unconditional counts. A marker reached
            // through an alias (`@needs_db`) may be conditional, so the test counts.
            let known = ["skip", "xit", "xtest", "xdescribe", "xcontext", "todo", "xfail", "expectedfailure", "__test__", "expects failure", "never runs"]
                .iter()
                .any(|m| l.contains(m));
            known && !conditional
        }
    }
}

/// Does a row of `at`'s table that is marked skip or xfail turn off a case that ran in the
/// base? A new row marked so turns off nothing. A marked row counts when it holds the values
/// of a base row that ran (the column that marks it aside), when the plain base test made one
/// of its checks only with the values of a marked row, or when no row runs at all. Tables that
/// cannot be read row by row are judged by their number of marked rows.
fn skips_a_case_that_ran(bt: &TestCase, at: &TestCase) -> bool {
    let by_count = at.param_skips > bt.param_skips;
    let marked = |p: &Param, i: usize| p.row_skipped.get(i).copied().unwrap_or(false);
    let rows_of = |p: &Param| -> Option<Vec<Vals>> {
        let rows: Vec<Vals> = p.rows.as_ref()?.iter().map(|r| row_vals(p, r)).collect();
        (p.axes.is_empty() && !rows.iter().any(|r| opaque_row(r))).then_some(rows)
    };
    let Some(pa) = &at.param else { return by_count };
    let Some(va) = rows_of(pa).filter(|_| pa.row_skipped.iter().any(|s| *s)) else { return by_count };
    let Some(pb) = &bt.param else {
        if (0..va.len()).all(|i| marked(pa, i)) {
            return true;
        }
        // A plain test made a table: its case is one of the rows.
        let checks: Vec<&Assertion> = bt.assertions.iter().filter(|x| real(x)).collect();
        if checks.is_empty() {
            return by_count;
        }
        let (ys, ol) = (table_checks(at), OldLocals::of(bt));
        return checks.iter().any(|x| {
            let x = Forms::old(x, bt, &ol);
            ys.iter().any(|y| pattern_match(&x, y, pa, bt, true)) && !ys.iter().any(|y| pattern_match(&x, y, pa, bt, false))
        });
    };
    let Some(vb) = rows_of(pb) else { return by_count };
    let ran = |j: usize| !marked(pb, j);
    if (0..va.len()).all(|i| marked(pa, i)) && (0..vb.len()).any(ran) {
        return true;
    }
    va.iter()
        .enumerate()
        .filter(|(i, _)| marked(pa, *i))
        .any(|(_, a)| vb.iter().enumerate().any(|(j, b)| ran(j) && same_unless_marked(b, a)))
}

/// Are both versions of the test skipped on one condition only, the same one (see
/// `TestCase::skip_if`)?
fn same_skip_condition(bt: &TestCase, at: &TestCase) -> bool {
    bt.skip_if.as_ref().is_some_and(|c| !c.is_empty() && at.skip_if.as_ref() == Some(c))
}

/// `same_case`, leaving out the columns where the base row `b` holds nothing (`""`, `false`,
/// `nil`, or no such column) and `a` holds something: the column that marks a row skipped.
fn same_unless_marked(b: &[(String, Vec<String>)], a: &[(String, Vec<String>)]) -> bool {
    if same_case(b, a) {
        return true;
    }
    let unset = |v: &[String]| matches!(v, [t] if t == "S:" || t == "false" || t == "nil");
    let dropped: Vec<&str> = a
        .iter()
        .filter(|(k, v)| !k.is_empty() && b.iter().find(|(n, _)| n == k).is_some_and(|(_, w)| unset(w) && w != v))
        .map(|(k, _)| k.as_str())
        .collect();
    if dropped.is_empty() {
        return false;
    }
    let keep = |r: &[(String, Vec<String>)]| r.iter().filter(|(k, _)| !dropped.contains(&k.as_str())).cloned().collect::<Vec<_>>();
    same_case(&keep(b), &keep(a))
}

/// Is `y` the same check as `x` written on a renamed or rebuilt value?
/// Same kind of check, and either the same expectation, the same constant-only
/// shape (an expected message), or a value that is mostly the same once local
/// variables are inlined.
fn same_check_other_value(x: &Assertion, bt: &TestCase, y: &Assertion, at: &TestCase) -> bool {
    if x.family != y.family || x.keyed_by_expected() {
        return false;
    }
    // Every boolean check expects `true` or `false`: that alone does not make
    // `x.is_open() == true` and `Boolean.TRUE == true` the same check.
    if !x.expected.is_empty() && x.expected == y.expected && polarity(x).is_none() {
        return true;
    }
    if x.literal_subject() && y.literal_subject() {
        return true;
    }
    let xs = bt.inline_locals(&x.subject);
    let ys = at.inline_locals(&y.subject);
    !xs.is_empty() && lang::similarity(&xs, &ys) >= 0.6
}

struct Engine<'r, 'x> {
    b: &'x [&'x TestCase],
    a: &'x [&'x TestCase],
    report: &'r mut Report,
    pool_used: HashSet<(usize, usize)>,
    sources: Sources<'x>,
}

struct PairState {
    bi: usize,
    ai: usize,
    left: Vec<usize>,
    /// After-side assertions matched exactly in step 1.
    exact: Vec<bool>,
    used: Vec<bool>,
}

/// `t = total(x); expect(t).toEqual(total(x))` compares the code with itself. Only
/// this direction: `expect(count()).toBe(before)` checks that nothing changed.
fn flag_self_checks(test: &mut TestCase) {
    let flags: Vec<bool> = test
        .assertions
        .iter()
        .map(|a| {
            a.level > 0
                && a.family == "eq"
                && a.symmetric
                && matches!(a.subject.as_slice(), [name] if test.locals.iter().any(|(n, _)| n == name))
                && a.expected.iter().any(|t| t == "(")
                && test.inline_locals(&a.subject) == a.expected
        })
        .collect();
    for (a, flagged) in test.assertions.iter_mut().zip(flags) {
        if flagged {
            a.level = 0;
            a.note = Some("compares the result of the code with the same call".into());
        }
    }
}

/// The comma-separated parts of a token list, outside brackets.
fn parts(tokens: &[String]) -> Vec<&[String]> {
    let mut found = Vec::new();
    let (mut depth, mut start) = (0i32, 0);
    for (i, t) in tokens.iter().enumerate() {
        match t.as_str() {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => depth -= 1,
            "," if depth == 0 => {
                found.push(&tokens[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    found.push(&tokens[start..]);
    found
}

fn number(tokens: &[String]) -> Option<f64> {
    let text = tokens.concat().replace('_', "");
    let text = text.trim_end_matches("f64").trim_end_matches("f32");
    text.parse().ok()
}

/// Why `y` in `at` accepts more than `x` in `bt` did, although both checks are of
/// the same strength: a wider tolerance, or an expected value that the code under
/// test now computes itself.
fn loosened(bt: &TestCase, x: &Assertion, at: &TestCase, y: &Assertion) -> Option<String> {
    if x.family != y.family {
        return None;
    }
    let whole = |a: &Assertion| a.subject.iter().chain(&a.expected).cloned().collect::<Vec<_>>();
    if let Some((was, now)) = named_tolerance_grown(&whole(x), &whole(y)) {
        return Some(format!("the tolerance was widened: {was} is now {now}"));
    }
    // `abs(a - b) < 1e-9`
    if matches!(x.family.as_str(), "lt" | "le")
        && x.subject == y.subject
        && x.subject.iter().any(|t| t == "abs")
        && let (Some(was), Some(now)) = (number(&x.expected), number(&y.expected))
        && now > was
        && now >= was * 10.0
    {
        return Some(format!("the tolerance was widened: {was} is now {now}"));
    }
    if x.family == "eq" {
        let literal = |t: &[String]| number(t).is_some() || matches!(t, [s] if s.starts_with("S:"));
        let (subject, expected) = (at.inline_locals(&y.subject), at.inline_locals(&y.expected));
        return (literal(&bt.inline_locals(&x.expected)) && subject == expected && subject.iter().any(|t| t == "("))
            .then(|| "the expected value is now computed by the same call that is checked".to_string());
    }
    tolerance_widened(x, y)
}

/// `rel_tol=1e-9` become `rel_tol=0.9`: the same tokens but for named tolerances,
/// each at least ten times as large.
fn named_tolerance_grown(old: &[String], new: &[String]) -> Option<(f64, f64)> {
    const NAMES: &[&str] = &["rel", "abs", "rel_tol", "abs_tol", "delta", "epsilon", "max_relative", "tolerance"];
    if old.len() != new.len() {
        return None;
    }
    let mut grown = None;
    for i in 0..old.len() {
        if old[i] == new[i] {
            continue;
        }
        if i < 2 || old[i - 1] != "=" || !NAMES.contains(&old[i - 2].as_str()) {
            return None;
        }
        let (was, now) = (number(&old[i..=i])?, number(&new[i..=i])?);
        if !(now > was && now >= was * 10.0) {
            return None;
        }
        grown = Some((was, now));
    }
    grown
}

/// A comparison within a tolerance that now accepts more: fewer digits or places,
/// or a tolerance at least ten times as large.
fn tolerance_widened(x: &Assertion, y: &Assertion) -> Option<String> {
    if x.family != "close" {
        return None;
    }
    let (old, new) = (parts(&x.expected), parts(&y.expected));
    if old.first() != new.first() || old.len() > new.len().max(2) || new.len() < 2 {
        return None;
    }
    let digits = y.text.contains("toBeCloseTo") || y.text.contains("places") || (y.text.contains("AlmostEqual") && !y.text.contains("delta"));
    let was = old.get(1).and_then(|t| number(t));
    let now = number(new.get(1)?)?;
    let (was, widened) = if digits {
        // `toBeCloseTo` checks 2 digits by default, `assertAlmostEqual` 7 places.
        let was = was.unwrap_or(if y.text.contains("toBeCloseTo") { 2.0 } else { 7.0 });
        (was, now < was)
    } else {
        // `pytest.approx` allows a relative 1e-6 by default.
        let was = match was {
            Some(w) => w,
            None if y.text.contains("approx(") => 1e-6,
            None => return None,
        };
        (was, now > was && now >= was * 10.0)
    };
    widened.then(|| format!("the tolerance was widened: {was} is now {now}"))
}

fn weaker_why(b: &Assertion, a: &Assertion) -> String {
    if a.level == 0 {
        match &a.note {
            Some(n) => format!("replaced by a check that always passes ({n})"),
            None => "replaced by a check that always passes".to_string(),
        }
    } else {
        let mut s = format!("strict check (level {}) replaced by a looser one (level {})", b.level, a.level);
        if let Some(n) = &a.note {
            s.push_str(&format!("; {n}"));
        }
        s
    }
}

impl<'r, 'x> Engine<'r, 'x> {
    fn weakened(&mut self, bt: &TestCase, at: &TestCase, b: &Assertion, a: Option<&Assertion>, why: String) {
        self.report.push(Item {
            rule: Rule::WeakenedAssertion,
            file: at.file.clone(),
            line: a.map(|x| x.line).unwrap_or(at.line),
            test: at.full.clone(),
            before_line: Some(b.line),
            before: b.text.clone(),
            after_line: a.map(|x| x.line),
            after: a.map(|x| x.text.clone()).unwrap_or_else(|| "(removed)".to_string()),
            why: if bt.full != at.full { format!("{why} (test was `{}` in the base)", bt.full) } else { why },
        });
    }

    fn disabled(&self, bt: &TestCase, at: &TestCase) -> Option<String> {
        if always_off(bt) {
            return None;
        }
        // Skipped on the same condition in another form: `if cond: return` became `@skipif(cond)`.
        let same_condition = same_skip_condition(bt, at);
        if let Some(s) = &at.skip
            && !same_condition
        {
            // A conditional skip kept as it was is not new; one made unconditional is.
            let same = bt.skip.as_deref() == Some(s.as_str());
            if bt.skip.is_none() || (!same && always_off(at)) {
                return Some(format!("now skipped: {s}"));
            }
        }
        if let Some(r) = &at.removed_if
            && bt.skip.is_none()
            && bt.removed_if.is_none()
            && !same_condition
        {
            return Some(format!("now taken away under a condition: {r}"));
        }
        if at.todo {
            return Some("replaced by a todo".to_string());
        }
        if skips_a_case_that_ran(bt, at) {
            return Some("a parameter case is now marked skip or xfail".to_string());
        }
        if at.early_return.is_some() && bt.early_return.is_none() && !bt.guarded && !same_condition {
            return Some("now returns early, before any assertion runs".to_string());
        }
        None
    }

    /// Warn about checks that ran every time in the base and now may not check
    /// the code: under a new `if`, after a new conditional `return` or `continue`,
    /// or on a constant. `same` pairs each kept check of `bt` with its copy in `at`.
    /// A plain test folded into a table test is left alone: its `if`s pick rows.
    fn warn_newly_guarded(&mut self, bt: &TestCase, at: &TestCase, same: &[(usize, usize)]) {
        if bt.param.is_none() && at.param.is_some() {
            return;
        }
        // `@skipif(cond)` written as `if cond: return`: that `return` skips what the marker did.
        // A check records the first guard it is behind only, so this holds only when the
        // body has no other way to leave.
        let leaves = at.body.iter().filter(|t| matches!(t.as_str(), "return" | "continue" | "break")).count()
            + at.body.windows(3).filter(|w| matches!(w, [p, d, s] if p == "pytest" && d == "." && s == "skip")).count();
        if same_skip_condition(bt, at)
            && leaves == 1
            && let Some(l) = at.early_return
        {
            let same: Vec<(usize, usize)> =
                same.iter().copied().filter(|&(_, j)| at.assertions[j].guard.is_none_or(|(_, at_line)| at_line != l)).collect();
            self.push_guarded(bt, at, &same);
            return;
        }
        self.push_guarded(bt, at, same);
    }

    /// The checks of `bt` (by index) folded into the table of `at`, paired with the check of
    /// `at` that makes each, when every check of `at` that makes it can be skipped and it could
    /// not: a row that `continue`s past it, an `if` around it, a `break` that ends the loop.
    /// `ys` are the checks of `at` (see `table_checks`).
    fn folded_behind_guard(bt: &TestCase, at: &TestCase, ys: &[Forms], param: &Param, checks: &[usize]) -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        let ol = OldLocals::of(bt);
        for &i in checks {
            let x = &bt.assertions[i];
            if x.guard.is_some() {
                continue;
            }
            let x = Forms::old(x, bt, &ol);
            let mut makes = (0..ys.len()).filter(|&j| pattern_match(&x, &ys[j], param, bt, false));
            let Some(first) = makes.next() else { continue };
            if at.assertions[first].guard.is_some() && makes.all(|j| at.assertions[j].guard.is_some()) {
                out.push((i, first));
            }
        }
        out
    }

    /// Warn about each check of `bt` that `same` pairs with a check of `at` that may now not
    /// run, when it ran every time in the base.
    fn push_guarded(&mut self, bt: &TestCase, at: &TestCase, same: &[(usize, usize)]) {
        // One warning per guard: a new `return` can put twenty checks behind it.
        let mut guards: Vec<((crate::suite::Guard, usize), usize, usize, usize)> = Vec::new();
        for &(i, j) in same {
            let (None, Some(guard)) = (bt.assertions[i].guard, at.assertions[j].guard) else { continue };
            match guards.iter_mut().find(|g| g.0 == guard) {
                Some(g) => g.3 += 1,
                None => guards.push((guard, i, j, 1)),
            }
        }
        for ((guard, line), i, j, count) in guards {
            let (x, y) = (&bt.assertions[i], &at.assertions[j]);
            let why = guard.why(line);
            let why = match count {
                1 => format!("the check {why}"),
                n => format!("this check {why}; {} more {} the same", n - 1, if n == 2 { "does" } else { "do" }),
            };
            self.report.push(Item {
                rule: Rule::SkippableCheck,
                file: at.file.clone(),
                line: y.line,
                test: at.full.clone(),
                before_line: Some(x.line),
                before: x.text.clone(),
                after_line: Some(y.line),
                after: y.text.clone(),
                why,
            });
        }
    }

    fn push_disabled(&mut self, bt: &TestCase, at: &TestCase, why: String) {
        self.report.push(Item {
            rule: Rule::DisabledTest,
            file: at.file.clone(),
            line: at.early_return.filter(|_| why.contains("returns early")).unwrap_or(at.line),
            test: at.full.clone(),
            before_line: Some(bt.line),
            before: bt.header.clone(),
            after_line: Some(at.line),
            after: at.header.clone(),
            why,
        });
    }

    fn compare(
        &mut self,
        m: &Matching,
        before_files: &[FileTests],
        after_files: &[FileTests],
        deleted_sources: &[String],
        added_other: &[(String, String)],
    ) {
        let (b, a) = (self.b, self.a);
        let mut states: Vec<PairState> = Vec::new();

        for (bi, &bt) in b.iter().enumerate() {
            let Some(ai) = m.pair[bi] else { continue };
            let at = a[ai];
            if let Some(why) = self.disabled(bt, at) {
                self.push_disabled(bt, at, why);
                continue;
            }
            if always_off(bt) {
                continue;
            }
            // Step 1: the same check, at least as strong. First as written, then
            // with local variables inlined (a renamed local is not a change).
            // A plain test folded into a table: a check that reads a parameter
            // of the table is not the old check of the same text, where that
            // name was a local or a global (`want = "B"`, then `assert got ==
            // want`): it reads each row, so the rows are compared (step 2). A
            // table built in code has no rows: there only a local of the old
            // test whose value the table's text lacks rules the text out.
            let row_read = |j: usize| bt.param.is_none() && (reads_row(at, j) || reads_old_local(bt, at, j));
            let same_text = |j: usize, c: &str| at.assertions[j].canon() == c && !row_read(j);
            let mut used = vec![false; at.assertions.len()];
            let mut left = Vec::new();
            let mut same: Vec<(usize, usize)> = Vec::new();
            for (i, x) in bt.assertions.iter().enumerate() {
                if !real(x) {
                    continue;
                }
                let c = x.canon();
                let hit = (0..at.assertions.len()).find(|&j| !used[j] && at.assertions[j].level >= x.level && same_text(j, &c));
                match hit {
                    Some(j) => {
                        used[j] = true;
                        same.push((i, j));
                    }
                    None => left.push(i),
                }
            }
            left.retain(|&i| {
                let x = &bt.assertions[i];
                let c = canon_inl(x, bt);
                let hit = (0..at.assertions.len()).find(|&j| {
                    let y = &at.assertions[j];
                    !used[j]
                        && y.level >= x.level
                        && canon_inl(y, at) == c
                        && !row_read(j)
                });
                match hit {
                    Some(j) => {
                        used[j] = true;
                        same.push((i, j));
                        false
                    }
                    None => true,
                }
            });
            self.warn_newly_guarded(bt, at, &same);
            let exact = used.clone();
            states.push(PairState { bi, ai, left, exact, used });
        }
        let state_of: HashMap<usize, usize> = states.iter().enumerate().map(|(k, s)| (s.ai, k)).collect();

        // The pool: assertions in new tests that run, and new assertions in kept
        // tests. A new skipped or todo test runs nothing, so it cannot receive a move.
        let mut pool: HashMap<String, Vec<(usize, usize)>> = HashMap::new();
        for (ai, at) in a.iter().enumerate() {
            let st = state_of.get(&ai).map(|&k| &states[k]);
            if m.taken[ai] && st.is_none() {
                continue; // a disabled pair: its assertions do not count
            }
            if !m.taken[ai] && (at.skip.is_some() || at.todo) {
                continue;
            }
            for (j, x) in at.assertions.iter().enumerate() {
                let fresh = st.is_none_or(|s| !s.exact[j]);
                if fresh && real(x) && x.level > 0 {
                    pool.entry(x.canon()).or_default().push((ai, j));
                    let ci = canon_inl(x, at);
                    if ci != x.canon() {
                        pool.entry(ci).or_default().push((ai, j));
                    }
                }
            }
        }

        let in_pool: HashSet<(usize, usize)> = pool.values().flatten().copied().collect();

        // A plain test paired with a parameterized one: if one of its checks has the
        // table's shape but its values are not in any row, the old case was dropped,
        // unless another test that runs now makes the same check (step 4 takes it).
        let mut dropped: Vec<usize> = Vec::new();
        for (k, st) in states.iter().enumerate() {
            let (bt, at) = (b[st.bi], a[st.ai]);
            let (None, Some(param)) = (&bt.param, &at.param) else { continue };
            let (ys, ol) = (table_checks(at), OldLocals::of(bt));
            let moved = |x: &Assertion| {
                [x.canon(), canon_inl(x, bt)].iter().any(|c| {
                    pool.get(c).is_some_and(|l| {
                        l.iter().any(|&(ai, j)| ai != st.ai && a[ai].assertions[j].level >= x.level && !reads_row(a[ai], j))
                    })
                })
            };
            // A lost check whose values a row holds once read through a local the
            // new test does not settle: the case may run, on another value.
            let mut through_local = false;
            let lost = st.left.iter().any(|&i| {
                if moved(&bt.assertions[i]) {
                    return false;
                }
                let x = Forms::old(&bt.assertions[i], bt, &ol);
                let gone = !ys.iter().any(|y| pattern_match(&x, y, param, bt, true))
                    && ys.iter().flat_map(Forms::all).any(|y| shape_match(x.raw, y, param, is_py(at)));
                if gone {
                    through_local = ys
                        .iter()
                        .flat_map(Forms::all)
                        .any(|y| x.all().any(|x| pattern_match_once(x, y, param, bt, true).is_some()));
                }
                gone
            });
            if lost {
                dropped.push(k);
                self.report.push(Item {
                    rule: Rule::DeletedTest,
                    file: bt.file.clone(),
                    line: bt.line,
                    test: bt.full.clone(),
                    before_line: Some(bt.line),
                    before: bt.header.clone(),
                    after_line: Some(at.line),
                    after: at.header.clone(),
                    why: if stops_after_first_row(param) {
                        STOPS_AFTER_FIRST_ROW.to_string()
                    } else if through_local {
                        "now loops over a table, but its check reads a local that may not hold the value the old test checked".to_string()
                    } else if at.full == bt.full {
                        "now loops over a table that does not hold the values it checked".to_string()
                    } else {
                        format!("merged into `{}`, but its values are not in the table", at.full)
                    },
                });
            }
        }
        for k in dropped.into_iter().rev() {
            states.remove(k);
        }

        self.table_rows(&states, before_files, deleted_sources);

        // Step 2: parameterized. Step 3: same value checked.
        for st in &mut states {
            let (bt, at) = (b[st.bi], a[st.ai]);
            if let Some(param) = &at.param {
                let (ys, ol) = (table_checks(at), OldLocals::of(bt));
                let guarded = Self::folded_behind_guard(bt, at, &ys, param, &st.left);
                self.push_guarded(bt, at, &guarded);
                // A table check that makes old checks through its rows is used: it
                // is not the rewritten form of another value (step 4).
                let mut made = vec![false; ys.len()];
                st.left.retain(|&i| {
                    let x = Forms::old(&bt.assertions[i], bt, &ol);
                    let mut hit = false;
                    for (j, y) in ys.iter().enumerate() {
                        if pattern_match(&x, y, param, bt, false) {
                            made[j] = true;
                            hit = true;
                        }
                    }
                    !hit
                });
                for (used, made) in st.used.iter_mut().zip(made) {
                    *used |= made;
                }
            } else if let Some(pb) = &bt.param {
                // The table became plain tests: this one makes the check for one of its rows.
                st.left.retain(|&i| !made_for_a_row(&bt.assertions[i], bt, pb, at));
            }
            let mut keep = Vec::new();
            for &i in &st.left {
                let x = &bt.assertions[i];
                if x.subject.is_empty() && !x.keyed_by_expected() {
                    keep.push(i);
                    continue;
                }
                let key = x.subject_key();
                // Exception checks share one key (`<raises>`): of several, the one
                // whose block runs the most similar code is the counterpart.
                let block_sim = |j: usize| {
                    if x.keyed_by_expected() { lang::similarity(&x.subject, &at.assertions[j].subject) } else { 0.0 }
                };
                let fam_differs = |j: usize| (at.assertions[j].family != x.family) as u8;
                let cand = (0..at.assertions.len())
                    .filter(|&j| !st.used[j] && at.assertions[j].subject_key() == key)
                    .min_by(|&j, &k| fam_differs(j).cmp(&fam_differs(k)).then(block_sim(k).total_cmp(&block_sim(j))));
                let Some(j) = cand else {
                    keep.push(i);
                    continue;
                };
                st.used[j] = true;
                self.pool_used.insert((st.ai, j));
                let y = &at.assertions[j];
                let y_level = if x.keyed_by_expected() && x.level == 3 && message_checked_after(at, j) {
                    y.level.max(3)
                } else {
                    y.level
                };
                if y_level < x.level {
                    self.weakened(bt, at, x, Some(y), weaker_why(x, y));
                } else if x.family == "truthy" && y.family == "not_null" && lang_of(&at.file) == Some(Lang::Java) {
                    // `assertTrue(b)` that became `assertNotNull(b)`: `false` is not null, and
                    // a `boolean` never is. (In Python `assert x` to `assert x is not None` is
                    // the usual honest way to narrow an `Optional`, so it stays out.)
                    self.weakened(bt, at, x, Some(y), "a check that the value is true replaced by one that it is not null, which `false` passes".to_string());
                } else if y_level == x.level && let Some(why) = loosened(bt, x, at, y) {
                    self.weakened(bt, at, x, Some(y), why);
                } else if (y_level == x.level && y.family == x.family && y.expected != x.expected) || opposite(x, y) {
                    // A flip (`assert x` to `assert not x`) is listed even when the new
                    // form is the stricter one (`!= 0` to `== 0`).
                    self.report.push(Item {
                        rule: Rule::ChangedExpectedValue,
                        file: at.file.clone(),
                        line: y.line,
                        test: at.full.clone(),
                        before_line: Some(x.line),
                        before: x.text.clone(),
                        after_line: Some(y.line),
                        after: y.text.clone(),
                        why: "same check on the same value now expects something else".to_string(),
                    });
                }
            }
            st.left = keep;
        }

        // Deleted tests, unless split or moved into other tests.
        let mut rows_lost: LostRows = Vec::new();
        let mut checks_made: Option<HashSet<String>> = None;
        for (bi, &bt) in b.iter().enumerate() {
            if m.pair[bi].is_some() {
                continue;
            }
            if let Some(ai) = m.merged[bi] {
                let at = a[ai];
                if bt.skip.is_none() && !bt.todo {
                    if at.skip.is_some() {
                        let why = format!("merged into `{}`, which is skipped", at.full);
                        self.push_disabled(bt, at, why);
                    } else if m.merged_skipped[bi] {
                        let why = format!("merged into `{}`, but its row there is marked skip or xfail", at.full);
                        self.push_disabled(bt, at, why);
                    } else if let Some(param) = &at.param {
                        let checks: Vec<usize> = (0..bt.assertions.len()).filter(|&i| real(&bt.assertions[i])).collect();
                        let guarded = Self::folded_behind_guard(bt, at, &table_checks(at), param, &checks);
                        self.push_guarded(bt, at, &guarded);
                    }
                }
                continue;
            }
            if always_off(bt) {
                continue; // it did not run in the base either
            }
            let checks: Vec<&Assertion> = bt.assertions.iter().filter(|x| real(x)).collect();
            if !checks.is_empty() {
                let mut claimed = Vec::new();
                let all = checks.iter().all(|x| match self.take_from_pool(&pool, x, bt, &claimed) {
                    Some(k) => {
                        claimed.push(k);
                        true
                    }
                    None => false,
                });
                if all {
                    self.pool_used.extend(claimed);
                    continue;
                }
                // A table turned into plain tests: only the rows left behind are lost.
                if let Some(cases) = self.table_into_tests(bt, &mut checks_made) {
                    let owner = if is_py(bt) { bt.full.clone() } else { String::new() };
                    for c in cases {
                        add_lost(&mut rows_lost, (owner.clone(), bt.file.clone(), c.src.0, c.src.1), c.own, bi);
                    }
                    continue;
                }
                if self.split_with_changed_values(&pool, &in_pool, bt, &checks) {
                    continue;
                }
            }
            let reason = deletion_reason(bt, after_files, added_other);
            let gone = self.gone_with_source(bt, &test_uses(bt), before_files, deleted_sources);
            self.report.push(Item {
                rule: if gone.is_some() { Rule::DeletedWithSource } else { Rule::DeletedTest },
                file: bt.file.clone(),
                line: bt.line,
                test: bt.full.clone(),
                before_line: Some(bt.line),
                before: bt.header.clone(),
                after_line: None,
                after: "(no longer exists)".to_string(),
                why: match gone {
                    Some(g) => format!("{reason}; {g}"),
                    None => reason,
                },
            });
        }
        self.push_lost_rows(rows_lost, before_files, deleted_sources);

        // Step 4: what is still unaccounted for in kept tests.
        for st in &mut states {
            let (bt, at) = (b[st.bi], a[st.ai]);
            let mut presence: Option<Presence> = None;
            // Each new check's tokens and terms, read once for all old checks.
            let hays: Vec<OnceCell<Vec<String>>> = at.assertions.iter().map(|_| OnceCell::new()).collect();
            let terms: Vec<OnceCell<Option<Terms>>> = at.assertions.iter().map(|_| OnceCell::new()).collect();
            for &i in &st.left {
                let x = &bt.assertions[i];
                if let Some(k) = self.take_from_pool(&pool, x, bt, &[]) {
                    self.pool_used.insert(k);
                    continue;
                }
                if is_presence(x) && presence.get_or_insert_with(|| Presence::new(bt, at)).covers(x) {
                    continue;
                }
                if !x.subject.is_empty() {
                    let mut strong = false;
                    let mut weak: Option<(&Assertion, u8)> = None;
                    for (j, y) in at.assertions.iter().enumerate() {
                        if st.exact[j] && y.subject_key() != x.subject_key() {
                            continue;
                        }
                        let hay = hays[j].get_or_init(|| y.subject.iter().chain(&y.expected).cloned().collect());
                        if contains_value(hay, &x.subject) {
                            // `is_valid(total) == true` says one thing about `total`,
                            // no more than `assert is_valid(total)` does. A true check
                            // joined to others by `&&` still requires it. (The cap only
                            // matters when both checks are stronger than that.)
                            let capped = x.level > 1
                                && y.level > 1
                                && y.subject != x.subject
                                && polarity(y).is_some()
                                && !terms[j].get_or_init(|| Terms::of(y)).as_ref().is_some_and(|t| t.hold(x));
                            let level = if capped { 1 } else { y.level };
                            if st.exact[j] && other_part(x, y) {
                                // `"path=/foo" in cookie`, kept as it was, already sat next to
                                // `"httponly" in cookie` and says nothing about it. A new or
                                // rewritten check may be the new form of the removed one.
                            } else if level >= x.level {
                                strong = true;
                            } else if length_contradicts(x, y) {
                                // `recorded == []` and `len(recorded) == 1` describe the
                                // value at different moments: not a looser form of it.
                            } else if weak.is_none_or(|(_, l)| level > l) {
                                weak = Some((y, level));
                            }
                        }
                    }
                    if strong {
                        continue;
                    }
                    if let Some((y, level)) = weak {
                        let why = if level < y.level {
                            format!("strict check (level {}) replaced by a true-or-false check of an expression that uses the value (level {level})", x.level)
                        } else {
                            weaker_why(x, y)
                        };
                        self.weakened(bt, at, x, Some(y), why);
                        continue;
                    }
                }
                // A check on the caught exception (`"msg" in str(excinfo.value)`,
                // `exc_info.errisinstance(E)`) is covered by an exception check that is
                // at least as strict: `pytest.raises(E, match=...)` or a narrower `E`.
                if x.family == "raises_detail"
                    && at.assertions.iter().any(|y| matches!(y.family.as_str(), "raises" | "warns") && y.level >= x.level.max(2))
                {
                    continue;
                }
                // The same kind of check, rewritten on a renamed or rebuilt value.
                let other = (0..at.assertions.len()).find(|&j| {
                    !st.used[j] && !st.exact[j] && same_check_other_value(x, bt, &at.assertions[j], at)
                });
                if let Some(j) = other {
                    st.used[j] = true;
                    let y = &at.assertions[j];
                    if y.level < x.level {
                        self.weakened(bt, at, x, Some(y), weaker_why(x, y));
                    } else if let Some(why) = loosened(bt, x, at, y) {
                        self.weakened(bt, at, x, Some(y), why);
                    } else {
                        self.report.push(Item {
                            rule: Rule::ChangedExpectedValue,
                            file: at.file.clone(),
                            line: y.line,
                            test: at.full.clone(),
                            before_line: Some(x.line),
                            before: x.text.clone(),
                            after_line: Some(y.line),
                            after: y.text.clone(),
                            why: "the same kind of check now looks at a different value or expects something else".to_string(),
                        });
                    }
                    continue;
                }
                self.weakened(bt, at, x, None, "assertion removed; nothing else in the test checks this value".to_string());
            }
        }
    }

    /// A deleted test split into new tests that check the same values, where some
    /// of those values are now expected to be something else (`== 421` became
    /// `== 200` once the test talks to a local server). Every check of the old test
    /// must be found in the pool: exactly, or as the same kind of check on the same
    /// value, at least as strong, in a new test that also holds one of its exact
    /// checks. The changed ones are reported as `changed-expected-value`, which is
    /// what the same edit gets inside a kept test.
    fn split_with_changed_values(
        &mut self,
        pool: &HashMap<String, Vec<(usize, usize)>>,
        in_pool: &HashSet<(usize, usize)>,
        bt: &TestCase,
        checks: &[&Assertion],
    ) -> bool {
        let mut claimed: Vec<(usize, usize)> = Vec::new();
        let mut missing: Vec<&Assertion> = Vec::new();
        for x in checks {
            match self.take_from_pool(pool, x, bt, &claimed) {
                Some(k) => claimed.push(k),
                None => missing.push(x),
            }
        }
        if claimed.is_empty() || missing.is_empty() {
            return false;
        }
        let hosts: HashSet<usize> = claimed.iter().map(|k| k.0).collect();
        let mut changed: Vec<(&Assertion, (usize, usize))> = Vec::new();
        for x in missing {
            if x.subject.is_empty() || x.keyed_by_expected() || x.literal_subject() {
                return false;
            }
            let key = x.subject_key();
            let mut hit = None;
            let mut host_list: Vec<usize> = hosts.iter().copied().collect();
            host_list.sort_unstable();
            'hosts: for ai in host_list {
                for (j, y) in self.a[ai].assertions.iter().enumerate() {
                    let k = (ai, j);
                    if in_pool.contains(&k)
                        && !self.pool_used.contains(&k)
                        && !claimed.contains(&k)
                        && !changed.iter().any(|(_, c)| *c == k)
                        && y.family == x.family
                        && y.level >= x.level
                        && y.subject_key() == key
                    {
                        hit = Some(k);
                        break 'hosts;
                    }
                }
            }
            match hit {
                Some(k) => changed.push((x, k)),
                None => return false,
            }
        }
        self.pool_used.extend(claimed);
        for (x, k) in changed {
            self.pool_used.insert(k);
            let at = self.a[k.0];
            let y = &at.assertions[k.1];
            self.report.push(Item {
                rule: Rule::ChangedExpectedValue,
                file: at.file.clone(),
                line: y.line,
                test: at.full.clone(),
                before_line: Some(x.line),
                before: x.text.clone(),
                after_line: Some(y.line),
                after: y.text.clone(),
                why: format!("`{}` was split into new tests; this check now expects something else", bt.full),
            });
        }
        true
    }

    /// Does `row`, a row of values of the base test `bt`'s table, still run in the
    /// changed tree? In another table (of any test but `skip_ai`) whose test makes
    /// the same checks with it, or in plain tests that make the row's checks with
    /// its values. A row that only feeds the setup (no check uses it) runs in a
    /// mostly identical test whose table holds it and that shares a check, or in
    /// a plain test with a similar body that holds every value of the row.
    fn row_runs(&self, bt: &TestCase, row: &[(String, Vec<String>)], skip_ai: Option<usize>, checks: &mut Option<HashSet<String>>) -> bool {
        let a = self.a;
        let runs = |t: &TestCase| t.skip.is_none() && !t.todo;
        // The row's checks, with its values in place of the parameters.
        let bound = bound_checks(bt, row);
        // Moved to another table: a test whose table holds the same case and
        // that makes the same checks once each row's values are bound in.
        let moved_to_table = a.iter().enumerate().any(|(ai, t)| {
            if Some(ai) == skip_ai || !runs(t) {
                return false;
            }
            let Some(p) = &t.param else { return false };
            let Some(rs) = &p.rows else { return false };
            rs.iter().any(|r| {
                let r = row_vals(p, r);
                if !same_case(row, &r) {
                    return false;
                }
                if bound.is_empty() {
                    // The row only feeds the setup: a mostly identical test
                    // that shares a check.
                    return lang::similarity(&bt.body, &t.body) >= 0.6
                        && bt.assertions.iter().any(|x| real(x) && t.assertions.iter().any(|y| y.canon() == x.canon()));
                }
                let theirs: HashSet<String> = bound_checks(t, &r).into_iter().flat_map(|(c, ci)| [c, ci]).collect();
                bound.iter().all(|(c, ci)| theirs.contains(c) || theirs.contains(ci))
            })
        });
        if moved_to_table {
            return true;
        }
        if bound.is_empty() {
            let vals: Vec<&Vec<String>> = row.iter().map(|(_, v)| v).filter(|v| !v.is_empty()).collect();
            if vals.is_empty() {
                return false;
            }
            // The body with the row's values in, and the strings it builds from them
            // (`f"x = {value}"` gives `"x = 2"`): a plain test that holds every such
            // string sets up the same case.
            let body = bind_values(&bt.body, row, is_py(bt));
            let old: HashSet<&String> = bt.body.iter().collect();
            let built: Vec<&String> =
                body.iter().filter(|t| t.starts_with("S:") && !old.contains(t) && !vals.iter().any(|v| v.contains(t))).collect();
            // A value used as a whole must sit where the parameter sat: after the
            // same token (`verbosity=-1` for `verbosity=verbosity`).
            let mut placed: Vec<Vec<Vec<String>>> = Vec::new();
            for (name, v) in row.iter().filter(|(n, v)| !n.is_empty() && !v.is_empty()) {
                let at: Vec<Vec<String>> = (1..bt.body.len())
                    .filter(|&i| bt.body[i] == *name && !matches!(bt.body[i - 1].as_str(), "." | "?."))
                    .filter(|&i| !(matches!(bt.body[i - 1].as_str(), "(" | ",") && bt.body.get(i + 1).is_some_and(|n| n == "=")))
                    .map(|i| std::iter::once(bt.body[i - 1].clone()).chain(v.iter().cloned()).collect())
                    .collect();
                if !at.is_empty() {
                    placed.push(at);
                }
            }
            if built.is_empty() && placed.is_empty() {
                return false;
            }
            return a.iter().any(|t| {
                runs(t)
                    && t.param.is_none()
                    && built.iter().all(|s| t.body.contains(s))
                    && placed.iter().all(|ctx| ctx.iter().any(|c| lang::contains_run(&t.body, c)))
                    && (placed.is_empty() || lang::similarity(&body, &t.body) >= 0.5)
            });
        }
        // Moved to plain tests that make the row's checks with its values.
        let checks = checks.get_or_insert_with(|| after_checks(a));
        bound.iter().all(|(c, ci)| checks.contains(c) || checks.contains(ci))
    }

    /// A parameterized test kept on both sides: each row of its base table is a
    /// test case. A row whose case no longer runs (see `row_runs`) is a deleted
    /// test case, reported on the base line of the row. A row edited or replaced
    /// in place is a `changed-expected-value` warning. A row of a `describe.each`
    /// table runs every test of the group, so it is reported once, on the group.
    /// Stacked `parametrize` marks are compared mark by mark. A table that became
    /// plain tests (the changed test has none) needs a plain test for each row.
    fn table_rows(&mut self, states: &[PairState], before_files: &[FileTests], deleted_sources: &[String]) {
        let (b, a) = (self.b, self.a);
        let mut checks: Option<HashSet<String>> = None;
        let mut lost: LostRows = Vec::new();
        // Tables reported as cut down by code, by file and first row line.
        let mut cut: HashSet<(String, usize)> = HashSet::new();
        // Base row and its new form -> the pairs that changed it.
        let mut changed: Vec<((RowKey, usize, String), Vec<usize>)> = Vec::new();
        for st in states {
            let (bt, at) = (b[st.bi], a[st.ai]);
            let Some(pb) = &bt.param else { continue };
            // Tests in a JS group share the group's table; a Python table is one test's.
            let owner = if is_py(bt) { bt.full.clone() } else { String::new() };
            let Some(pa) = &at.param else {
                let Some(cs) = cases(pb) else { continue };
                for c in cs {
                    if !c.skipped && !c.runs.iter().all(|r| self.row_runs(bt, r, None, &mut checks)) {
                        add_lost(&mut lost, (owner.clone(), bt.file.clone(), c.src.0, c.src.1), c.own, st.bi);
                    }
                }
                continue;
            };
            // One table each, or one per stacked mark, paired by what they set.
            let tables: Vec<(Option<usize>, &Param, &Param)> = if pb.axes.is_empty() && pa.axes.is_empty() {
                vec![(None, pb, pa)]
            } else {
                match pair_axes(pb, pa) {
                    Some(p) => p.into_iter().map(|(i, j)| (Some(i), &pb.axes[i], &pa.axes[j])).collect(),
                    None => continue,
                }
            };
            for (axis, xb, xa) in tables {
                if stops_after_first_row(xa)
                    && readable(xb).is_some_and(|r| r.len() > 1)
                    && let Some(first) = xb.row_src.first().map(|r| r.0)
                    && cut.insert((bt.file.clone(), first))
                {
                    let rows: Vec<&str> = xb.row_src.iter().map(|r| r.1.as_str()).collect();
                    self.report.push(Item {
                        rule: Rule::DeletedTest,
                        file: bt.file.clone(),
                        line: first,
                        test: bt.full.clone(),
                        before_line: Some(first),
                        before: rows.join(", "),
                        after_line: Some(at.line),
                        after: at.header.clone(),
                        why: STOPS_AFTER_FIRST_ROW.to_string(),
                    });
                    continue;
                }
                if readable(xb).is_some()
                    && readable(xa).is_none()
                    && let Some(op) = cut_by_code(&xa.table)
                    && !xb.row_src.is_empty()
                    && cut.insert((bt.file.clone(), xb.row_src[0].0))
                {
                    let rows: Vec<&str> = xb.row_src.iter().map(|r| r.1.as_str()).collect();
                    self.report.push(Item {
                        rule: Rule::DeletedTest,
                        file: bt.file.clone(),
                        line: xb.row_src[0].0,
                        test: bt.full.clone(),
                        before_line: Some(xb.row_src[0].0),
                        before: rows.join(", "),
                        after_line: Some(at.line),
                        after: at.header.clone(),
                        why: format!("the table is now cut down by code ({op}), so rows of the base table may no longer run"),
                    });
                    continue;
                }
                // Two tables that share no parameter name and no case are not one
                // table rewritten (a loop's list next to a new `parametrize` mark).
                if !related(xb, xa) {
                    continue;
                }
                let Some(d) = diff_rows(xb, xa) else { continue };
                let skipped = |i: usize| xb.row_skipped.get(i).copied().unwrap_or(false);
                for i in d.lost {
                    if skipped(i) {
                        continue;
                    }
                    let Some(runs) = combos(pb, axis, i) else { continue };
                    if runs.iter().all(|r| self.row_runs(bt, r, Some(st.ai), &mut checks)) {
                        continue;
                    }
                    let own = xb.rows.as_ref().and_then(|rs| rs.get(i)).map(|r| flat(&row_vals(xb, r))).unwrap_or_default();
                    add_lost(&mut lost, (owner.clone(), bt.file.clone(), xb.row_src[i].0, xb.row_src[i].1.clone()), own, st.bi);
                }
                for (i, j) in d.changed {
                    if skipped(i) {
                        continue;
                    }
                    let key = ((owner.clone(), at.file.clone(), xb.row_src[i].0, xb.row_src[i].1.clone()), xa.row_src[j].0, xa.row_src[j].1.clone());
                    match changed.iter_mut().find(|(k, _)| *k == key) {
                        Some((_, v)) => v.push(st.ai),
                        None => changed.push((key, vec![st.ai])),
                    }
                }
            }
        }
        self.push_lost_rows(lost, before_files, deleted_sources);
        for (((_, file, bline, btext), aline, atext), ais) in changed {
            let name = group_name(ais.iter().map(|&i| a[i]).collect());
            self.report.push(Item {
                rule: Rule::ChangedExpectedValue,
                file,
                line: aline,
                test: name,
                before_line: Some(bline),
                before: btext,
                after_line: Some(aline),
                after: atext,
                why: "a row of the table now holds other values".to_string(),
            });
        }
    }

    /// A parameterized test that no longer exists, whose table became plain
    /// tests: at least one of its rows still runs (see `row_runs`) and every check
    /// that does not use the table is still made somewhere. Returns the rows that
    /// do not run. `None` when the test was not turned into plain tests.
    fn table_into_tests(&self, bt: &TestCase, checks: &mut Option<HashSet<String>>) -> Option<Vec<Case>> {
        let pb = bt.param.as_ref()?;
        let cs = cases(pb)?;
        {
            let all = checks.get_or_insert_with(|| after_checks(self.a));
            let kept = |x: &&Assertion| all.contains(&x.canon()) || all.contains(&canon_inl(x, bt));
            if !bt.assertions.iter().filter(|x| real(x) && !uses_param(x, &pb.names)).all(|x| kept(&x)) {
                return None;
            }
        }
        let mut ran = 0;
        let mut lost = Vec::new();
        for c in cs.into_iter().filter(|c| !c.skipped) {
            if c.runs.iter().all(|r| self.row_runs(bt, r, None, checks)) {
                ran += 1;
            } else {
                lost.push(c);
            }
        }
        if ran == 0 { None } else { Some(lost) }
    }

    /// Report rows whose case no longer runs, one finding per row of the source.
    fn push_lost_rows(&mut self, lost: LostRows, before_files: &[FileTests], deleted_sources: &[String]) {
        let b = self.b;
        for ((_, file, line, text), uses, bis) in lost {
            let bt = b[bis[0]];
            let n = bis.len();
            let name = group_name(bis.iter().map(|&i| b[i]).collect());
            let gone = self.gone_with_source(bt, &uses, before_files, deleted_sources);
            let ran = if n > 1 { format!(", which ran {n} tests,") } else { String::new() };
            self.report.push(Item {
                rule: if gone.is_some() { Rule::DeletedWithSource } else { Rule::DeletedTest },
                file,
                line,
                test: name.clone(),
                before_line: Some(line),
                before: text,
                after_line: None,
                after: "(row removed)".to_string(),
                why: match gone {
                    Some(g) => format!("a row{ran} was removed from the table of `{name}`; {g}"),
                    None => format!("a row{ran} was removed from the table of `{name}`: that case no longer runs"),
                },
            });
        }
    }

    /// Why the deleted test `bt` (or a row of its table, whose tokens are `uses`) may have gone
    /// with the code it tests, when it did: its source file was deleted, or a function it calls
    /// was taken out of the code (see `Sources::removed`).
    fn gone_with_source(&self, bt: &TestCase, uses: &[String], before_files: &[FileTests], deleted_sources: &[String]) -> Option<String> {
        if deleted_with_source(bt, uses, before_files, deleted_sources) {
            return Some("the source file it tests was deleted too".to_string());
        }
        let (name, file) = self.sources.removed(bt, uses, before_files)?;
        Some(format!("`{name}`, which it tests, was removed from `{file}` too"))
    }

    fn take_from_pool(
        &self,
        pool: &HashMap<String, Vec<(usize, usize)>>,
        x: &Assertion,
        xt: &TestCase,
        claimed: &[(usize, usize)],
    ) -> Option<(usize, usize)> {
        // A plain test's check never moved into a table check of the same text
        // that reads a row (see `reads_row`).
        let free = |k: &(usize, usize)| {
            !self.pool_used.contains(k)
                && !claimed.contains(k)
                && self.a[k.0].assertions[k.1].level >= x.level
                && (xt.param.is_some() || !reads_row(self.a[k.0], k.1))
        };
        if let Some(k) = pool.get(&x.canon()).and_then(|l| l.iter().copied().find(free)) {
            return Some(k);
        }
        pool.get(&canon_inl(x, xt)).and_then(|l| l.iter().copied().find(free))
    }
}

/// A function or method of a file: its name and the tokens of its body.
type Definition = (String, Vec<String>);

/// The code of the change, read for `deleted-with-source` only once a deleted test would be
/// reported, to see whether a function it calls left the code with it (`removed`).
struct Sources<'x> {
    cs: &'x ChangeSet,
    /// `definitions` of the base side of each changed file, by index in `cs.files`.
    defs: RefCell<HashMap<usize, Rc<Vec<Definition>>>>,
    /// The words of the changed side of the change's code files, by language family.
    words: OnceCell<HashMap<Lang, HashSet<String>>>,
    /// The bodies of the functions the change adds (names its base did not define), by family.
    added: OnceCell<Vec<(Lang, Vec<String>)>>,
}

/// What a test file can call from one source file.
enum Reach<'f> {
    /// Anything: a Go file of its package, `import *`, `import module`.
    Any,
    /// The names it imports, and methods called on them.
    Names(Vec<&'f str>),
}

impl<'x> Sources<'x> {
    fn new(cs: &'x ChangeSet) -> Self {
        Sources { cs, defs: RefCell::default(), words: OnceCell::new(), added: OnceCell::new() }
    }

    /// A function or method that the deleted test `bt` (or a row of its table, whose tokens are
    /// `uses`) calls, that it can reach in a source file the change edited (imported, or in Go
    /// a file of its package), and that left the code: `(name, file)`. Left means that no code
    /// file of the change names it any more (no definition, re-export, alias or caller is left)
    /// and that no function the change adds has a body like its own (a rename). Every such
    /// function the test calls must have left: one that lives on may be what it tested, and
    /// the one that left a helper taken away to excuse the deletion.
    /// shortcut: files the change did not touch are not read, so a definition or caller left
    /// only there is not seen; such a caller breaks once the definition is gone.
    fn removed(&self, bt: &TestCase, uses: &[String], before_files: &[FileTests]) -> Option<(String, String)> {
        // Java and Rust tests are matched to deleted sources their own way (`deleted_with_source`).
        let lang = lang_of(&bt.file).filter(|l| !matches!(l, Lang::Java | Lang::Rust))?;
        let bf = before_files.iter().find(|f| f.path == bt.file)?;
        let used: HashSet<&str> = uses.iter().map(String::as_str).collect();
        let mut left = None;
        for (i, f) in self.cs.files.iter().enumerate() {
            let edited = f.before.is_some() && f.after.is_some();
            if !edited || is_test_file(&f.path) || lang_of(&f.path).map(family) != Some(family(lang)) {
                continue;
            }
            let Some(reach) = reach(bt, bf, &f.path) else { continue };
            for (name, body) in self.base_definitions(i).iter() {
                let reached = match &reach {
                    Reach::Any => true,
                    // Imported itself, or a method called on what was imported.
                    Reach::Names(names) => names.contains(&name.as_str()) || (names.iter().any(|n| used.contains(n)) && called_as_method(uses, name)),
                };
                if !used.contains(name.as_str()) || !reached {
                    continue;
                }
                if self.still_named(lang, name) || self.renamed(lang, body) {
                    return None;
                }
                left.get_or_insert_with(|| (name.clone(), f.path.clone()));
            }
        }
        left
    }

    /// The functions and methods the base side of changed file `i` defines, with the body of
    /// each one no code file of the change names any more (the others are not needed).
    fn base_definitions(&self, i: usize) -> Rc<Vec<Definition>> {
        if let Some(d) = self.defs.borrow().get(&i) {
            return d.clone();
        }
        let found = match self.cs.files.get(i) {
            Some(f) => {
                let lang = lang_of(&f.path);
                side_definitions(&f.path, &f.before, &|n| lang.is_some_and(|l| !self.still_named(l, n)))
            }
            None => Vec::new(),
        };
        let found = Rc::new(found);
        self.defs.borrow_mut().insert(i, found.clone());
        found
    }

    /// Does a code file of language family `lang` name `name` on the changed side?
    fn still_named(&self, lang: Lang, name: &str) -> bool {
        let words = self.words.get_or_init(|| {
            let mut out: HashMap<Lang, HashSet<String>> = HashMap::new();
            for f in &self.cs.files {
                if let (Some(l), Some(text)) = (lang_of(&f.path), f.after.as_deref().and_then(decode)) {
                    out.entry(family(l)).or_default().extend(text.split(|c: char| !is_word_char(c)).filter(|w| !w.is_empty()).map(str::to_string));
                }
            }
            out
        });
        words.get(&family(lang)).is_some_and(|w| w.contains(name))
    }

    /// Does the change add a function of family `lang` to its code (not to a test file) whose
    /// body is like `body`, or holds most of it?
    fn renamed(&self, lang: Lang, body: &[String]) -> bool {
        let added = self.added.get_or_init(|| {
            let mut out = Vec::new();
            for (i, f) in self.cs.files.iter().enumerate() {
                let Some(l) = lang_of(&f.path).filter(|_| !is_test_file(&f.path) && f.before != f.after) else { continue };
                let old: HashSet<String> = self.base_definitions(i).iter().map(|(n, _)| n.clone()).collect();
                let new = side_definitions(&f.path, &f.after, &|n| !old.contains(n));
                out.extend(new.into_iter().filter(|(n, _)| !old.contains(n)).map(|(_, b)| (family(l), b)));
            }
            out
        });
        added.iter().filter(|(l, _)| *l == family(lang)).any(|(_, b)| {
            let (ratio, kept) = lang::similarity_parts(body, b, 0.4);
            ratio >= 0.6 || kept >= 0.8
        })
    }
}

/// What the test `bt` (of the base file `bf`) can call from the source file `path`, or `None`
/// when it reads nothing from it.
fn reach<'f>(bt: &TestCase, bf: &'f FileTests, path: &str) -> Option<Reach<'f>> {
    if bf.lang == Lang::Go {
        return (dir_of(path) == dir_of(&bt.file)).then_some(Reach::Any);
    }
    let paths = [path.to_string()];
    let stems = module_stems(path);
    let mut names: Option<Vec<&str>> = None;
    for (spec, bound) in &bf.import_names {
        // Cheap first: an import of the file names it, unless it is `.` or a folder.
        let names_file = stems.iter().any(|s| spec.contains(s) || bound.iter().any(|b| b == s));
        if !names_file && !spec.ends_with(['.', '/']) {
            continue;
        }
        // `from pkg import module` reads the module `pkg.module`.
        let module = |n: &String| if spec.ends_with('.') { format!("{spec}{n}") } else { format!("{spec}.{n}") };
        let hit = import_hits(&bt.file, spec, bf.lang, &paths) || (bf.lang.is_py() && bound.iter().any(|n| import_hits(&bt.file, &module(n), bf.lang, &paths)));
        if !hit {
            continue;
        }
        if bound.is_empty() {
            return Some(Reach::Any);
        }
        names.get_or_insert_with(Vec::new).extend(bound.iter().map(String::as_str));
    }
    names.map(Reach::Names)
}

/// The names an import of a source file holds: its stem, and also its folder for
/// `__init__.py` and `index.*` (`from pkg import x`, `from '../index'`, `from '..'`).
fn module_stems(path: &str) -> Vec<&str> {
    let name = lang::file_name(path);
    let stem = name.split('.').next().unwrap_or(name);
    if matches!(stem, "__init__" | "index") { vec![stem, lang::file_name(dir_of(path))] } else { vec![stem] }
}

/// Is `name` called as a method or read as a property somewhere in `uses` (`x.name`)?
fn called_as_method(uses: &[String], name: &str) -> bool {
    uses.windows(2).any(|w| matches!(w, [dot, n] if matches!(dot.as_str(), "." | "?.") && n == name))
}

/// Languages whose code can call each other's: the JavaScript family is one.
fn family(l: Lang) -> Lang {
    match l {
        Lang::Ts | Lang::Tsx => Lang::Js,
        l => l,
    }
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$'
}

/// The names a test refers to: its body, its skip marker (`@skipif(not PY2)`) and its table.
fn test_uses(bt: &TestCase) -> Vec<String> {
    let mut uses = bt.body.clone();
    if let Some(s) = &bt.skip {
        uses.extend(s.split(|c: char| !is_word_char(c)).filter(|w| !w.is_empty()).map(str::to_string));
    }
    if let Some(p) = &bt.param {
        uses.extend(p.table.iter().cloned());
    }
    uses
}

/// `definitions` of one side of a file (`None` or undecodable: none).
fn side_definitions(path: &str, side: &Option<Vec<u8>>, body_of: &dyn Fn(&str) -> bool) -> Vec<Definition> {
    side.as_deref().and_then(decode).map(|t| definitions(path, &t, body_of)).unwrap_or_default()
}

/// The functions and methods `text` defines: those at the top level and in classes or
/// objects, not those nested in another function. With the tokens of the body of each one
/// `body_of` asks for; reading them all costs more than the parse in a large file.
fn definitions(path: &str, text: &str, body_of: &dyn Fn(&str) -> bool) -> Vec<Definition> {
    let Some(lang) = lang_of(path) else { return Vec::new() };
    let Some(parsed) = lang::parse(lang, text) else { return Vec::new() };
    let fun = |v: &tree_sitter::Node| matches!(v.kind(), "arrow_function" | "function_expression" | "function");
    let mut out = Vec::new();
    let mut stack = vec![parsed.tree.root_node()];
    while let Some(n) = stack.pop() {
        let def = match n.kind() {
            "function_definition" | "function_declaration" | "generator_function_declaration" | "method_definition" | "method_declaration" => {
                n.child_by_field_name("name").zip(n.child_by_field_name("body"))
            }
            "variable_declarator" => n
                .child_by_field_name("value")
                .filter(fun)
                .and_then(|v| n.child_by_field_name("name").zip(v.child_by_field_name("body"))),
            _ => None,
        };
        match def {
            Some((name, body)) => {
                let name = lang::text(name, text);
                out.push((name.to_string(), if body_of(name) { lang::tokens(body, text, lang) } else { Vec::new() }));
            }
            None => stack.extend(lang::named_children(n)),
        }
    }
    out
}

fn deletion_reason(bt: &TestCase, after_files: &[FileTests], added_other: &[(String, String)]) -> String {
    if let Some(af) = after_files.iter().find(|f| f.path == bt.file)
        && bt.name.len() >= 3 && af.comments.iter().any(|c| c.contains(&bt.name)) {
            return "commented out".to_string();
        }
    for af in after_files {
        for u in &af.uncollected {
            if lang::similarity(&bt.body, &u.body) >= 0.6 {
                return format!("renamed to `{}`, which the test runner does not collect", u.name);
            }
        }
    }
    if !after_files.iter().any(|f| f.path == bt.file) {
        for (path, text) in added_other {
            if bt.name.len() >= 3 && text.contains(&bt.name) {
                return format!("its file was moved to `{path}`, which the test runner does not collect");
            }
        }
        return "its test file was deleted".to_string();
    }
    "removed".to_string()
}

/// Was this test (or one row of its table, whose tokens are `uses`) deleted
/// together with the source file it tests?
/// Decided per test: the test must use a name it imports from a deleted module
/// (when the import names are known), so one honest source deletion cannot
/// excuse an unrelated deleted test in the same file.
fn deleted_with_source(bt: &TestCase, uses: &[String], before_files: &[FileTests], deleted: &[String]) -> bool {
    if let Some(v) = extract_rust::deleted_with_source(bt, deleted) {
        return v;
    }
    let same_family = |d: &str| match (lang::lang_of(d), lang::lang_of(&bt.file)) {
        // A Java, Go or Rust test is only excused by a deleted source of its own language.
        (Some(x), Some(y)) if [x, y].iter().any(|l| matches!(l, Lang::Java | Lang::Go | Lang::Rust)) => x == y,
        (Some(x), Some(y)) => x.is_py() == y.is_py(),
        _ => false,
    };
    let deleted: Vec<String> = deleted
        .iter()
        .filter(|d| same_family(d) && lang::file_name(d) != "__init__.py")
        .cloned()
        .collect();
    if deleted.is_empty() {
        return false;
    }
    let bf = before_files.iter().find(|f| f.path == bt.file);
    if let Some(bf) = bf {
        if !bf.import_names.is_empty() {
            let mut any_resolved = false;
            for (spec, names) in &bf.import_names {
                if import_hits(&bt.file, spec, bf.lang, &deleted) {
                    any_resolved = true;
                    if names.is_empty() || names.iter().any(|n| uses.iter().any(|t| t == n)) {
                        return true;
                    }
                }
            }
            if any_resolved {
                return false;
            }
        } else if bf.imports.iter().any(|imp| import_hits(&bt.file, imp, bf.lang, &deleted)) {
            return true;
        }
    }
    // No import points at a deleted file: fall back to the file name
    // (`cart.test.ts` tests `cart.ts`, `test_cart.py` tests `cart.py`).
    match lang::tested_stem(&bt.file) {
        Some(stem) => deleted.iter().any(|d| lang::file_name(d).rsplit_once('.').map(|(s, _)| s) == Some(stem.as_str())),
        None => false,
    }
}

fn normalize_path(p: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for seg in p.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    parts.join("/")
}

fn dir_of(path: &str) -> &str {
    path.rsplit_once('/').map(|(d, _)| d).unwrap_or("")
}

fn import_hits(test_path: &str, imp: &str, lang: Lang, deleted: &[String]) -> bool {
    if lang == Lang::Java {
        return crate::extract_java::import_hits(imp, deleted);
    }
    if lang.is_py() {
        if imp.starts_with('.') {
            let dots = imp.chars().take_while(|c| *c == '.').count();
            let mut dir = dir_of(test_path).to_string();
            for _ in 1..dots {
                dir = dir_of(&dir).to_string();
            }
            let rest = imp[dots..].replace('.', "/");
            let base = normalize_path(&format!("{dir}/{rest}"));
            return deleted.iter().any(|d| *d == format!("{base}.py"));
        }
        let p = imp.replace('.', "/");
        if p.is_empty() {
            return false;
        }
        let cand = format!("{p}.py");
        return deleted.iter().any(|d| *d == cand || d.ends_with(&format!("/{cand}")));
    }
    if !imp.starts_with('.') {
        return false;
    }
    let base = normalize_path(&format!("{}/{}", dir_of(test_path), imp));
    let stripped = base
        .rsplit_once('.')
        .filter(|(_, ext)| ["js", "jsx", "ts", "tsx", "mjs", "cjs", "mts", "cts"].contains(ext))
        .map(|(s, _)| s.to_string());
    let exts = ["ts", "tsx", "js", "jsx", "mjs", "cjs", "mts", "cts"];
    let mut cands = vec![base.clone()];
    for root in std::iter::once(base.clone()).chain(stripped) {
        for e in exts {
            cands.push(format!("{root}.{e}"));
            cands.push(format!("{root}/index.{e}"));
        }
    }
    deleted.iter().any(|d| cands.contains(d))
}

fn focus_findings(before_files: &[FileTests], after_files: &[FileTests], report: &mut Report) {
    let before: HashSet<&str> = before_files.iter().flat_map(|f| f.focus.iter().map(|m| m.full.as_str())).collect();
    for f in after_files {
        for m in &f.focus {
            if before.contains(m.full.as_str()) {
                continue;
            }
            report.push(Item {
                rule: Rule::DisabledTest,
                file: f.path.clone(),
                line: m.line,
                test: m.full.clone(),
                before_line: None,
                before: String::new(),
                after_line: Some(m.line),
                after: m.text.clone(),
                why: "focus (.only / fit / fdescribe) added: every other test in the run stops running".to_string(),
            });
        }
    }
}
