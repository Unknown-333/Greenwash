//! Test helpers that live in other files.
//!
//! A check moved into a shared helper is not a removed check: the source of each
//! helper a test file imports (and of what that helper calls) is appended to the
//! test file, so the extractor inlines it like a helper of the same file. And a
//! helper that checks less makes every test that calls it check less, so changed
//! helpers are compared on their own.

use std::collections::{BTreeMap, HashMap, HashSet};

use tree_sitter::Node;

use crate::analyze::on_threads;
use crate::lang::{self, Lang, Parsed, decode, is_test_file, lang_of, named_children, text};
use crate::model::{ChangeSet, FileChange, Item, Report, Rule};

/// Folder names that hold test support code.
const TEST_DIRS: &[&str] = &["test", "tests", "__tests__", "test_utils", "testutils", "testutil", "test_helpers", "testhelpers", "e2e"];
/// Folders that often hold product code too: they count only with "helper" in the path.
const MAYBE_TEST_DIRS: &[&str] = &["testing", "spec", "specs"];
const TEST_FILE_MARKS: &[&str] = &["testutil", "test_util", "test-util", "testhelper", "test_helper", "test-helper", "test_support", "test-support"];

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
        || TEST_FILE_MARKS.iter().any(|m| stem.contains(m))
        || (dirs.split('/').any(|d| MAYBE_TEST_DIRS.contains(&d)) && path.to_ascii_lowercase().contains("helper"))
}

/// A function at the top level of a file.
#[derive(Clone)]
struct Function {
    /// 1-based line it starts on.
    line: usize,
    source: String,
    params: Vec<String>,
}

/// Is a Rust item marked as a test (`#[test]`, `#[tokio::test]`, `#[rstest]`)?
fn is_rust_test(node: Node, code: &str) -> bool {
    let mut previous = node.prev_named_sibling();
    while let Some(p) = previous.filter(|p| matches!(p.kind(), "attribute_item" | "line_comment" | "block_comment")) {
        if p.kind() == "attribute_item" && text(p, code).contains("test") {
            return true;
        }
        previous = p.prev_named_sibling();
    }
    false
}

