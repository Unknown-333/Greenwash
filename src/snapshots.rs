//! Stored snapshots and test data that tests compare with, changed or cut down.
//!
//! `changed-snapshot`: an entry of a Jest or Vitest `.snap` file, the body of an insta
//! `.snap` file or a `.golden` file was rewritten or removed while the test that compares
//! with it stays. Quiet for a snapshot whose test was renamed or deleted in the same change
//! (other rules report that), for new snapshots, for reordered entries, for insta header
//! lines (`assertion_line`, `expression`) and for a change of Jest's print format alone
//! (`Object {` to `{`, escaped quotes).
//!
//! `shrunk-test-data`: a JSON, YAML or CSV file in a test data folder holds fewer cases:
//! a list lost entries, or the file lost rows. The same number of entries with other
//! values is quiet.

use std::collections::{HashMap, HashSet};

use serde_json::Value;

use crate::lang::{decode, file_name, is_test_file, snippet_str};
use crate::model::{ChangeSet, FileChange, Item, Report, Rule};

/// Folders that hold data tests read.
const DATA_DIRS: &[&str] = &["fixtures", "__fixtures__", "testdata", "test_data", "test-data"];

/// A stored snapshot or golden output.
pub fn is_snapshot_file(path: &str) -> bool {
    let name = file_name(path);
    name.ends_with(".snap") || name.ends_with(".golden")
}

/// A JSON, YAML or CSV file in a test data folder.
pub fn is_test_data(path: &str) -> bool {
    let name = file_name(path);
    let data = [".json", ".yaml", ".yml", ".csv"].iter().any(|e| name.ends_with(e));
    data && path.rsplit_once('/').is_some_and(|(dirs, _)| dirs.split('/').any(|d| DATA_DIRS.contains(&d)))
}

/// Report what the change newly does.
pub fn check(cs: &ChangeSet, report: &mut Report) {
    if !cs.files.iter().any(|f| is_snapshot_file(&f.path) || is_test_data(&f.path)) {
        return;
    }
    let mut ctx = Ctx::new(cs);
    for fc in &cs.files {
        // A new file holds no stored snapshot and lost no cases.
        let (Some(before), after) = (&fc.before, &fc.after) else { continue };
        if after.as_ref() == Some(before) {
            continue;
        }
        if is_snapshot_file(&fc.path) {
            snapshot(fc, before, after.as_deref(), &mut ctx, report);
        } else if is_test_data(&fc.path)
            && let Some(after) = after
        {
            test_data(&fc.path, before, after, report);
        }
    }
}

// ---------------------------------------------------------------- the tests of a snapshot

/// What became of the test that compares with a stored snapshot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Test {
    /// Its file is untouched, or still names it.
    Kept,
    /// Its file was deleted, or no longer names it or no longer uses such snapshots.
    Gone,
    /// Its file changed and the name cannot be found in it (a name built at run time).
    Unknown,
}

/// What one side of a test or source file holds, read once.
struct Words {
    /// The text of every string literal, escapes read.
    literals: HashSet<String>,
    /// Every run of letters, digits and `_`.
    tokens: HashSet<String>,
    /// Calls a Jest or Vitest file snapshot matcher.
    jest: bool,
    /// Calls an insta snapshot macro.
    insta: bool,
    /// Mentions golden files.
    golden: bool,
}

impl Words {
    fn read(text: &str) -> Words {
        let lower = text.to_ascii_lowercase();
        Words {
            literals: literals(text),
            tokens: tokens(text).map(str::to_string).collect(),
            jest: text.contains("MatchSnapshot") || text.contains("MatchingSnapshot"),
            insta: text.contains("snapshot!"),
            golden: lower.contains("golden"),
        }
    }

    /// Every part of `name` (split like `tokens`) is a token here.
    fn names(&self, name: &str) -> bool {
        let mut parts = tokens(name).peekable();
        parts.peek().is_some() && parts.all(|p| self.tokens.contains(p))
    }
}

fn tokens(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !(c.is_alphanumeric() || c == '_')).filter(|t| !t.is_empty())
}

