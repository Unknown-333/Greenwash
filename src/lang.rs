//! File classification, parsing and token normalization.

use tree_sitter::{Node, Parser, Tree};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    Js,
    Ts,
    Tsx,
    Py,
}

impl Lang {
    pub fn is_py(self) -> bool {
        self == Lang::Py
    }

    fn grammar(self) -> tree_sitter::Language {
        match self {
            Lang::Js => tree_sitter_javascript::LANGUAGE.into(),
            Lang::Ts => tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
            Lang::Tsx => tree_sitter_typescript::LANGUAGE_TSX.into(),
            Lang::Py => tree_sitter_python::LANGUAGE.into(),
        }
    }
}

pub fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// Language by extension, for any source file.
pub fn lang_of(path: &str) -> Option<Lang> {
    let name = file_name(path);
    let ext = name.rsplit_once('.')?.1.to_ascii_lowercase();
    match ext.as_str() {
        "py" => Some(Lang::Py),
        "js" | "jsx" | "mjs" | "cjs" => Some(Lang::Js),
        "ts" | "mts" | "cts" => Some(Lang::Ts),
        "tsx" => Some(Lang::Tsx),
        _ => None,
    }
}

/// True when Jest, Vitest, pytest or unittest would collect tests from this path by default.
pub fn is_test_file(path: &str) -> bool {
    let Some(lang) = lang_of(path) else {
        return false;
    };
    let name = file_name(path);
    if lang.is_py() {
        let lower = name.to_ascii_lowercase();
        let stem = &lower[..lower.len() - 3];
        return lower.starts_with("test") || stem.ends_with("_test");
    }
    // Jest `?(*.)+(spec|test).[jt]s?(x)` and Vitest `*.{test,spec}.?(c|m)[jt]s?(x)`:
    // `.test` or `.spec` must come right before the extension.
    let stem = name.rsplit_once('.').map(|(s, _)| s).unwrap_or(name);
    if stem.ends_with(".test") || stem.ends_with(".spec") || stem == "test" || stem == "spec" {
        return true;
    }
    let mut dirs: Vec<&str> = path.split('/').collect();
    dirs.pop();
    dirs.contains(&"__tests__")
}

/// The base name a test file is named after: `cart.test.ts` and `test_cart.py` give `cart`.
pub fn tested_stem(path: &str) -> Option<String> {
    let name = file_name(path);
    let lang = lang_of(name)?;
    if lang.is_py() {
        let stem = name.strip_suffix(".py")?;
        if let Some(s) = stem.strip_prefix("test_") {
            return Some(s.to_string());
        }
        if let Some(s) = stem.strip_suffix("_test") {
            return Some(s.to_string());
        }
        return None;
    }
    for marker in [".test.", ".spec."] {
        if let Some(i) = name.find(marker) {
            return Some(name[..i].to_string());
        }
    }
    name.split('.').next().map(str::to_string)
}

/// Decode a file: UTF-8, no BOM, LF line endings. `None` for binary or invalid UTF-8.
pub fn decode(bytes: &[u8]) -> Option<String> {
    let s = std::str::from_utf8(bytes).ok()?;
    let s = s.strip_prefix('\u{feff}').unwrap_or(s);
    if s.contains('\0') {
        return None;
    }
    Some(s.replace("\r\n", "\n").replace('\r', "\n"))
}

pub struct Parsed {
    pub lang: Lang,
    pub tree: Tree,
    /// 1-based line of the first syntax error, if any.
    pub error_line: Option<usize>,
}

fn parse_with(lang: Lang, text: &str) -> Option<Parsed> {
    let mut p = Parser::new();
    p.set_language(&lang.grammar()).ok()?;
    let tree = p.parse(text, None)?;
    let error_line = first_error(tree.root_node());
    Some(Parsed { lang, tree, error_line })
}