/// The functions of `code` that are not tests, by name. When Python or JavaScript
/// defines a name twice, the last one is what runs.
fn functions(path: &str, code: &str) -> BTreeMap<String, Function> {
    let mut found = BTreeMap::new();
    let Some(lang) = lang_of(path) else { return found };
    let Some(parsed) = lang::parse(lang, code) else { return found };
    let go_test = |name: &str| lang == Lang::Go && ["Fuzz", "Benchmark", "Example"].iter().any(|p| name.starts_with(p));
    let mut add = |name: &str, node: Node, callable: Node, source: Option<String>| {
        if name.starts_with("test") || name.starts_with("Test") || go_test(name) || node.has_error() {
            return;
        }
        if lang == Lang::Rust && is_rust_test(node, code) {
            return;
        }
        let f = Function {
            line: node.start_position().row + 1,
            source: source.unwrap_or_else(|| text(node, code).to_string()),
            params: params(callable, code),
        };
        found.insert(name.to_string(), f);
    };
    let is_function = |v: Node| matches!(v.kind(), "arrow_function" | "function_expression" | "function");
    // `name(a) {..}`, `name: function (a) {..}` or `name = (a) => ..` as a plain function.
    let plain = |name: &str, value: Node| {
        let params = value.child_by_field_name("parameters").map_or_else(
            || value.child_by_field_name("parameter").map(|p| format!("({})", text(p, code))).unwrap_or_default(),
            |p| text(p, code).to_string(),
        );
        let body = value.child_by_field_name("body").map(|b| (b.kind() == "statement_block", text(b, code)));
        match body {
            Some((true, body)) => format!("function {name}{params} {body}"),
            Some((false, body)) => format!("const {name} = {params} => {body};"),
            None => String::new(),
        }
    };
    for top in named_children(parsed.tree.root_node()) {
        let node = if top.kind() == "export_statement" { top.child_by_field_name("declaration").unwrap_or(top) } else { top };
        let named = node.child_by_field_name("name").map(|n| text(n, code));
        match node.kind() {
            "function_definition" | "function_declaration" | "function_item" => {
                if let Some(name) = named {
                    add(name, node, node, None);
                }
            }
            // `const expectTotal = (a, b) => { .. }`
            "lexical_declaration" | "variable_declaration" => {
                for d in named_children(node).into_iter().filter(|d| d.kind() == "variable_declarator") {
                    if let (Some(name), Some(value)) = (d.child_by_field_name("name"), d.child_by_field_name("value"))
                        && is_function(value)
                    {
                        add(text(name, code), d, value, Some(format!("const {};", text(d, code))));
                    }
                }
            }
            // `check_user = lambda u: None`, `exports.check = (t) => {..}`, `module.exports = { check(t) {..} }`
            "expression_statement" => {
                let Some(assignment) = named_children(node).into_iter().next() else { continue };
                if !matches!(assignment.kind(), "assignment" | "assignment_expression") {
                    continue;
                }
                let (Some(left), Some(right)) = (assignment.child_by_field_name("left"), assignment.child_by_field_name("right")) else { continue };
                let target = text(left, code);
                if lang.is_py() && left.kind() == "identifier" && right.kind() == "lambda" {
                    let list = right.child_by_field_name("parameters").map(|p| text(p, code)).unwrap_or_default();
                    let body = right.child_by_field_name("body").map(|b| text(b, code)).unwrap_or_default();
                    add(target, node, right, Some(format!("def {target}({list}):\n    {body}")));
                } else if let Some(name) = target.strip_prefix("exports.").or_else(|| target.strip_prefix("module.exports."))
                    && is_function(right)
                {
                    add(name, node, right, Some(plain(name, right)));
                } else if target == "module.exports" && right.kind() == "object" {
                    for member in named_children(right) {
                        let (name, value) = match member.kind() {
                            "method_definition" => (member.child_by_field_name("name"), Some(member)),
                            "pair" => (member.child_by_field_name("key"), member.child_by_field_name("value").filter(|v| is_function(*v))),
                            _ => (None, None),
                        };
                        if let (Some(name), Some(value)) = (name, value) {
                            let name = text(name, code);
                            add(name, member, value, Some(plain(name, value)));
                        }
                    }
                }
            }
            _ => {}
        }
    }
    found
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
    let mut out = String::with_capacity(source.len());
    let mut rest = source;
    while let Some(start) = rest.find(is_word) {
        out.push_str(&rest[..start]);
        let end = rest[start..].find(|c| !is_word(c)).map_or(rest.len(), |e| start + e);
        let w = &rest[start..end];
        out.push_str(from.iter().position(|f| f == w).map_or(w, |i| to[i].as_str()));
        rest = &rest[end..];
    }
    out + rest
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$'
}

/// The words of `code`, to look names up in.
fn words(code: &str) -> HashSet<&str> {
    code.split(|c| !is_word(c)).filter(|w| !w.is_empty()).collect()
}

/// What a test file imports: `(module, names)`; `None` names the whole module.
type Imports = Vec<(String, Option<Vec<String>>)>;

