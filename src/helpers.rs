//! Test helpers that live in other files.
//!
//! A check moved into a shared helper is not a removed check: the helper's source
//! is appended to the test file that uses it, so the extractor inlines it like a
//! helper of the same file. And a helper that checks less makes every test that
//! calls it check less, so changed helpers are compared on their own.

use std::collections::{BTreeMap, HashSet};

use tree_sitter::Node;

use crate::lang::{self, Lang, decode, lang_of, named_children, text};
use crate::model::{ChangeSet, FileChange, Item, Report, Rule};

/// Folder names that hold test support code.
const TEST_DIRS: &[&str] =
    &["test", "tests", "testing", "__tests__", "spec", "specs", "test_utils", "testutils", "testutil", "test_helpers", "testhelpers"];

/// Can `path` hold checks that tests in other files share? Java is left out: its
/// helpers are methods of classes and need the class to be read.
pub fn is_helper_file(path: &str) -> bool {
    let Some(lang) = lang_of(path) else { return false };
    if lang == Lang::Java {
        return false;
    }
    let (dirs, name) = path.rsplit_once('/').unwrap_or(("", path));
    let stem = name.split('.').next().unwrap_or_default().to_ascii_lowercase();
    name == "conftest.py"
        || (lang == Lang::Go && name.ends_with("_test.go"))
        || dirs.split('/').any(|d| TEST_DIRS.contains(&d))
        || ["helper", "testutil", "test_util", "test-util"].iter().any(|m| stem.contains(m))
}

/// A function at the top level of a file.
#[derive(Clone)]
struct Function {
    /// 1-based line it starts on.
    line: usize,
    source: String,
    params: Vec<String>,
}

/// The top-level functions of `code` that are not tests, by name. A name used
/// twice is left out: which one a call means is not known.
fn functions(path: &str, code: &str) -> BTreeMap<String, Function> {
    let mut found: BTreeMap<String, Option<Function>> = BTreeMap::new();
    let Some(lang) = lang_of(path) else { return BTreeMap::new() };
    let Some(parsed) = lang::parse(lang, code) else { return BTreeMap::new() };
    let mut add = |name: Option<Node>, node: Node, source: Option<String>| {
        let Some(name) = name.map(|n| text(n, code).to_string()) else { return };
        if name.starts_with("test") || name.starts_with("Test") || node.has_error() {
            return;
        }
        let callable = node.child_by_field_name("value").unwrap_or(node);
        let f = Function {
            line: node.start_position().row + 1,
            source: source.unwrap_or_else(|| text(node, code).to_string()),
            params: params(callable, code),
        };
        found.entry(name).and_modify(|e| *e = None).or_insert(Some(f));
    };
    for top in named_children(parsed.tree.root_node()) {
        let node = if top.kind() == "export_statement" { top.child_by_field_name("declaration").unwrap_or(top) } else { top };
        match node.kind() {
            "function_definition" | "function_declaration" | "function_item" => add(node.child_by_field_name("name"), node, None),
            // `const expectTotal = (a, b) => { .. }`
            "lexical_declaration" | "variable_declaration" => {
                for d in named_children(node).into_iter().filter(|d| d.kind() == "variable_declarator") {
                    let value = d.child_by_field_name("value");
                    if value.is_some_and(|v| matches!(v.kind(), "arrow_function" | "function_expression" | "function")) {
                        add(d.child_by_field_name("name"), d, Some(format!("const {};", text(d, code))));
                    }
                }
            }
            _ => {}
        }
    }
    found.into_iter().filter_map(|(n, f)| f.map(|f| (n, f))).collect()
}

/// The parameter names of a function node, in order.
fn params(function: Node, code: &str) -> Vec<String> {
    let Some(list) = function.child_by_field_name("parameters").or_else(|| function.child_by_field_name("parameter")) else {
        return Vec::new();
    };
    if list.kind() == "identifier" {
        return vec![text(list, code).to_string()];
    }
    named_children(list)
        .into_iter()
        .flat_map(|p| {
            if p.kind() == "identifier" {
                vec![p]
            } else {
                named_children(p).into_iter().filter(|c| c.kind() == "identifier").collect()
            }
        })
        .map(|n| text(n, code).to_string())
        .collect()
}

/// `source` with each word of `from` replaced by the word at the same place in
/// `to`, so that renaming a helper's parameters is not a change.
fn renamed(source: &str, from: &[String], to: &[String]) -> String {
    if from.len() != to.len() || from == to {
        return source.to_string();
    }
    let word = |c: char| c.is_alphanumeric() || c == '_' || c == '$';
    let mut out = String::with_capacity(source.len());
    let mut rest = source;
    while let Some(start) = rest.find(word) {
        out.push_str(&rest[..start]);
        let end = rest[start..].find(|c| !word(c)).map_or(rest.len(), |e| start + e);
        let w = &rest[start..end];
        out.push_str(from.iter().position(|f| f == w).map_or(w, |i| to[i].as_str()));
        rest = &rest[end..];
    }
    out + rest
}

/// The words of `code`, to look names up in.
fn words(code: &str) -> HashSet<&str> {
    code.split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '$')).filter(|w| !w.is_empty()).collect()
}

/// The top-level functions of one side of a helper file.
type Side = Option<BTreeMap<String, Function>>;

/// The helper files of one change.
pub struct Shared {
    /// `(path, before, after)` of every changed helper file. Each is parsed here,
    /// once: a large change asks about it for every test file.
    files: Vec<(String, Side, Side)>,
}