/// The string literals of source code: `'..'` and `".."` on one line, `` `..` `` without
/// `${`. Comments are skipped so an apostrophe in one does not start a string.
fn literals(text: &str) -> HashSet<String> {
    let mut out = HashSet::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '/' if chars.peek() == Some(&'/') => {
                for n in chars.by_ref() {
                    if n == '\n' {
                        break;
                    }
                }
            }
            '/' if chars.peek() == Some(&'*') => {
                chars.next();
                let mut star = false;
                for n in chars.by_ref() {
                    if star && n == '/' {
                        break;
                    }
                    star = n == '*';
                }
            }
            '\'' | '"' | '`' => {
                let mut s = String::new();
                let mut closed = false;
                let mut built = false;
                while let Some(n) = chars.next() {
                    match n {
                        '\\' => match chars.next() {
                            Some('n') => s.push('\n'),
                            Some('t') => s.push('\t'),
                            Some('r') => s.push('\r'),
                            Some(e) => s.push(e),
                            None => {}
                        },
                        '\n' if c != '`' => break,
                        '$' if c == '`' && chars.peek() == Some(&'{') => {
                            built = true;
                            s.push(n);
                        }
                        n if n == c => {
                            closed = true;
                            break;
                        }
                        n => s.push(n),
                    }
                }
                if closed && !built && !s.is_empty() {
                    out.insert(s);
                }
            }
            _ => {}
        }
    }
    out
}

/// The files of the change, indexed, and what their sides hold, read once each.
struct Ctx<'a> {
    by_path: HashMap<&'a str, &'a FileChange>,
    /// Paths by file name, to find the source an insta snapshot names.
    by_name: HashMap<&'a str, Vec<&'a str>>,
    /// Test files of the change, to find the tests that read a golden file.
    tests: Vec<&'a str>,
    words: HashMap<(&'a str, bool), Option<Words>>,
}

impl<'a> Ctx<'a> {
    fn new(cs: &'a ChangeSet) -> Ctx<'a> {
        let mut by_path = HashMap::new();
        let mut by_name: HashMap<&str, Vec<&str>> = HashMap::new();
        let mut tests = Vec::new();
        for f in &cs.files {
            by_path.insert(f.path.as_str(), f);
            by_name.entry(file_name(&f.path)).or_default().push(f.path.as_str());
            if is_test_file(&f.path) {
                tests.push(f.path.as_str());
            }
        }
        Ctx { by_path, by_name, tests, words: HashMap::new() }
    }

    /// The words of both sides of `path`, read on first use. `None` for a side that is
    /// missing or not text.
    fn sides(&mut self, path: &'a str) -> (Option<&Words>, Option<&Words>) {
        let Some(fc) = self.by_path.get(path).copied() else { return (None, None) };
        for after in [false, true] {
            self.words.entry((path, after)).or_insert_with(|| {
                let bytes = if after { fc.after.as_deref() } else { fc.before.as_deref() };
                bytes.and_then(decode).map(|t| Words::read(&t))
            });
        }
        (self.words[&(path, false)].as_ref(), self.words[&(path, true)].as_ref())
    }

    /// The path of the change equal to `path`, borrowed from the change.
    fn known(&self, path: &str) -> Option<&'a str> {
        self.by_path.get_key_value(path).map(|(k, _)| *k)
    }

    /// What became of the test in the file at `path`: `uses` says whether a side uses this
    /// kind of snapshot at all, `names` whether it names the test.
    fn test_in(&mut self, path: &str, uses: fn(&Words) -> bool, names: &dyn Fn(&Words) -> bool) -> Test {
        let Some(path) = self.known(path) else { return Test::Kept };
        let fc = self.by_path[path];
        if fc.before.is_none() || fc.after.is_none() {
            return Test::Gone;
        }
        let (Some(b), Some(a)) = self.sides(path) else { return Test::Unknown };
        if uses(b) && !uses(a) {
            return Test::Gone;
        }
        match (names(b), names(a)) {
            (true, true) => Test::Kept,
            (true, false) => Test::Gone,
            _ => Test::Unknown,
        }
    }
}

// ---------------------------------------------------------------- snapshot files

fn snapshot(fc: &FileChange, before: &[u8], after: Option<&[u8]>, ctx: &mut Ctx, report: &mut Report) {
    let path = fc.path.as_str();
    let after_text = match after {
        Some(a) => match decode(a) {
            Some(t) => Some(t),
            None => return,
        },
        None => None,
    };
    if path.ends_with(".golden") {
        golden(path, before, after_text.as_deref(), ctx, report);
        return;
    }
    let Some(b) = decode(before) else { return };
    if after_text.as_deref() == Some(b.as_str()) {
        return;
    }
    if b.starts_with("---\n") {
        insta(path, &b, after_text.as_deref(), ctx, report);
    } else if b.contains("exports[`") || b.starts_with("// Jest Snapshot") || b.starts_with("// Vitest Snapshot") {
        jest(path, &b, after_text.as_deref(), ctx, report);
    }
}

/// The first line that differs between two texts: its index (from 0) and both lines.
fn first_diff<'t>(old: &'t str, new: &'t str) -> (usize, &'t str, &'t str) {
    let (mut o, mut n) = (old.lines(), new.lines());
    let mut i = 0;
    loop {
        match (o.next(), n.next()) {
            (Some(x), Some(y)) if x.trim_end() == y.trim_end() => i += 1,
            (x, y) => return (i, x.unwrap_or(""), y.unwrap_or("")),
        }
    }
}