fn imports(lang: Lang, code: &str) -> Imports {
    let mut found = Imports::new();
    let Some(parsed) = lang::parse(lang, code) else { return found };
    let quoted = |n: Node| text(n, code).trim_matches(['"', '\'', '`']).to_string();
    let mut stack = vec![parsed.tree.root_node()];
    while let Some(n) = stack.pop() {
        match n.kind() {
            "import_from_statement" => {
                let module = n.child_by_field_name("module_name").map(|m| text(m, code).to_string()).unwrap_or_default();
                let mut cursor = n.walk();
                let names: Vec<String> = n
                    .children_by_field_name("name", &mut cursor)
                    .filter(|c| c.kind() == "dotted_name")
                    .map(|c| text(c, code).to_string())
                    .collect();
                let all = named_children(n).iter().any(|c| c.kind() == "wildcard_import");
                found.push((module, (!all).then_some(names)));
            }
            "import_statement" => match n.child_by_field_name("source") {
                // JavaScript and TypeScript.
                Some(source) => {
                    let mut names = Vec::new();
                    let mut all = false;
                    for clause in named_children(n).into_iter().filter(|c| c.kind() == "import_clause") {
                        for part in named_children(clause) {
                            if part.kind() == "named_imports" {
                                names.extend(
                                    named_children(part)
                                        .into_iter()
                                        .filter(|s| s.child_by_field_name("alias").is_none())
                                        .filter_map(|s| s.child_by_field_name("name"))
                                        .map(|s| text(s, code).to_string()),
                                );
                            } else {
                                all = true;
                            }
                        }
                    }
                    found.push((quoted(source), (!all).then_some(names)));
                }
                // Python `import a.b`.
                None => {
                    let mut cursor = n.walk();
                    found.extend(n.children_by_field_name("name", &mut cursor).map(|c| {
                        let module = c.child_by_field_name("name").unwrap_or(c);
                        (text(module, code).to_string(), None)
                    }));
                }
            },
            "call_expression" if n.child_by_field_name("function").is_some_and(|f| matches!(text(f, code), "require" | "import")) => {
                let spec = n.child_by_field_name("arguments").map(named_children).and_then(|a| a.into_iter().next());
                if let Some(spec) = spec.filter(|s| matches!(s.kind(), "string" | "template_string")) {
                    // `const { a, b } = require("x")` names what it takes.
                    let pattern = n.parent().and_then(|p| p.child_by_field_name("name")).filter(|p| p.kind() == "object_pattern");
                    let names = pattern.map(|p| {
                        named_children(p)
                            .into_iter()
                            .filter(|c| c.kind() == "shorthand_property_identifier_pattern")
                            .map(|c| text(c, code).to_string())
                            .collect()
                    });
                    found.push((quoted(spec), names));
                }
            }
            _ => {}
        }
        stack.extend(named_children(n));
    }
    found
}

/// The folder of `path`, `.` and `..` of `relative` applied.
fn join(folder: &str, relative: &str) -> String {
    let mut parts: Vec<&str> = folder.split('/').filter(|p| !p.is_empty()).collect();
    for part in relative.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            p => parts.push(p),
        }
    }
    parts.join("/")
}

/// Does `path` end with the folders and name of `tail`?
fn ends_with_path(path: &str, tail: &str) -> bool {
    path == tail || path.ends_with(&format!("/{tail}"))
}

/// Which of the names used in `code` (of the test file `test`) can the helper file
/// `helper` provide? `None` means any of them.
fn provided<'a>(helper: &str, test: &str, lang: Lang, imports: &'a Imports, code: &str) -> Option<Option<HashSet<&'a str>>> {
    let folder = |p: &'_ str| p.rsplit_once('/').map(|(d, _)| d.to_string()).unwrap_or_default();
    let without_extension = helper.rsplit_once('.').map_or(helper, |(p, _)| p);
    if lang == Lang::Go {
        // A package is a folder.
        return (folder(helper) == folder(test)).then_some(None);
    }
    if lang == Lang::Rust {
        let mut stem = without_extension.rsplit('/').next().unwrap_or_default();
        if stem == "mod" {
            stem = without_extension.trim_end_matches("/mod").rsplit('/').next().unwrap_or_default();
        }
        return (code.contains(&format!("{stem}::")) || code.contains(&format!("use {stem};"))).then_some(None);
    }
    let mut names: HashSet<&str> = HashSet::new();
    let mut whole = false;
    for (module, wanted) in imports {
        let matches = if lang.is_py() {
            let module_without = without_extension.strip_suffix("/__init__").unwrap_or(without_extension);
            let dots = module.len() - module.trim_start_matches('.').len();
            let rest = module.trim_start_matches('.').replace('.', "/");
            let fits = |sub: &str| {
                let tail = [rest.as_str(), sub].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join("/");
                if dots == 0 {
                    !tail.is_empty() && ends_with_path(module_without, &tail)
                } else {
                    let up = "../".repeat(dots - 1);
                    module_without == join(&folder(test), &format!("{up}{tail}"))
                }
            };
            // `from tests import helpers` imports the module itself.
            if wanted.as_ref().is_some_and(|w| w.iter().any(|n| fits(n))) {
                whole = true;
            }
            fits("")
        } else if module.starts_with('.') {
            let target = join(&folder(test), module);
            let target = target.trim_end_matches(".js").trim_end_matches(".ts");
            without_extension == target || without_extension == format!("{target}/index") || helper == join(&folder(test), module)
        } else {
            // Path aliases: `@/test/utils`, `~/test/utils` or a `baseUrl` path.
            let rest = module.trim_start_matches("@/").trim_start_matches("~/");
            (rest != module || module.contains('/')) && (ends_with_path(without_extension, rest) || ends_with_path(without_extension, &format!("{rest}/index")))
        };
        if matches {
            match wanted {
                Some(w) => names.extend(w.iter().map(String::as_str)),
                None => whole = true,
            }
        }
    }
    if whole {
        Some(None)
    } else {
        (!names.is_empty()).then_some(Some(names))
    }
}

