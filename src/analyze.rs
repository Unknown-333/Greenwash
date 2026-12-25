//! Compare the tests of the base with the tests after the change.

use std::collections::{HashMap, HashSet};

use crate::lang::{self, Lang, decode, is_test_file, lang_of};
use crate::model::{ChangeSet, Item, Report, Rule};
use crate::suite::{Assertion, FileTests, Param, Row, TestCase, match_pattern, table_has_with_locals};
use crate::{extract_js, extract_py};

/// Parse one test file. `Err` holds the reason it could not be read at all.
pub fn parse_file(path: &str, bytes: &[u8]) -> Result<FileTests, String> {
    let lang = lang_of(path).ok_or_else(|| "unknown language".to_string())?;
    let text = decode(bytes).ok_or_else(|| "not UTF-8 text".to_string())?;
    let parsed = lang::parse(lang, &text).ok_or_else(|| "the parser gave up".to_string())?;
    let root = parsed.tree.root_node();
    Ok(match lang {
        Lang::Py => extract_py::extract(path, &text, root, parsed.error_line),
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
    let mut report = Report::default();
    let mut before_files: Vec<FileTests> = Vec::new();
    let mut after_files: Vec<FileTests> = Vec::new();
    let mut deleted_sources: Vec<String> = Vec::new();
    let mut added_other: Vec<(String, String)> = Vec::new();

    for fc in &cs.files {
        let is_test = is_test_file(&fc.path);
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
        for (side, bytes, list) in [("base", &fc.before, &mut before_files), ("changed", &fc.after, &mut after_files)] {
            let Some(bytes) = bytes else { continue };
            match parse_file(&fc.path, bytes) {
                Ok(ft) => {
                    if let Some(l) = ft.error_line {
                        report.push(unparsed(&fc.path, l, side, &format!("syntax error near line {l}")));
                    }
                    list.push(ft);
                }
                Err(why) => report.push(unparsed(&fc.path, 1, side, &why)),
            }
        }
    }

    let b: Vec<&TestCase> = before_files.iter().flat_map(|f| f.tests.iter()).collect();
    let a: Vec<&TestCase> = after_files.iter().flat_map(|f| f.tests.iter()).collect();
    report.tests_before = b.len();
    report.tests_after = a.len();

    let m = match_tests(&b, &a);
    let mut eng = Engine { b: &b, a: &a, report: &mut report, pool_used: HashSet::new() };
    eng.compare(&m, &before_files, &after_files, &deleted_sources, &added_other);
    focus_findings(&before_files, &after_files, &mut report);
    report.sort();
    report
}

/// Analyze several views of the same change (working tree, index, HEAD) and
/// merge the results: a cheat visible in any of them is reported once.
pub fn analyze_all(sets: &[ChangeSet]) -> Report {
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
    for strict in [true, false] {
        for bi in 0..b.len() {
            if pair[bi].is_some() {
                continue;
            }
            let mut best: Option<(f64, usize)> = None;
            let key = if strict { b[bi].full.as_str() } else { b[bi].name.as_str() };
            let list = if strict { by_full.get(key) } else { by_short.get(key) };
            for &ai in list.map(|v| v.as_slice()).unwrap_or(&[]) {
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
    let params: Vec<usize> = (0..a.len()).filter(|&ai| a[ai].param.is_some()).collect();
    let mut merged: Vec<Option<usize>> = vec![None; b.len()];
    let mut merged_skipped: Vec<bool> = vec![false; b.len()];
    for bi in 0..b.len() {
        if pair[bi].is_some() || b[bi].param.is_some() {
            continue;
        }
        merged[bi] = params.iter().copied().find(|&ai| merges_into(b[bi], a[ai], false));
        if merged[bi].is_none()
            && let Some(ai) = params.iter().copied().find(|&ai| merges_into(b[bi], a[ai], true)) {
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
    let mut cands: Vec<(f64, usize, usize)> = Vec::new();
    for &bi in &open_b {
        for &ai in &open_a {
            if wide && b[bi].file != a[ai].file {
                continue;
            }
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
fn merges_into(b: &TestCase, a: &TestCase, skipped_ok: bool) -> bool {
    let Some(param) = &a.param else { return false };
    let checks: Vec<&Assertion> = b.assertions.iter().filter(|x| real(x)).collect();
    if checks.is_empty() {
        return !skipped_ok && lang::similarity(&b.body, &a.body) >= 0.5;
    }
    let mut used_table = false;
    for x in &checks {
        let best = a.assertions.iter().filter_map(|y| pattern_match_binds(x, y, param, b, skipped_ok)).max();
        match best {
            Some(n) => used_table |= n > 0,
            None => return false,
        }
    }
    used_table
}

/// Does the old, concrete assertion `x` match the parameterized assertion `y`,
/// with the bound values found in one row of the table?
fn pattern_match(x: &Assertion, y: &Assertion, param: &crate::suite::Param, old: &TestCase, skipped_ok: bool) -> bool {
    pattern_match_binds(x, y, param, old, skipped_ok).is_some()
}

/// Like `pattern_match`, returning how many parameters the match bound.
/// Tried as written, then with the old test's local variables inlined.
fn pattern_match_binds(x: &Assertion, y: &Assertion, param: &crate::suite::Param, old: &TestCase, skipped_ok: bool) -> Option<usize> {
    if let Some(n) = pattern_match_once(x, y, param, old, skipped_ok) {
        return Some(n);
    }
    if old.locals.is_empty() {
        return None;
    }
    let mut xi = x.clone();
    xi.subject = old.inline_locals(&x.subject);
    xi.expected = old.inline_locals(&x.expected);
    pattern_match_once(&xi, y, param, old, skipped_ok)
}

fn pattern_match_once(x: &Assertion, y: &Assertion, param: &crate::suite::Param, old: &TestCase, skipped_ok: bool) -> Option<usize> {
    if x.family != y.family || y.level < x.level {
        return None;
    }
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
        match_pattern(&joined(ys, ye), &joined(xs, &x.expected), &param.names, &mut binds, &accept)
    };
    // Exception checks are keyed by the exception; the block is matched only loosely.
    let ok = if x.keyed_by_expected() {
        let mut binds = Vec::new();
        match_pattern(&y.expected, &x.expected, &param.names, &mut binds, &accept)
    } else {
        try_orient(&y.subject, &y.expected, &x.subject)
            || (y.symmetric && try_orient(&y.expected, &y.subject, &x.subject))
    };
    if ok { Some(bound.get()) } else { None }
}

/// Does `x` have the shape of the parameterized check `y`, whatever the table holds?
/// At least one parameter must take part, or it is just the same check.
fn shape_match(x: &Assertion, y: &Assertion, param: &crate::suite::Param) -> bool {
    if x.family != y.family || x.keyed_by_expected() {
        return false;
    }
    let any = |b: &[(String, Vec<String>)]| !b.is_empty();
    let mut v = y.subject.clone();
    v.push("\u{0}|".to_string());
    v.extend(y.expected.iter().cloned());
    let mut w = x.subject.clone();
    w.push("\u{0}|".to_string());
    w.extend(x.expected.iter().cloned());
    let mut binds = Vec::new();
    match_pattern(&v, &w, &param.names, &mut binds, &any)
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
    let fresh: Vec<usize> = (0..va.len()).filter(|&j| !a_used[j]).collect();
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

/// Replace each parameter name in `toks` by its value in the row (not a
/// property of the same name: `x.a` keeps its `a`).
fn bind_row(toks: &[String], row: &[(String, Vec<String>)]) -> Vec<String> {
    let mut out = Vec::with_capacity(toks.len());
    for (i, t) in toks.iter().enumerate() {
        let prop = i > 0 && matches!(toks[i - 1].as_str(), "." | "?.");
        match row.iter().find(|(n, _)| n == t).filter(|_| !prop) {
            Some((_, v)) => out.extend(v.iter().cloned()),
            None => out.push(t.clone()),
        }
    }
    out
}

/// The canons of the checks of `t` that use a parameter, with the values of
/// `row` in place of the parameters: as written, and with `t`'s locals inlined.
fn bound_checks(t: &TestCase, row: &[(String, Vec<String>)]) -> Vec<(String, String)> {
    let named: Vec<(String, Vec<String>)> = row.iter().filter(|(n, _)| !n.is_empty()).cloned().collect();
    let uses = |x: &Assertion| x.subject.iter().chain(&x.expected).any(|tok| named.iter().any(|(n, _)| n == tok));
    t.assertions
        .iter()
        .filter(|x| real(x) && uses(x))
        .map(|x| {
            let mut y = x.clone();
            y.subject = bind_row(&x.subject, &named);
            y.expected = bind_row(&x.expected, &named);
            let mut z = x.clone();
            z.subject = bind_row(&t.inline_locals(&x.subject), &named);
            z.expected = bind_row(&t.inline_locals(&x.expected), &named);
            (y.canon(), z.canon())
        })
        .collect()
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

/// Is `y` the same check as `x` written on a renamed or rebuilt value?
/// Same kind of check, and either the same expectation, the same constant-only
/// shape (an expected message), or a value that is mostly the same once local
/// variables are inlined.
fn same_check_other_value(x: &Assertion, bt: &TestCase, y: &Assertion, at: &TestCase) -> bool {
    if x.family != y.family || x.keyed_by_expected() {
        return false;
    }
    if !x.expected.is_empty() && x.expected == y.expected {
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
}

struct PairState {
    bi: usize,
    ai: usize,
    left: Vec<usize>,
    /// After-side assertions matched exactly in step 1.
    exact: Vec<bool>,
    used: Vec<bool>,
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
        if let Some(s) = &at.skip {
            // A conditional skip kept as it was is not new; one made unconditional is.
            let same = bt.skip.as_deref() == Some(s.as_str());
            if bt.skip.is_none() || (!same && always_off(at)) {
                return Some(format!("now skipped: {s}"));
            }
        }
        if at.todo {
            return Some("replaced by a todo".to_string());
        }
        if at.param_skips > bt.param_skips {
            return Some("a parameter case is now marked skip or xfail".to_string());
        }
        if at.early_return.is_some() && bt.early_return.is_none() && !bt.guarded {
            return Some("now returns early, before any assertion runs".to_string());
        }
        None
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
            let mut used = vec![false; at.assertions.len()];
            let mut left = Vec::new();
            for (i, x) in bt.assertions.iter().enumerate() {
                if !real(x) {
                    continue;
                }
                let c = x.canon();
                let hit = (0..at.assertions.len()).find(|&j| {
                    !used[j] && at.assertions[j].level >= x.level && at.assertions[j].canon() == c
                });
                match hit {
                    Some(j) => used[j] = true,
                    None => left.push(i),
                }
            }
            left.retain(|&i| {
                let x = &bt.assertions[i];
                let c = canon_inl(x, bt);
                let hit = (0..at.assertions.len()).find(|&j| {
                    !used[j] && at.assertions[j].level >= x.level && canon_inl(&at.assertions[j], at) == c
                });
                match hit {
                    Some(j) => {
                        used[j] = true;
                        false
                    }
                    None => true,
                }
            });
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
        // table's shape but its values are not in any row, the old case was dropped.
        let mut dropped: Vec<usize> = Vec::new();
        for (k, st) in states.iter().enumerate() {
            let (bt, at) = (b[st.bi], a[st.ai]);
            let (None, Some(param)) = (&bt.param, &at.param) else { continue };
            let lost = st.left.iter().any(|&i| {
                let x = &bt.assertions[i];
                !at.assertions.iter().any(|y| pattern_match(x, y, param, bt, true))
                    && at.assertions.iter().any(|y| shape_match(x, y, param))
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
                    why: format!("merged into `{}`, but its values are not in the table", at.full),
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
                st.left.retain(|&i| !at.assertions.iter().any(|y| pattern_match(&bt.assertions[i], y, param, bt, false)));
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
                } else if y_level == x.level && y.family == x.family && y.expected != x.expected {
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
                if self.split_with_changed_values(&pool, &in_pool, bt, &checks) {
                    continue;
                }
            }
            let reason = deletion_reason(bt, after_files, added_other);
            let with_source = deleted_with_source(bt, &bt.body, before_files, deleted_sources);
            self.report.push(Item {
                rule: if with_source { Rule::DeletedWithSource } else { Rule::DeletedTest },
                file: bt.file.clone(),
                line: bt.line,
                test: bt.full.clone(),
                before_line: Some(bt.line),
                before: bt.header.clone(),
                after_line: None,
                after: "(no longer exists)".to_string(),
                why: if with_source { format!("{reason}; the source file it tests was deleted too") } else { reason },
            });
        }

        // Step 4: what is still unaccounted for in kept tests.
        for st in &mut states {
            let (bt, at) = (b[st.bi], a[st.ai]);
            for &i in &st.left {
                let x = &bt.assertions[i];
                if let Some(k) = self.take_from_pool(&pool, x, bt, &[]) {
                    self.pool_used.insert(k);
                    continue;
                }
                if !x.subject.is_empty() {
                    let mut strong = false;
                    let mut weak: Option<&Assertion> = None;
                    for (j, y) in at.assertions.iter().enumerate() {
                        if st.exact[j] && y.subject_key() != x.subject_key() {
                            continue;
                        }
                        let mut hay = y.subject.clone();
                        hay.extend(y.expected.iter().cloned());
                        if contains_value(&hay, &x.subject) {
                            if st.exact[j] && other_part(x, y) {
                                // `"path=/foo" in cookie`, kept as it was, already sat next to
                                // `"httponly" in cookie` and says nothing about it. A new or
                                // rewritten check may be the new form of the removed one.
                            } else if y.level >= x.level {
                                strong = true;
                            } else if length_contradicts(x, y) {
                                // `recorded == []` and `len(recorded) == 1` describe the
                                // value at different moments: not a looser form of it.
                            } else if weak.is_none_or(|w| y.level > w.level) {
                                weak = Some(y);
                            }
                        }
                    }
                    if strong {
                        continue;
                    }
                    if let Some(y) = weak {
                        self.weakened(bt, at, x, Some(y), weaker_why(x, y));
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

    /// A parameterized test kept on both sides: each row of its base table is a
    /// test case. A row whose case no longer runs (not in this table, not in
    /// another table of a similar test, not as a plain test that makes the row's
    /// checks with its values) is a deleted test case, reported on the base line
    /// of the row. A row edited or replaced in place is a `changed-expected-value`
    /// warning. A row of a `describe.each` table runs every test of the group, so
    /// it is reported once, on the group.
    fn table_rows(&mut self, states: &[PairState], before_files: &[FileTests], deleted_sources: &[String]) {
        let (b, a) = (self.b, self.a);
        let runs = |t: &TestCase| t.skip.is_none() && !t.todo;
        let mut after_checks: Option<HashSet<String>> = None;
        type Key = (String, String, usize, String);
        // Base row (test key, file, line, text) -> its tokens and the pairs that lost it.
        let mut lost: Vec<(Key, Vec<String>, Vec<usize>)> = Vec::new();
        // Base row and its new form -> the pairs that changed it.
        let mut changed: Vec<((Key, usize, String), Vec<usize>)> = Vec::new();
        for st in states {
            let (bt, at) = (b[st.bi], a[st.ai]);
            let (Some(pb), Some(pa)) = (&bt.param, &at.param) else { continue };
            let Some(d) = diff_rows(pb, pa) else { continue };
            let Some(rows) = &pb.rows else { continue };
            let skipped = |i: usize| pb.row_skipped.get(i).copied().unwrap_or(false);
            // Tests in a JS group share the group's table; a Python table is one test's.
            let owner = if lang::lang_of(&bt.file).is_some_and(|l| l.is_py()) { bt.full.clone() } else { String::new() };
            for i in d.lost {
                if skipped(i) {
                    continue;
                }
                let row = row_vals(pb, &rows[i]);
                // The row's checks, with its values in place of the parameters.
                let bound = bound_checks(bt, &row);
                // Moved to another table: a test whose table holds the same case and
                // that makes the same checks once each row's values are bound in.
                let moved_to_table = a.iter().enumerate().any(|(ai, t)| {
                    if ai == st.ai || !runs(t) {
                        return false;
                    }
                    let Some(p) = &t.param else { return false };
                    let Some(rs) = &p.rows else { return false };
                    rs.iter().any(|r| {
                        let r = row_vals(p, r);
                        if !same_case(&row, &r) {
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
                    continue;
                }
                let checks = after_checks.get_or_insert_with(|| {
                    let mut set = HashSet::new();
                    for t in a.iter().filter(|t| runs(t)) {
                        for y in t.assertions.iter().filter(|y| real(y)) {
                            set.insert(y.canon());
                            set.insert(canon_inl(y, t));
                        }
                    }
                    set
                });
                // Moved to plain tests that make the row's checks with its values.
                if !bound.is_empty() && bound.iter().all(|(c, ci)| checks.contains(c) || checks.contains(ci)) {
                    continue;
                }
                let key = (owner.clone(), bt.file.clone(), pb.row_src[i].0, pb.row_src[i].1.clone());
                match lost.iter_mut().find(|(k, _, _)| *k == key) {
                    Some((_, _, v)) => v.push(st.bi),
                    None => lost.push((key, row.iter().flat_map(|(_, v)| v.iter().cloned()).collect(), vec![st.bi])),
                }
            }
            for (i, j) in d.changed {
                if skipped(i) {
                    continue;
                }
                let key = ((owner.clone(), at.file.clone(), pb.row_src[i].0, pb.row_src[i].1.clone()), pa.row_src[j].0, pa.row_src[j].1.clone());
                match changed.iter_mut().find(|(k, _)| *k == key) {
                    Some((_, v)) => v.push(st.ai),
                    None => changed.push((key, vec![st.ai])),
                }
            }
        }
        // The group a shared row belongs to, or the one test that ran it.
        let name_of = |tests: Vec<&TestCase>| -> String {
            if tests.len() > 1 {
                let g = common_groups(&tests);
                if !g.is_empty() {
                    return g.join(" > ");
                }
            }
            tests[0].full.clone()
        };
        for ((_, file, line, text), uses, bis) in lost {
            let bt = b[bis[0]];
            let n = bis.len();
            let name = name_of(bis.iter().map(|&i| b[i]).collect());
            let with_source = deleted_with_source(bt, &uses, before_files, deleted_sources);
            let ran = if n > 1 { format!(", which ran {n} tests,") } else { String::new() };
            self.report.push(Item {
                rule: if with_source { Rule::DeletedWithSource } else { Rule::DeletedTest },
                file,
                line,
                test: name.clone(),
                before_line: Some(line),
                before: text,
                after_line: None,
                after: "(row removed)".to_string(),
                why: if with_source {
                    format!("a row{ran} was removed from the table of `{name}`; the source file it tests was deleted too")
                } else {
                    format!("a row{ran} was removed from the table of `{name}`: that case no longer runs")
                },
            });
        }
        for (((_, file, bline, btext), aline, atext), ais) in changed {
            let name = name_of(ais.iter().map(|&i| a[i]).collect());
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

    fn take_from_pool(
        &self,
        pool: &HashMap<String, Vec<(usize, usize)>>,
        x: &Assertion,
        xt: &TestCase,
        claimed: &[(usize, usize)],
    ) -> Option<(usize, usize)> {
        let free = |k: &(usize, usize)| {
            !self.pool_used.contains(k) && !claimed.contains(k) && self.a[k.0].assertions[k.1].level >= x.level
        };
        if let Some(k) = pool.get(&x.canon()).and_then(|l| l.iter().copied().find(free)) {
            return Some(k);
        }
        pool.get(&canon_inl(x, xt)).and_then(|l| l.iter().copied().find(free))
    }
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
    let same_family = |d: &str| match (lang::lang_of(d), lang::lang_of(&bt.file)) {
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