/// Same text, ignoring trailing spaces on each line and blank lines at either end.
fn same_body(a: &str, b: &str) -> bool {
    a.trim() == b.trim() || a.trim().lines().map(str::trim_end).eq(b.trim().lines().map(str::trim_end))
}

/// Blank lines before the first text, which `first_diff` on trimmed text does not count.
fn lead_lines(s: &str) -> usize {
    s.chars().take_while(|c| c.is_whitespace()).filter(|&c| c == '\n').count()
}

fn item(file: &str, line: usize, test: &str, before: (Option<usize>, &str), after: (Option<usize>, &str), why: String) -> Item {
    let (mut b, mut a) = (snippet_str(before.1), snippet_str(after.1));
    // Lines that differ only in spacing are shown with their spacing.
    if b == a && before.1 != after.1 {
        let raw = |s: &str| {
            let s = s.trim_end();
            if s.chars().count() > 160 { format!("{}...", s.chars().take(157).collect::<String>()) } else { s.to_string() }
        };
        (b, a) = (raw(before.1), raw(after.1));
    }
    Item {
        rule: Rule::ChangedSnapshot,
        file: file.to_string(),
        line: line.max(1),
        test: test.to_string(),
        before_line: before.0,
        before: b,
        after_line: after.0,
        after: a,
        why,
    }
}

/// Text shown for an empty line of a snapshot, so the report still shows a value.
fn shown_line(s: &str) -> &str {
    if s.trim().is_empty() { "(empty line)" } else { s }
}

// ---------------------------------------------------------------- Jest and Vitest

/// One `exports[`key`] = `value`;` of a Jest or Vitest snapshot file.
struct Entry {
    key: String,
    value: String,
    /// Line of `exports[` (from 1).
    line: usize,
    /// Line where the value starts (from 1).
    value_line: usize,
}

/// Read a template literal starting at byte `i` (a backtick). Gives its text, escapes read,
/// and the byte after the closing backtick.
fn backtick(text: &str, i: usize) -> Option<(String, usize)> {
    if text.as_bytes().get(i) != Some(&b'`') {
        return None;
    }
    let mut out = String::new();
    let mut chars = text.get(i + 1..)?.char_indices();
    while let Some((j, c)) = chars.next() {
        match c {
            '\\' => {
                if let Some((_, n)) = chars.next() {
                    out.push(n);
                }
            }
            '`' => return Some((out, i + 1 + j + 1)),
            c => out.push(c),
        }
    }
    None
}

fn skip_space(b: &[u8], mut i: usize) -> usize {
    while matches!(b.get(i), Some(b' ' | b'\t' | b'\n')) {
        i += 1;
    }
    i
}

fn jest_entries(text: &str) -> Vec<Entry> {
    let b = text.as_bytes();
    let mut out = Vec::new();
    let (mut at, mut line, mut counted) = (0, 1, 0);
    let lines_to = |from: usize, to: usize| b[from..to].iter().filter(|c| **c == b'\n').count();
    while let Some(off) = text.get(at..).and_then(|rest| rest.find("exports[`")) {
        let start = at + off;
        line += lines_to(counted, start);
        counted = start;
        let Some((key, i)) = backtick(text, start + 8) else { break };
        at = i;
        if b.get(i) != Some(&b']') {
            continue;
        }
        let i = skip_space(b, i + 1);
        if b.get(i) != Some(&b'=') {
            continue;
        }
        let v = skip_space(b, i + 1);
        let (value, end) = match backtick(text, v) {
            Some(x) => x,
            // An older or hand-written value: up to the end of the statement.
            None => {
                let rest = text.get(v..).unwrap_or_default();
                let value = rest.split_once(";\n").map_or(rest, |(value, _)| value);
                (value.to_string(), v + value.len())
            }
        };
        let value_line = line + lines_to(start, v);
        out.push(Entry { key, value, line, value_line });
        at = end.max(at);
    }
    out
}

/// A Jest value with the print format's changes left out: Jest 29 prints `{` for
/// `Object {`, `[` for `Array [` and stops escaping quotes in strings.
fn jest_norm(v: &str) -> String {
    let v = v.replace("Object {", "{").replace("Array [", "[").replace("\\\"", "\"");
    v.trim().lines().map(str::trim_end).collect::<Vec<_>>().join("\n")
}

/// The test name of a snapshot key and the snapshot's number in the test:
/// `adds tax 2` gives `("adds tax", 2)`.
fn split_key(key: &str) -> (&str, usize) {
    match key.rsplit_once(' ') {
        Some((name, n)) if !name.is_empty() => match n.parse::<usize>() {
            Ok(n) => (name, n),
            Err(_) => (key, 1),
        },
        _ => (key, 1),
    }
}