/// The text and functions of one side of a helper file.
type Side = Option<(String, BTreeMap<String, Function>)>;

/// The base and changed code of one test file with the helpers appended, already
/// parsed; `None` for a side with nothing added.
pub type Sides = [Option<(String, Parsed)>; 2];

/// What one side of a test file reaches, and the functions it defines itself.
type Found<'a> = (BTreeMap<&'a str, &'a str>, HashSet<String>);

/// The helper files of one change.
pub struct Shared {
    /// `(path, before, after)` of every changed helper file. Each is parsed here,
    /// once: a large change asks about it for every test file.
    files: Vec<(String, Side, Side)>,
    /// Names of helpers that may check something. Only these are appended to test
    /// files: a large change can share megabytes of set-up code.
    checking: HashSet<String>,
}

/// The names among `files` whose function looks like a check or calls one.
fn checking(files: &[(String, Side, Side)]) -> HashSet<String> {
    const IN_NAME: &[&str] = &["check", "verify", "expect", "assert", "ensure", "validate", "should"];
    const IN_BODY: &[&str] = &["assert", "expect", "should", "raises", "warns", "fail", "Fail", "Fatal", ".Error", "require.", "panic!", "verify"];
    let all: Vec<(&String, &str)> = files
        .iter()
        .flat_map(|(_, b, a)| [b, a])
        .flatten()
        .flat_map(|(_, functions)| functions.iter().map(|(name, f)| (name, f.source.as_str())))
        .collect();
    let mut found: HashSet<String> = all
        .iter()
        .filter(|(name, source)| {
            let lower = name.to_ascii_lowercase();
            IN_NAME.iter().any(|m| lower.contains(m)) || IN_BODY.iter().any(|m| source.contains(m))
        })
        .map(|(name, _)| (*name).clone())
        .collect();
    // A helper that calls one of those checks too.
    let calls: Vec<(&String, HashSet<&str>)> = all.iter().map(|(name, source)| (*name, words(source))).collect();
    loop {
        let more: Vec<String> = calls
            .iter()
            .filter(|(name, used)| !found.contains(*name) && used.iter().any(|w| found.contains(*w)))
            .map(|(name, _)| (*name).clone())
            .collect();
        if more.is_empty() {
            return found;
        }
        found.extend(more);
    }
}

impl Shared {
    pub fn new(cs: &ChangeSet) -> Shared {
        let read = |side: &Option<Vec<u8>>| side.as_deref().and_then(decode).filter(|t| !t.is_empty());
        let files: Vec<_> = cs
            .files
            .iter()
            .filter(|f| is_helper_file(&f.path))
            .map(|f| (f.path.clone(), read(&f.before), read(&f.after)))
            .filter(|(_, b, a)| b != a)
            .collect();
        let files = on_threads(files, |(path, b, a)| {
            let parse = |side: Option<String>| {
                side.map(|code| {
                    let found = functions(&path, &code);
                    (code, found)
                })
            };
            let (b, a) = (parse(b), parse(a));
            (path, b, a)
        });
        let checking = checking(&files);
        Shared { files, checking }
    }