impl Shared {
    pub fn new(cs: &ChangeSet) -> Shared {
        let read = |side: &Option<Vec<u8>>| side.as_deref().and_then(decode).filter(|t| !t.is_empty());
        let files = cs
            .files
            .iter()
            .filter(|f| is_helper_file(&f.path))
            .map(|f| (f.path.clone(), read(&f.before), read(&f.after)))
            .filter(|(_, b, a)| b != a)
            .map(|(path, b, a)| {
                let parse = |side: Option<String>| side.map(|code| functions(&path, &code));
                let (b, a) = (parse(b), parse(a));
                (path, b, a)
            })
            .collect();
        Shared { files }
    }

    /// `code` of the test file `path` with the helpers it calls from other changed
    /// files appended, from the base (`after == false`) or the changed side. Lines
    /// of the test file do not move. `None` when there is nothing to add.
    pub fn with_helpers(&self, path: &str, code: &str, after: bool) -> Option<String> {
        let lang = lang_of(path)?;
        if self.files.is_empty() {
            return None;
        }
        let used = words(code);
        let mut add: BTreeMap<&str, Option<&str>> = BTreeMap::new();
        for (helper, b, a) in &self.files {
            let same_language = lang_of(helper).is_some_and(|l| {
                l == lang || (matches!(l, Lang::Js | Lang::Ts | Lang::Tsx) && matches!(lang, Lang::Js | Lang::Ts | Lang::Tsx))
            });
            let Some(side) = (if after { a } else { b }) else { continue };
            if helper == path || !same_language {
                continue;
            }
            for (name, f) in side.iter().filter(|(name, _)| used.contains(name.as_str())) {
                add.entry(name).and_modify(|e| *e = None).or_insert(Some(&f.source));
            }
        }
        if add.is_empty() {
            return None;
        }
        // The test file's own function wins over a shared one of the same name.
        for name in functions(path, code).keys() {
            add.remove(name.as_str());
        }
        let added: Vec<&str> = add.into_values().flatten().collect();
        if added.is_empty() {
            return None;
        }
        let joined = format!("{code}\n\n{}\n", added.join("\n\n"));
        // Never make a readable file unreadable.
        lang::parse(lang, &joined).is_some_and(|p| p.error_line.is_none()).then_some(joined)
    }

    /// Report checks that a changed helper no longer makes. `check` analyzes one
    /// synthetic test file without looking for helpers again.
    pub fn add_weakened(&self, report: &mut Report, check: impl Fn(&ChangeSet) -> Report) {
        // An inlined check reads code (in helper); the helper alone reads code.
        let key = |i: &Item| (bare(&i.before).to_string(), bare(&i.after).to_string());
        let mut seen: HashSet<(String, String)> = report.findings.iter().map(key).collect();
        for (path, before, after) in &self.files {
            let (Some(before), Some(new)) = (before, after) else { continue };
            for (name, old) in before {
                let Some(f) = new.get(name) else { continue };
                let f = Function { source: renamed(&f.source, &f.params, &old.params), ..f.clone() };
                if f.source == old.source {
                    continue;
                }
                let (Some((file, b)), Some((_, a))) = (as_test(path, name, old), as_test(path, name, &f)) else { continue };
                let cs = ChangeSet {
                    files: vec![FileChange { path: file.to_string(), before: Some(b.into_bytes()), after: Some(a.into_bytes()) }],
                };
                for mut item in check(&cs).findings.into_iter().filter(|i| i.rule == Rule::WeakenedAssertion) {
                    if seen.insert(key(&item)) {
                        item = Item { file: path.clone(), test: format!("helper {name}"), why: format!("in a shared helper: {}", item.why), ..item };
                        report.push(item);
                    }
                }
            }
        }
    }
}

fn bare(code: &str) -> &str {
    code.split(" (in ").next().unwrap_or(code)
}

/// The helper as a test of its own, at the same line: `(synthetic path, code)`.
fn as_test(path: &str, name: &str, f: &Function) -> Option<(&'static str, String)> {
    let pad = "\n".repeat(f.line.saturating_sub(1));
    let src = f.source.as_str();
    Some(match lang_of(path)? {
        Lang::Py => ("tests/test_shared_helper.py", format!("{pad}{}", src.replacen("def ", "def test_helper_", 1))),
        Lang::Js | Lang::Ts | Lang::Tsx => {
            let body = match src.strip_prefix("const ") {
                Some(rest) => rest.split_once('=')?.1.trim().trim_end_matches(';').to_string(),
                None => src.replacen(name, "", 1),
            };
            let file = if lang_of(path) == Some(Lang::Js) { "tests/shared_helper.test.js" } else { "tests/shared_helper.test.ts" };
            (file, format!("{pad}test('{name}', {body});\n"))
        }
        Lang::Go => {
            // Keep the body; give it the signature `go test` collects.
            let brace = src.find(") {").or_else(|| src.find("{"))?;
            let lines = "\n".repeat(src[..brace].matches('\n').count());
            let t = src.split_once("*testing.T").and_then(|(head, _)| head.rsplit(['(', ',']).next()).map(str::trim);
            let t = t.filter(|t| !t.is_empty()).unwrap_or("t");
            let body = &src[src[brace..].find('{')? + brace..];
            ("tests/shared_helper_test.go", format!("package h\n{}func TestHelper_{name}({t} *testing.T) {lines}{body}\n", "\n".repeat(f.line.saturating_sub(2))))
        }
        Lang::Rust => {
            let body = src.strip_prefix("pub(crate) ").or_else(|| src.strip_prefix("pub ")).unwrap_or(src);
            ("tests/shared_helper.rs", format!("{pad}#[test] {body}\n"))
        }
        Lang::Java => return None,
    })
}