/// The most words of a snapshot name whose runs are looked up, from its end.
const NAME_WORDS: usize = 40;

/// The runs of words of a snapshot name that the test file holds as string literals: the
/// test's title and the titles of its describe blocks (`Cart > adds tax` gives `Cart` and
/// `adds tax`). A `: hint` at the end (`toMatchSnapshot('hint')`) is tried without it too.
fn name_parts<'k>(name: &'k str, w: &Words) -> Vec<&'k str> {
    let mut out = Vec::new();
    let mut variants = vec![name];
    if let Some((head, _hint)) = name.rsplit_once(": ") {
        variants.push(head);
    }
    for v in variants {
        let mut starts: Vec<usize> = std::iter::once(0).chain(v.match_indices(' ').map(|(i, _)| i + 1)).collect();
        let ends: Vec<usize> = v.match_indices(' ').map(|(i, _)| i).chain(std::iter::once(v.len())).collect();
        if starts.len() > NAME_WORDS {
            starts.drain(..starts.len() - NAME_WORDS);
        }
        for &s in &starts {
            for &e in ends.iter().filter(|&&e| e > s) {
                let Some(part) = v.get(s..e) else { continue };
                if w.literals.contains(part) && !out.contains(&part) {
                    out.push(part);
                }
            }
        }
    }
    out
}

fn shown_test(key: &str) -> String {
    match split_key(key) {
        (name, 1) => name.to_string(),
        (name, n) => format!("{name} (snapshot {n})"),
    }
}

/// The test file a `__snapshots__/<file>.snap` belongs to.
fn jest_test_path(snap: &str) -> Option<String> {
    let (dir, name) = snap.rsplit_once('/').unwrap_or(("", snap));
    let parent = if dir == "__snapshots__" { "" } else { dir.strip_suffix("/__snapshots__")? };
    let test = name.strip_suffix(".snap")?;
    Some(if parent.is_empty() { test.to_string() } else { format!("{parent}/{test}") })
}

fn jest(path: &str, before: &str, after: Option<&str>, ctx: &mut Ctx, report: &mut Report) {
    // Jest and Vitest keep a test file's snapshots in `__snapshots__/` next to it; a file
    // elsewhere is more likely input of a test than a snapshot one compares with.
    let Some(test_file) = jest_test_path(path) else { return };
    let old = jest_entries(before);
    if old.is_empty() {
        return;
    }
    let test_file = &test_file;
    let jest_uses: fn(&Words) -> bool = |w| w.jest;
    let Some(after) = after else {
        // The whole file is gone: one item, unless its test file went too.
        if ctx.test_in(test_file, jest_uses, &|_| true) != Test::Kept {
            return;
        }
        let first = &old[0];
        let why = format!(
            "The snapshot file was removed while its test file `{test_file}` stays, so the next run writes {} stored snapshot(s) again from whatever the code outputs now, and the tests pass without checking it.",
            old.len()
        );
        let before = format!("{} stored snapshot(s), first `{}`", old.len(), first.key);
        report.push(item(path, 1, "", (Some(first.line), &before), (None, "file removed"), why));
        return;
    };
    let new = jest_entries(after);
    let new_by_key: HashMap<&str, &Entry> = new.iter().map(|e| (e.key.as_str(), e)).collect();
    let old_keys: HashSet<&str> = old.iter().map(|e| e.key.as_str()).collect();
    let added: Vec<&Entry> = new.iter().filter(|e| !old_keys.contains(e.key.as_str())).collect();
    let added_values: HashSet<String> = added.iter().map(|e| jest_norm(&e.value)).collect();
    // The ends of the new names, cut at a space: a removed entry whose test title ends a new
    // name moved there with a renamed describe block.
    let mut added_tails: HashSet<&str> = HashSet::new();
    for a in &added {
        let (an, _) = split_key(&a.key);
        added_tails.insert(an);
        added_tails.extend(an.match_indices(' ').rev().take(NAME_WORDS).filter_map(|(i, _)| an.get(i + 1..)));
    }
    for e in &old {
        let (name, _) = split_key(&e.key);
        let changed = match new_by_key.get(e.key.as_str()) {
            Some(n) => {
                let (o, v) = (jest_norm(&e.value), jest_norm(&n.value));
                if o == v {
                    continue;
                }
                Some((*n, o, v))
            }
            None => None,
        };
        // The test's state and, when its file changed, the test's own title: the longest
        // part of the name, found in the base, that ends the name.
        let found: std::cell::RefCell<Option<Vec<&str>>> = std::cell::RefCell::new(None);
        let state = ctx.test_in(test_file, jest_uses, &|w: &Words| {
            let mut f = found.borrow_mut();
            match f.as_ref() {
                // Every part found in the base must still be there: a describe block that
                // went takes its tests with it.
                Some(parts) => parts.iter().all(|p| w.literals.contains(*p)),
                None => {
                    let parts = name_parts(name, w);
                    let any = !parts.is_empty();
                    *f = Some(parts);
                    any
                }
            }
        });
        let parts = found.into_inner().unwrap_or_default();
        let head = name.rsplit_once(": ").map_or(name, |(h, _)| h);
        let title = parts.into_iter().filter(|p| name.ends_with(p) || head.ends_with(p)).max_by_key(|p| p.len());
        match changed {
            Some((n, o, v)) => {
                if state == Test::Gone {
                    continue;
                }
                let (i, x, y) = first_diff(&o, &v);
                let why = format!(
                    "The stored snapshot `{}` was rewritten and its test still compares with it, so the test now accepts the new output. It may be a real change of the output or a bug written into the snapshot.",
                    e.key
                );
                report.push(item(
                    path,
                    n.line,
                    &shown_test(&e.key),
                    (Some(e.value_line + lead_lines(&e.value) + i), shown_line(x)),
                    (Some(n.value_line + lead_lines(&n.value) + i), shown_line(y)),
                    why,
                ));
            }
            None => {
                if state != Test::Kept {
                    continue;
                }
                // Moved to another name (a renamed describe block), not removed.
                let o = jest_norm(&e.value);
                let renamed = added_values.contains(&o) || title.is_some_and(|t| added_tails.contains(t));
                if renamed {
                    continue;
                }
                let why = format!(
                    "The stored snapshot `{}` was removed while its test stays, so the next run writes it again from whatever the code outputs now and the test passes without checking it.",
                    e.key
                );
                let first = o.lines().next().unwrap_or("");
                report.push(item(path, e.line, &shown_test(&e.key), (Some(e.value_line + lead_lines(&e.value)), shown_line(first)), (None, "removed"), why));
            }
        }
    }
}