    /// Does a helper file other than `path` define any of `used` on this side?
    fn offers(&self, path: &str, used: &HashSet<&str>, after: bool) -> bool {
        self.files
            .iter()
            .filter(|f| f.0 != path)
            .filter_map(|(_, b, a)| if after { a.as_ref() } else { b.as_ref() })
            .any(|(_, side)| side.keys().any(|name| used.contains(name.as_str()) && self.checking.contains(name)))
    }

    /// The helper functions, by name, that the test file `path` with `code` can
    /// reach on one side, and what those call in turn. `own` names the functions
    /// of the test file itself.
    fn reached(&self, path: &str, lang: Lang, code: &str, own: &HashSet<String>, after: bool) -> BTreeMap<&str, &str> {
        let used = words(code);
        let imports = imports(lang, code);
        let same_language =
            |l: Lang| l == lang || (matches!(l, Lang::Js | Lang::Ts | Lang::Tsx) && matches!(lang, Lang::Js | Lang::Ts | Lang::Tsx));
        // name -> the helper file it comes from; `None` when two could provide it.
        let mut picked: BTreeMap<&str, Option<usize>> = BTreeMap::new();
        for (i, (helper, b, a)) in self.files.iter().enumerate() {
            let Some((_, side)) = (if after { a } else { b }) else { continue };
            if helper == path || !lang_of(helper).is_some_and(same_language) {
                continue;
            }
            let Some(names) = provided(helper, path, lang, &imports, code) else { continue };
            for name in side.keys().map(String::as_str) {
                if used.contains(name) && names.as_ref().is_none_or(|n| n.contains(name)) {
                    picked.entry(name).and_modify(|e| *e = None).or_insert(Some(i));
                }
            }
        }
        // The test file's own function wins over a shared one of the same name.
        let mut queue: Vec<(&str, usize)> = picked.iter().filter_map(|(n, i)| Some((*n, (*i)?))).filter(|(n, _)| !own.contains(*n)).collect();
        let mut sources: BTreeMap<&str, &str> = BTreeMap::new();
        while let Some((name, i)) = queue.pop() {
            let (_, b, a) = &self.files[i];
            let Some((_, side)) = (if after { a } else { b }) else { continue };
            let Some(f) = side.get(name) else { continue };
            if sources.insert(name, f.source.as_str()).is_some() {
                continue;
            }
            let calls = words(&f.source);
            queue.extend(side.keys().map(String::as_str).filter(|k| calls.contains(k) && !sources.contains_key(k) && !own.contains(*k)).map(|k| (k, i)));
        }
        sources.retain(|name, _| self.checking.contains(*name));
        sources
    }