/// Parse a file. Plain `.js` files that fail are retried with the TSX grammar,
/// which also reads Flow-style annotations and JSX.
pub fn parse(lang: Lang, text: &str) -> Option<Parsed> {
    let first = parse_with(lang, text)?;
    if first.error_line.is_some() && lang == Lang::Js
        && let Some(second) = parse_with(Lang::Tsx, text)
            && second.error_line.is_none() {
                return Some(second);
            }
    Some(first)
}

fn first_error(root: Node) -> Option<usize> {
    if !root.has_error() {
        return None;
    }
    let mut stack = vec![root];
    let mut best: Option<usize> = None;
    while let Some(n) = stack.pop() {
        if n.is_error() || n.is_missing() {
            let line = n.start_position().row + 1;
            best = Some(best.map_or(line, |b| b.min(line)));
            continue;
        }
        if n.has_error() {
            let mut c = n.walk();
            for ch in n.children(&mut c) {
                stack.push(ch);
            }
        }
    }
    best.or(Some(root.start_position().row + 1))
}

pub fn text<'a>(node: Node, src: &'a str) -> &'a str {
    &src[node.byte_range()]
}

pub fn line(node: Node) -> usize {
    node.start_position().row + 1
}

/// One-line display form of a node, whitespace collapsed, capped in length.
pub fn snippet(node: Node, src: &str) -> String {
    snippet_str(text(node, src))
}

pub fn snippet_str(s: &str) -> String {
    let mut out = String::new();
    for word in s.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    if out.chars().count() > 160 {
        let cut: String = out.chars().take(157).collect();
        return format!("{cut}...");
    }
    out
}

/// The first line of a node, trimmed.
pub fn first_line(node: Node, src: &str) -> String {
    snippet_str(text(node, src).lines().next().unwrap_or(""))
}

pub fn children(node: Node) -> Vec<Node> {
    let mut c = node.walk();
    node.children(&mut c).collect()
}

pub fn named_children(node: Node) -> Vec<Node> {
    let mut c = node.walk();
    node.named_children(&mut c).collect()
}

/// Normalized tokens of a node: comments dropped, string quotes unified,
/// JS semicolons and trailing commas dropped, and in Python `self.` removed.
pub fn tokens(node: Node, src: &str, lang: Lang) -> Vec<String> {
    let mut out = Vec::new();
    push_tokens(node, src, lang, &mut out);
    finish_tokens(out, lang)
}

pub fn finish_tokens(raw: Vec<String>, lang: Lang) -> Vec<String> {
    let mut out: Vec<String> = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        let t = &raw[i];
        if t == ","
            && let Some(next) = raw.get(i + 1)
                && (next == ")" || next == "]" || next == "}") {
                    i += 1;
                    continue;
                }
        if lang.is_py() && t == "self" && raw.get(i + 1).map(String::as_str) == Some(".") {
            i += 2;
            continue;
        }
        out.push(t.clone());
        i += 1;
    }
    out
}