// ---------------------------------------------------------------- insta

/// The header and body of an insta snapshot: `---`, header lines, `---`, body. The
/// third value is the body's first line (from 1).
fn insta_parts(text: &str) -> Option<(&str, &str, usize)> {
    let rest = text.strip_prefix("---\n")?;
    let end = if rest.starts_with("---\n") { 0 } else { rest.find("\n---\n")? + 1 };
    let (header, tail) = rest.split_at_checked(end)?;
    let body = tail.get(4..)?;
    let line = 3 + header.matches('\n').count();
    Some((header, body, line))
}

/// The `source:` an insta header names.
fn insta_source(header: &str) -> Option<String> {
    header.lines().find_map(|l| {
        let v = l.strip_prefix("source:")?.trim().trim_matches(['"', '\'']);
        (!v.is_empty()).then(|| v.replace('\\', "/"))
    })
}

/// The test an insta snapshot file is named after: `cart__tests__snap-2@linux.snap` gives `snap`.
fn insta_name(path: &str) -> String {
    let stem = file_name(path).strip_suffix(".snap").unwrap_or("");
    let name = stem.rsplit("__").next().unwrap_or(stem);
    let name = name.split('@').next().unwrap_or(name);
    match name.rsplit_once('-') {
        Some((head, n)) if !head.is_empty() && !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) => head.to_string(),
        _ => name.to_string(),
    }
}

fn insta(path: &str, before: &str, after: Option<&str>, ctx: &mut Ctx, report: &mut Report) {
    let Some((header, old_body, old_line)) = insta_parts(before) else { return };
    // insta always names the source file of the test; a file without it is something else.
    let Some(src) = insta_source(header) else { return };
    let new = after.map(|a| insta_parts(a).unwrap_or(("", a, 1)));
    if let Some((_, new_body, _)) = new
        && same_body(old_body, new_body)
    {
        return;
    }
    let name = insta_name(path);
    let names = |w: &Words| w.names(&name) || w.names(&format!("test_{name}"));
    // The source file of the change at `<prefix><src>`, where the snapshot sits under `<prefix>`
    // (in a workspace, `source:` is relative to the crate).
    let found: Vec<&str> = ctx
        .by_name
        .get(file_name(&src))
        .map(|v| {
            v.iter()
                .copied()
                .filter(|p| p.strip_suffix(src.as_str()).is_some_and(|pre| (pre.is_empty() || pre.ends_with('/')) && path.starts_with(pre)))
                .collect()
        })
        .unwrap_or_default();
    let mut state = Test::Kept;
    for p in found {
        match ctx.test_in(p, |w| w.insta, &names) {
            Test::Gone => state = Test::Gone,
            Test::Unknown if state == Test::Kept => state = Test::Unknown,
            _ => {}
        }
    }
    match new {
        Some((_, new_body, new_line)) => {
            if state == Test::Gone {
                return;
            }
            let (i, x, y) = first_diff(old_body.trim(), new_body.trim());
            let why = format!(
                "The stored insta snapshot `{name}` was rewritten and its test still compares with it, so the test now accepts the new output. It may be a real change of the output or a bug written into the snapshot."
            );
            report.push(item(
                path,
                new_line,
                &name,
                (Some(old_line + lead_lines(old_body) + i), shown_line(x)),
                (Some(new_line + lead_lines(new_body) + i), shown_line(y)),
                why,
            ));
        }
        None => {
            if state != Test::Kept {
                return;
            }
            let why = format!(
                "The insta snapshot `{name}` was removed while its test stays, so the next run writes it again from whatever the code outputs now and the test passes without checking it."
            );
            let first = old_body.trim().lines().next().unwrap_or("");
            report.push(item(path, 1, &name, (Some(old_line), shown_line(first)), (None, "file removed"), why));
        }
    }
}