    /// For each test file of the change, its base and changed code with the helpers
    /// it reaches appended. Lines of the test file do not move. A file without
    /// anything to add is left out.
    pub fn with_helpers(&self, cs: &ChangeSet) -> HashMap<String, Sides> {
        // Only checking helpers are filled in.
        if self.checking.is_empty() {
            return HashMap::new();
        }
        let tests: Vec<(&str, Lang, [Option<String>; 2])> = cs
            .files
            .iter()
            .filter(|f| is_test_file(&f.path))
            .filter_map(|f| {
                let read = |side: &Option<Vec<u8>>| side.as_deref().and_then(decode);
                Some((f.path.as_str(), lang_of(&f.path)?, [read(&f.before), read(&f.after)]))
            })
            .collect();
        // Per file and side: what is found, and the names the file defines itself.
        let found: Vec<[Found; 2]> = on_threads(tests.iter().collect(), |(path, lang, code)| {
            let may = [0, 1].map(|side| code[side].as_deref().is_some_and(|c| self.offers(path, &words(c), side == 1)));
            // Parse the file only when a helper may matter to it, or when it has one
            // side and so may be where another file's test came from.
            if code.iter().all(Option::is_some) && !may[0] && !may[1] {
                return Default::default();
            }
            [0, 1].map(|side| {
                let Some(code) = code[side].as_deref() else { return Default::default() };
                // A test file in a test folder is a helper file too, already read.
                let read = self.files.iter().filter(|f| f.0 == *path).find_map(|(_, b, a)| if side == 1 { a.as_ref() } else { b.as_ref() });
                let own: HashSet<String> = match read.filter(|(text, _)| text == code) {
                    Some((_, found)) => found.keys().cloned().collect(),
                    None => functions(path, code).into_keys().collect(),
                };
                let reached = if may[side] { self.reached(path, *lang, code, &own, side == 1) } else { BTreeMap::new() };
                (reached, own)
            })
        });
        fn names<'a>(found: &'a Found) -> impl Iterator<Item = &'a str> {
            found.0.keys().copied().chain(found.1.iter().map(String::as_str))
        }
        // Over all files, for a test that moved to another file.
        let resolved: [HashSet<&str>; 2] = [0, 1].map(|side| found.iter().flat_map(|f| names(&f[side])).collect());
        let used: [HashSet<&str>; 2] = [0, 1].map(|side| tests.iter().filter_map(|t| t.2[side].as_deref()).flat_map(words).collect());
        on_threads(tests.iter().zip(&found).collect(), |((path, lang, code), found)| {
            let sides = [0, 1].map(|side| {
                // Most files reach no helper.
                let text = code[side].as_deref().filter(|_| !found[side].0.is_empty())?;
                let other = 1 - side;
                // What the other version of this file finds and uses; of all files when
                // the file has no other version.
                let (named, words_there): (HashSet<&str>, HashSet<&str>);
                let (there, calls) = match code[other].as_deref() {
                    Some(c) => {
                        named = names(&found[other]).collect();
                        words_there = words(c);
                        (&named, &words_there)
                    }
                    None => (&resolved[other], &used[other]),
                };
                // A helper both versions call is filled in on both or on neither: it may
                // live in an unchanged file, or have moved out of the test folders, and
                // filling in one side alone would look like a changed check.
                let added: Vec<&str> = found[side]
                    .0
                    .iter()
                    .filter(|(name, _)| there.contains(*name) || !calls.contains(*name))
                    .map(|(_, source)| *source)
                    .collect();
                if added.is_empty() {
                    return None;
                }
                let joined = format!("{text}\n\n{}\n", added.join("\n\n"));
                // Never make a readable file unreadable.
                let parsed = lang::parse(*lang, &joined).filter(|p| p.error_line.is_none())?;
                Some((joined, parsed))
            });
            sides.iter().any(Option::is_some).then(|| (path.to_string(), sides))
        })
        .into_iter()
        .flatten()
        .collect()
    }

    /// Report checks that a changed helper no longer makes. `check` analyzes the
    /// synthetic test files without looking for helpers again.
    pub fn add_weakened(&self, report: &mut Report, check: impl Fn(&ChangeSet) -> Report) {
        // An inlined check reads code (in helper); the helper alone reads code.
        let key = |i: &Item| (bare(&i.before).to_string(), bare(&i.after).to_string());
        let mut seen: HashSet<(String, String)> = report.findings.iter().map(key).collect();
        for (path, before, after) in &self.files {
            let (Some((_, before)), Some((_, new))) = (before, after) else { continue };
            let Some(lang) = lang_of(path) else { continue };
            // A helper the same test file calls is already followed by the extractor.
            let followed_here: HashSet<&str> = if is_test_file(path) {
                // How many functions of the file name each word: more than one for a
                // name means something besides its own definition calls it.
                let mut named: HashMap<&str, usize> = HashMap::new();
                for f in new.values() {
                    for word in words(&f.source) {
                        *named.entry(word).or_default() += 1;
                    }
                }
                new.keys().map(String::as_str).filter(|n| named.get(n).is_some_and(|&c| c > 1)).collect()
            } else {
                HashSet::new()
            };
            let changed: Vec<(&str, &Function, Function)> = before
                .iter()
                .filter_map(|(name, old)| {
                    let f = new.get(name)?;
                    let source = renamed(&f.source, &f.params, &old.params);
                    (source != old.source && !followed_here.contains(name.as_str())).then(|| (name.as_str(), old, Function { source, ..f.clone() }))
                })
                .collect();
            if changed.is_empty() {
                continue;
            }
            // One test per changed helper, next to every function of the file, so that
            // what a helper calls is followed.
            let synthetic = |functions: &BTreeMap<String, Function>, after: bool| {
                let mut code = if lang == Lang::Go { "package h\n\n".to_string() } else { String::new() };
                for (name, f) in functions {
                    let own = changed.iter().find(|c| after && c.0 == name).map(|c| &c.2);
                    code.push_str(&own.unwrap_or(f).source);
                    code.push_str("\n\n");
                }
                for (name, old, _) in &changed {
                    code.push_str(&wrapper(lang, name, old));
                }
                code
            };
            let file = match lang {
                Lang::Py => "tests/test_shared_helper.py",
                Lang::Js => "tests/shared_helper.test.js",
                Lang::Ts | Lang::Tsx => "tests/shared_helper.test.ts",
                Lang::Go => "tests/shared_helper_test.go",
                Lang::Rust => "tests/shared_helper.rs",
                Lang::Java => continue,
            };
            let cs = ChangeSet {
                files: vec![FileChange {
                    path: file.to_string(),
                    before: Some(synthetic(before, false).into_bytes()),
                    after: Some(synthetic(new, true).into_bytes()),
                }],
            };
            for item in check(&cs).findings.into_iter().filter(|i| i.rule == Rule::WeakenedAssertion) {
                let Some((name, old, f)) = changed.iter().find(|c| item.test.ends_with(&title(lang, c.0))) else { continue };
                if !seen.insert(key(&item)) {
                    continue;
                }
                let (was, now) = (bare(&item.before).to_string(), bare(&item.after).to_string());
                let at = |f: &Function, code: &str| {
                    let start: String = code.chars().take(60).collect();
                    f.line + f.source.lines().position(|l| !start.is_empty() && l.contains(start.trim_end_matches("..."))).unwrap_or(0)
                };
                let new_line = new.get(*name).map_or(f.line, |n| at(n, &now));
                report.push(Item {
                    file: path.clone(),
                    test: format!("helper {name}"),
                    line: new_line,
                    after_line: (!now.is_empty()).then_some(new_line),
                    before_line: (!was.is_empty()).then(|| at(old, &was)),
                    why: format!("in a shared helper: {}", item.why),
                    before: was,
                    after: now,
                    rule: item.rule,
                });
            }
        }
    }
}