fn push_tokens(node: Node, src: &str, lang: Lang, out: &mut Vec<String>) {
    let kind = node.kind();
    if kind == "comment" || kind == "html_comment" {
        return;
    }
    if lang.is_py() {
        if kind == "string" {
            out.push(py_string_token(text(node, src)));
            return;
        }
    } else {
        // `{ times }` is `{ times: times }`: spell it out so both forms compare equal.
        // Object keys get their own token (`K:times`), so a key never looks like the
        // variable of the same name.
        if kind == "shorthand_property_identifier" {
            let t = text(node, src).to_string();
            out.push(format!("K:{t}"));
            out.push(":".to_string());
            out.push(t);
            return;
        }
        if kind == "pair"
            && let Some(key) = node.child_by_field_name("key")
                && key.kind() == "property_identifier" {
                    out.push(format!("K:{}", text(key, src)));
                    let mut c = node.walk();
                    for ch in node.children(&mut c) {
                        if ch.id() != key.id() {
                            push_tokens(ch, src, lang, out);
                        }
                    }
                    return;
                }
        // TypeScript-only syntax does not change what a test checks:
        // `user!.name`, `x as T`, `x satisfies T`, type arguments and annotations.
        match kind {
            "type_annotation" | "type_arguments" | "type_parameters" | "omitting_type_annotation"
            | "adding_type_annotation" | "opting_type_annotation" => return,
            "non_null_expression" | "as_expression" | "satisfies_expression" => {
                if let Some(inner) = node.named_child(0) {
                    push_tokens(inner, src, lang, out);
                }
                return;
            }
            _ => {}
        }
        if kind == "string" {
            let t = text(node, src);
            out.push(format!("S:{}", strip_ends(t, 1)));
            return;
        }
        if kind == "template_string" {
            let t = text(node, src);
            let has_sub = named_children(node).iter().any(|c| c.kind() == "template_substitution");
            let prefix = if has_sub { "T:" } else { "S:" };
            out.push(format!("{prefix}{}", strip_ends(t, 1)));
            return;
        }
    }
    if node.child_count() == 0 {
        let t = text(node, src);
        if t.is_empty() || (!lang.is_py() && t == ";") {
            return;
        }
        out.push(t.to_string());
        return;
    }
    let mut c = node.walk();
    for ch in node.children(&mut c) {
        push_tokens(ch, src, lang, out);
    }
}

fn strip_ends(s: &str, n: usize) -> &str {
    if s.len() >= 2 * n && s.is_char_boundary(n) && s.is_char_boundary(s.len() - n) {
        &s[n..s.len() - n]
    } else {
        s
    }
}

fn py_string_token(raw: &str) -> String {
    let prefix_len = raw.chars().take_while(|c| "rRbBuUfF".contains(*c)).count();
    let prefix = raw[..prefix_len].to_ascii_lowercase();
    let rest = &raw[prefix_len..];
    let inner = if rest.starts_with("\"\"\"") || rest.starts_with("'''") {
        strip_ends(rest, 3)
    } else {
        strip_ends(rest, 1)
    };
    if prefix.contains('f') {
        format!("F:{inner}")
    } else {
        format!("S:{inner}")
    }
}

/// Share of tokens that line up in order (0.0 to 1.0), from a Myers diff.
pub fn similarity(a: &[String], b: &[String]) -> f64 {
    similarity_parts(a, b, 0.4).0
}

/// `(ratio, kept)`: `ratio` is the share of tokens of both sides that line up in
/// order; `kept` is the share of `a` found in `b` in order (1.0 when `b` holds
/// all of `a`, for example a test whose body grew). Pairs whose sizes make a
/// ratio of `floor` and a `kept` of 0.95 both impossible are skipped.
pub fn similarity_parts(a: &[String], b: &[String], floor: f64) -> (f64, f64) {
    if a.is_empty() && b.is_empty() {
        return (1.0, 1.0);
    }
    if a.is_empty() || b.is_empty() {
        return (0.0, 0.0);
    }
    let (short, long) = if a.len() < b.len() { (a.len(), b.len()) } else { (b.len(), a.len()) };
    let best_ratio = (2 * short) as f64 / ((short + long) as f64);
    let best_kept = (b.len().min(a.len())) as f64 / a.len() as f64;
    if best_ratio < floor && best_kept < 0.95 {
        return (0.0, 0.0);
    }
    // Very long bodies are compared with a time limit; the diff is then approximate.
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(50);
    let ops = similar::capture_diff_slices_deadline(similar::Algorithm::Myers, a, b, Some(deadline));
    let mut same = 0usize;
    for op in ops {
        if let similar::DiffOp::Equal { len, .. } = op {
            same += len;
        }
    }
    ((2 * same) as f64 / ((a.len() + b.len()) as f64), same as f64 / a.len() as f64)
}

/// Does `needle` appear as a contiguous run inside `hay`?
pub fn contains_run(hay: &[String], needle: &[String]) -> bool {
    if needle.is_empty() || needle.len() > hay.len() {
        return false;
    }
    hay.windows(needle.len()).any(|w| w == needle)
}