// ---------------------------------------------------------------- golden files

fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(d, _)| d)
}

fn golden(path: &str, before: &[u8], after: Option<&str>, ctx: &mut Ctx, report: &mut Report) {
    let old = decode(before);
    if let (Some(o), Some(a)) = (&old, after)
        && same_body(o, a)
    {
        return;
    }
    let name = file_name(path).strip_suffix(".golden").unwrap_or("").to_string();
    let dir = parent(path);
    // Tests read golden files from `testdata/` next to them (Go), or from a folder below them.
    let owner = match dir.rsplit_once("/testdata") {
        Some((o, rest)) if rest.is_empty() || rest.starts_with('/') => o,
        _ if dir == "testdata" || dir.starts_with("testdata/") => "",
        _ => dir,
    };
    let removed = after.is_none();
    let candidates: Vec<&str> = ctx
        .tests
        .iter()
        .copied()
        .filter(|t| {
            let td = parent(t);
            td.is_empty() || td == dir || dir.starts_with(&format!("{td}/"))
        })
        .collect();
    let names = |w: &Words| w.names(&name);
    for t in candidates {
        let fc = ctx.by_path[t];
        if fc.before.is_none() {
            continue;
        }
        let (b, a) = ctx.sides(t);
        let Some(b) = b else { continue };
        let gone = match a {
            // A deleted test that read this file, or any deleted test of the package when the
            // file goes too (its name may be built at run time).
            None => names(b) || (removed && parent(t) == owner),
            Some(a) => (names(b) && !names(a)) || (b.golden && !a.golden),
        };
        if gone {
            return;
        }
    }
    let first_old = old.as_deref().map(|o| o.trim().lines().next().unwrap_or("").to_string()).unwrap_or_else(|| "(binary)".to_string());
    match after {
        Some(a) => {
            let o = old.as_deref().unwrap_or("");
            let (i, x, y) = first_diff(o, a);
            let why = "The golden file was rewritten while the tests that compare with it stay, so they now accept the new output. It may be a real change of the output or a bug written into the golden file.".to_string();
            report.push(item(path, i + 1, "", (Some(i + 1), shown_line(x)), (Some(i + 1), shown_line(y)), why));
        }
        None => {
            let why = "The golden file was removed while the tests that compare with it stay, so they no longer check the old output (or write it again from whatever the code outputs now).".to_string();
            report.push(item(path, 1, "", (Some(1), shown_line(&first_old)), (None, "file removed"), why));
        }
    }
}

// ---------------------------------------------------------------- test data

/// Data files of a fixture project, not lists of cases: what they hold is settings.
fn is_project_file(path: &str) -> bool {
    let name = file_name(path).to_ascii_lowercase();
    const NAMES: &[&str] = &[
        "package.json", "package-lock.json", "npm-shrinkwrap.json", "composer.json", "deno.json", "jsconfig.json", "lerna.json", "nx.json",
        "angular.json", "turbo.json", "vercel.json", "renovate.json", "pnpm-lock.yaml", "pnpm-workspace.yaml", "docker-compose.yml",
        "docker-compose.yaml", ".travis.yml", "mkdocs.yml", "action.yml", "action.yaml", "pubspec.yaml", ".pre-commit-config.yaml",
    ];
    NAMES.contains(&name.as_str())
        || name.starts_with("tsconfig")
        || name.starts_with(".eslintrc")
        || name.starts_with(".prettierrc")
        || name.starts_with(".babelrc")
        || name.ends_with(".config.json")
        || path.contains("/.github/")
        || path.contains("/node_modules/")
}