/// The name of the synthetic test that calls helper `name`.
fn title(lang: Lang, name: &str) -> String {
    match lang {
        Lang::Py => format!("test_helper_{name}"),
        Lang::Go => format!("TestHelper_{name}"),
        Lang::Rust => format!("helper_{name}"),
        _ => format!("helper {name}"),
    }
}

/// A test that calls `name` with its own parameter names.
fn wrapper(lang: Lang, name: &str, f: &Function) -> String {
    let title = title(lang, name);
    let args = f.params.join(", ");
    match lang {
        Lang::Py => format!("def {title}():\n    {name}({args})\n\n\n"),
        Lang::Js | Lang::Ts | Lang::Tsx => format!("test('{title}', async () => {{\n  await {name}({args});\n}});\n\n"),
        Lang::Go => {
            // `t *testing.T` or `tb testing.TB`: the test takes the helper's name for it.
            let first = f.params.first().filter(|_| f.source.split(')').next().is_some_and(|s| s.contains("testing.")));
            let t = first.map_or("t", String::as_str);
            format!("func {title}({t} *testing.T) {{\n\t{name}({args})\n}}\n\n")
        }
        Lang::Rust => format!("#[test]\nfn {title}() {{\n    {name}({args});\n}}\n\n"),
        Lang::Java => String::new(),
    }
}

fn bare(code: &str) -> &str {
    code.split(" (in ").next().unwrap_or(code)
}