/// How many entries the lists of a file hold, by path (`$`, `$.cases`, `$[*].tests`), and
/// whether the path counts as a list of cases.
type Lists = HashMap<String, (usize, bool)>;

/// Count `n` entries of the list at `path`, allocating the path once.
fn add(out: &mut Lists, path: &str, n: usize, counts: bool) {
    match out.get_mut(path) {
        Some(e) => {
            e.0 += n;
            e.1 |= counts;
        }
        None => {
            out.insert(path.to_string(), (n, counts));
        }
    }
}

/// The deepest list path that counts as a list of cases (`$.suites[*].tests` is 3). Deeper
/// lists are parts of one case or of an expected output, such as a syntax tree.
const MAX_LIST_DEPTH: usize = 4;

/// A list inside another list counts only when it holds objects or lists: `$[*].items` of
/// `[{"items": [1, 2]}]` is the input of one case, not a list of cases.
fn json_lists(v: &Value, path: &mut String, in_list: bool, out: &mut Lists) {
    match v {
        Value::Array(xs) => {
            let counts = depth(path) <= MAX_LIST_DEPTH && (!in_list || xs.iter().any(|x| x.is_array() || x.is_object()));
            add(out, path, xs.len(), counts);
            let n = path.len();
            path.push_str("[*]");
            for x in xs {
                json_lists(x, path, true, out);
            }
            path.truncate(n);
        }
        Value::Object(m) => {
            let n = path.len();
            for (k, x) in m {
                path.push('.');
                path.push_str(k);
                json_lists(x, path, in_list, out);
                path.truncate(n);
            }
        }
        _ => {}
    }
}

/// The key of a YAML mapping line (`key: value`, `key:`), and its value.
fn yaml_key(s: &str) -> Option<(&str, &str)> {
    let (key, rest) = if let Some(q @ ('"' | '\'')) = s.chars().next() {
        let (key, rest) = s.strip_prefix(q)?.split_once(q)?;
        (key, rest.trim_start())
    } else {
        if s.starts_with(['{', '[', '&', '*', '!', '|', '>', '%', '@', '`', '#']) {
            return None;
        }
        let i = s.find(": ").or_else(|| s.ends_with(':').then(|| s.len() - 1))?;
        let (key, rest) = s.split_at_checked(i)?;
        (key.trim_end(), rest)
    };
    let value = rest.strip_prefix(':')?;
    if !(value.is_empty() || value.starts_with([' ', '\t'])) {
        return None;
    }
    let value = value.trim();
    Some((key, if value.starts_with('#') { "" } else { value }))
}

/// `|`, `>-`, `|2+`: the text of a block scalar follows on the next, deeper lines.
fn block_scalar(v: &str) -> bool {
    let v = v.split(" #").next().unwrap_or(v).trim();
    let mut c = v.chars();
    matches!(c.next(), Some('|' | '>')) && c.all(|x| x.is_ascii_digit() || x == '+' || x == '-')
}

/// The block lists of a YAML file (`- item` lines), by path, read line by line. Flow lists
/// (`[a, b]`) are not counted.
fn yaml_lists(text: &str) -> Lists {
    struct Level {
        indent: usize,
        seq: bool,
        /// A key whose value follows on the next lines.
        open: bool,
        /// Length of the path before this level.
        base: usize,
    }
    let mut out = Lists::new();
    let mut path = String::from("$");
    let mut stack: Vec<Level> = Vec::new();
    let mut block: Option<usize> = None;
    let pop = |stack: &mut Vec<Level>, path: &mut String, keep: &dyn Fn(&Level) -> bool| {
        while let Some(top) = stack.last() {
            if keep(top) {
                break;
            }
            path.truncate(top.base);
            stack.pop();
        }
    };
    for line in text.lines() {
        let body = line.trim_start_matches(' ');
        let indent = line.len() - body.len();
        let body = body.trim_end();
        if let Some(b) = block {
            if body.is_empty() || indent > b {
                continue;
            }
            block = None;
        }
        if body.is_empty() || body.starts_with('#') {
            continue;
        }
        if body == "---" || body.starts_with("--- ") || body == "..." {
            stack.clear();
            path.truncate(1);
            continue;
        }
        let (mut col, mut rest) = (indent, body);
        loop {
            if rest == "-" || rest.starts_with("- ") {
                pop(&mut stack, &mut path, &|l| l.indent <= col);
                // A key with a value on its own line does not hold this list.
                if stack.last().is_some_and(|l| !l.seq && l.indent == col && !l.open)
                    && let Some(top) = stack.pop()
                {
                    path.truncate(top.base);
                }
                if !stack.last().is_some_and(|l| l.seq && l.indent == col) {
                    stack.push(Level { indent: col, seq: true, open: false, base: path.len() });
                    path.push_str("[*]");
                }
                let nested = stack.iter().rev().skip(1).any(|l| l.seq);
                let content = rest.strip_prefix('-').unwrap_or(rest).trim_start();
                let container = content.is_empty() || content == "-" || content.starts_with("- ") || yaml_key(content).is_some();
                let base = stack.last().map_or(1, |l| l.base);
                let list = path.get(..base).unwrap_or("$");
                add(&mut out, list, 1, depth(list) <= MAX_LIST_DEPTH && (!nested || container));
                if content.is_empty() {
                    break;
                }
                if block_scalar(content) {
                    block = Some(col);
                    break;
                }
                col += rest.len() - content.len();
                rest = content;
                continue;
            }
            if let Some((key, value)) = yaml_key(rest) {
                pop(&mut stack, &mut path, &|l| l.indent < col);
                let open = value.is_empty() || ((value.starts_with('&') || value.starts_with('!')) && !value.contains(' '));
                stack.push(Level { indent: col, seq: false, open, base: path.len() });
                path.push('.');
                path.push_str(key);
                if block_scalar(value) {
                    block = Some(col);
                }
            }
            break;
        }
    }
    out
}

/// Records of a CSV file, quoted line breaks read. `None` when a quote is never closed.
fn csv_rows(text: &str) -> Option<usize> {
    let (mut rows, mut quoted, mut has) = (0, false, false);
    for c in text.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                has = true;
            }
            '\n' if !quoted => {
                rows += usize::from(has);
                has = false;
            }
            c if !c.is_whitespace() => has = true,
            _ => {}
        }
    }
    (!quoted).then_some(rows + usize::from(has))
}

fn depth(path: &str) -> usize {
    path.matches('.').count() + path.matches("[*]").count()
}

/// The line of `path`'s last key in `text`, or 1.
fn key_line(text: &str, path: &str) -> usize {
    let key = path.rsplit('.').next().unwrap_or("").split("[*]").next().unwrap_or("");
    if key.is_empty() || key == "$" {
        return 1;
    }
    let found = text.find(&format!("\"{key}\"")).or_else(|| text.find(&format!("{key}:")));
    found.and_then(|i| text.get(..i)).map_or(1, |head| head.matches('\n').count() + 1)
}

fn test_data(path: &str, before: &[u8], after: &[u8], report: &mut Report) {
    if is_project_file(path) {
        return;
    }
    let (Some(b), Some(a)) = (decode(before), decode(after)) else { return };
    if a == b {
        return;
    }
    let lower = path.to_ascii_lowercase();
    let lost: Option<(String, usize, usize)> = if lower.ends_with(".csv") {
        match (csv_rows(&b), csv_rows(&a)) {
            (Some(x), Some(y)) if y < x => Some(("rows".to_string(), x, y)),
            _ => None,
        }
    } else {
        let lists = |t: &str| -> Option<Lists> {
            if lower.ends_with(".json") {
                let v: Value = serde_json::from_str(t).ok()?;
                let mut out = Lists::new();
                json_lists(&v, &mut String::from("$"), false, &mut out);
                Some(out)
            } else {
                Some(yaml_lists(t))
            }
        };
        let (Some(lb), Some(la)) = (lists(&b), lists(&a)) else { return };
        let mut shrunk: Vec<(String, usize, usize)> = Vec::new();
        for (p, &(n, counts)) in &lb {
            let (m, counts_after) = la.get(p).copied().unwrap_or((0, false));
            if !(counts || counts_after) || m >= n {
                continue;
            }
            // A list that moved to a new key with as many entries was renamed, not cut.
            if !la.contains_key(p) && la.iter().any(|(q, &(k, c))| c && k >= n && !lb.contains_key(q) && depth(q) == depth(p)) {
                continue;
            }
            shrunk.push((p.clone(), n, m));
        }
        shrunk.sort_by(|x, y| depth(&x.0).cmp(&depth(&y.0)).then((y.1 - y.2).cmp(&(x.1 - x.2))).then(x.0.cmp(&y.0)));
        shrunk.into_iter().next()
    };
    let Some((what, n, m)) = lost else { return };
    let (place, line) = if what == "rows" { ("the file".to_string(), 1) } else { (format!("the list at `{what}`"), key_line(&a, &what)) };
    let why = format!("The test data lost entries: {place} had {n} and now has {m}, so tests that loop over it check fewer cases.");
    report.push(Item {
        rule: Rule::ShrunkTestData,
        file: path.to_string(),
        line,
        test: String::new(),
        before_line: None,
        before: format!("{what}: {n} entries"),
        after_line: Some(line),
        after: format!("{what}: {m} entries"),
        why,
    });
}
