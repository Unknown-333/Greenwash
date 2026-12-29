//! File classification, parsing and token normalization.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use tree_sitter::{Node, Parser, Tree};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Lang {
    Js,
    Ts,
    Tsx,
    Py,
    Java,
    Go,
    Rust,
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
            Lang::Java => tree_sitter_java::LANGUAGE.into(),
            Lang::Go => tree_sitter_go::LANGUAGE.into(),
            Lang::Rust => tree_sitter_rust::LANGUAGE.into(),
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
        "java" => Some(Lang::Java),
        "go" => Some(Lang::Go),
        "rs" => Some(Lang::Rust),
        _ => None,
    }
}

/// True when Jest, Vitest, pytest or unittest would collect tests from this path by default.
pub fn is_test_file(path: &str) -> bool {
    let Some(lang) = lang_of(path) else {
        return false;
    };
    if lang == Lang::Rust {
        return crate::extract_rust::is_test_file(path);
    }
    let name = file_name(path);
    if lang == Lang::Java {
        return crate::extract_java::is_test_file(path);
    }
    if lang == Lang::Go {
        return crate::extract_go::is_go_test_file(path);
    }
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
    // Mocha's default spec `./test/*.{js,cjs,mjs}`: a plain script directly in a
    // `test` folder (of the repository or of a package). Not its subfolders:
    // Mocha needs `--recursive` for those, and they hold fixtures and helpers.
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    if matches!(ext.as_str(), "js" | "cjs" | "mjs") && dirs.last() == Some(&"test") {
        return true;
    }
    dirs.contains(&"__tests__")
}

/// The base name a test file is named after: `cart.test.ts` and `test_cart.py` give `cart`.
pub fn tested_stem(path: &str) -> Option<String> {
    let name = file_name(path);
    let lang = lang_of(name)?;
    if lang == Lang::Java {
        return crate::extract_java::tested_stem(name);
    }
    if lang == Lang::Go {
        return name.strip_suffix("_test.go").map(str::to_string);
    }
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

#[derive(Clone)]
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
///
/// A JS or TS file that still fails is retried once more with the syntax the
/// grammars cannot read blanked out (see [`mask_unsupported`]). The masked text
/// has the same bytes and lines as the original, so callers read every name and
/// assertion from the original text with the retry's tree. Only blanked syntax
/// is forgiven: a real syntax error anywhere else still sets `error_line`, which
/// then points at that error rather than at the blanked syntax.
pub fn parse(lang: Lang, text: &str) -> Option<Parsed> {
    let found = CACHE.with_borrow(|c| c.trees.get(text).and_then(|t| t.iter().find(|p| p.0 == lang)).map(|p| p.1.clone()));
    if let Some(parsed) = found {
        return Some(parsed);
    }
    let parsed = parse_fresh(lang, text)?;
    PARSES.set(PARSES.get() + 1);
    if text.len() <= CACHE_BYTES {
        CACHE.with_borrow_mut(|c| {
            if c.bytes + text.len() > CACHE_BYTES {
                *c = Cache::default();
            }
            c.bytes += text.len();
            c.trees.entry(text.to_string()).or_default().push((lang, parsed.clone()));
        });
    }
    Some(parsed)
}

/// Source kept parsed per thread. A tree takes some 25 times the bytes of its text.
const CACHE_BYTES: usize = 8 << 20;

#[derive(Default)]
struct Cache {
    /// By text: the trees of each language it was parsed as.
    trees: HashMap<String, Vec<(Lang, Parsed)>>,
    bytes: usize,
}

thread_local! {
    static CACHE: RefCell<Cache> = RefCell::default();
    static PARSES: Cell<usize> = const { Cell::new(0) };
}

/// Drop the parsed trees of this thread, between two changes.
pub fn forget_parses() {
    CACHE.with_borrow_mut(|c| *c = Cache::default());
}

/// How many texts this thread has parsed. Tests use it to see that rules share trees.
pub fn parses() -> usize {
    PARSES.get()
}

fn parse_fresh(lang: Lang, text: &str) -> Option<Parsed> {
    // tree-sitter-python's scanner writes past its 1,024-byte state buffer on a very
    // deep indent stack, which aborts the process. Never hand it such a file.
    if lang.is_py() && too_many_indents(text) {
        return None;
    }
    let first = parse_with(lang, text)?;
    // The retries below fix JavaScript and TypeScript syntax only.
    if first.error_line.is_none() || !matches!(lang, Lang::Js | Lang::Ts | Lang::Tsx) {
        return Some(first);
    }
    if lang == Lang::Js
        && let Some(second) = parse_with(Lang::Tsx, text)
        && second.error_line.is_none()
    {
        return Some(second);
    }
    if let Some(masked) = mask_unsupported(lang, text)
        && let Some(third) = parse_with(lang, &masked)
    {
        return Some(third);
    }
    Some(first)
}

/// Python allows 100 indent levels. The scanner's state holds at most 383, so
/// 300 distinct indent widths is past any real file and still below the limit.
pub const MAX_INDENT_WIDTHS: usize = 300;

/// Do lines of `text` start at more than `MAX_INDENT_WIDTHS` different widths?
/// The indent stack is strictly increasing, so it cannot get deeper than the number
/// of distinct widths. Widths are counted as the scanner counts them: a tab is 8, a
/// form feed or carriage return resets, a backslash-newline carries on.
pub fn too_many_indents(text: &str) -> bool {
    let mut widths = std::collections::HashSet::new();
    let mut bytes = text.bytes().peekable();
    let (mut width, mut at_start) = (0u32, true);
    while let Some(b) = bytes.next() {
        if !at_start {
            if b == b'\n' {
                (width, at_start) = (0, true);
            }
            continue;
        }
        match b {
            b' ' => width = width.saturating_add(1),
            b'\t' => width = width.saturating_add(8),
            b'\n' | b'\r' | b'\x0c' => width = 0,
            b'\\' if matches!(bytes.peek(), Some(b'\n' | b'\r')) => {
                if bytes.next() == Some(b'\r') {
                    bytes.next_if_eq(&b'\n');
                }
            }
            // A comment never opens a block.
            b'#' => at_start = false,
            _ => {
                widths.insert(width);
                if widths.len() > MAX_INDENT_WIDTHS {
                    return true;
                }
                at_start = false;
            }
        }
    }
    false
}

/// `text` with syntax that tree-sitter-javascript 0.25 and tree-sitter-typescript
/// 0.23 cannot read replaced by spaces of the same length (newlines are kept, so
/// byte offsets and line numbers do not move). `None` when nothing was found.
///
/// - TS type arguments of a call or a tagged template, such as
///   `jest.fn<typeof import('fs').statSync>(` or `` test.each<{a: number}>`...` ``,
///   and a type argument list that starts with a generic function type, such as
///   `Mock<<T>(x: T) => T>`. Each list is blanked only when it is balanced and
///   reads as valid type arguments on its own. Type arguments never change what
///   a test checks: they are dropped from tokens anyway.
/// - The `source` of a source-phase import, `import source x from '...'`, and
///   the `.source` of `import.source(...)`, which leave a normal import.
pub fn mask_unsupported(lang: Lang, text: &str) -> Option<String> {
    let ts = matches!(lang, Lang::Ts | Lang::Tsx);
    let spans = Scanner { b: text.as_bytes(), ts, checker: None }.spans();
    if spans.is_empty() {
        return None;
    }
    let mut bytes = text.as_bytes().to_vec();
    for (start, end) in spans {
        for b in &mut bytes[start..end] {
            if *b != b'\n' {
                *b = b' ';
            }
        }
    }
    String::from_utf8(bytes).ok()
}

fn is_ident_byte(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_' || c == b'$' || c >= 0x80
}

enum Ctx {
    /// Code, with the depth of `{` opened since it began.
    Code(usize),
    Template,
}

struct Scanner<'a> {
    b: &'a [u8],
    ts: bool,
    /// TS parser used to check that a type argument list reads on its own.
    checker: Option<Parser>,
}

impl Scanner<'_> {
    /// Byte ranges to blank. Strings, comments, regex literals and template text
    /// are skipped; code inside `${...}` is scanned.
    fn spans(&mut self) -> Vec<(usize, usize)> {
        let b = self.b;
        let mut out = Vec::new();
        let mut stack = vec![Ctx::Code(0)];
        // Last non-space byte of code, to tell a regex literal from a division.
        let mut prev = b'\n';
        let mut i = 0;
        while i < b.len() {
            let c = b[i];
            let next = b.get(i + 1).copied();
            let Some(ctx) = stack.last_mut() else { break };
            let Ctx::Code(depth) = ctx else {
                match c {
                    b'\\' => i += 2,
                    b'`' => {
                        stack.pop();
                        prev = b'`';
                        i += 1;
                    }
                    b'$' if next == Some(b'{') => {
                        stack.push(Ctx::Code(0));
                        prev = b'{';
                        i += 2;
                    }
                    _ => i += 1,
                }
                continue;
            };
            match c {
                b'/' if next == Some(b'/') => {
                    i = skip_line_comment(b, i);
                    continue;
                }
                b'/' if next == Some(b'*') => {
                    i = skip_block_comment(b, i);
                    continue;
                }
                b'/' if b"(,=:[!&|?{};+-*%<>~^\n".contains(&prev) => {
                    i = skip_regex(b, i);
                    prev = b'/';
                    continue;
                }
                b'\'' | b'"' => {
                    i = skip_string(b, i);
                    prev = c;
                    continue;
                }
                b'`' => stack.push(Ctx::Template),
                b'{' => *depth += 1,
                b'}' => {
                    if *depth == 0 {
                        if stack.len() > 1 {
                            stack.pop();
                        }
                    } else {
                        *depth -= 1;
                    }
                }
                b'<' if self.ts => {
                    if let Some(end) = self.type_args_at(i) {
                        out.push((i, end));
                        prev = b'>';
                        i = end;
                        continue;
                    }
                }
                _ if is_ident_byte(c) => {
                    let start = i;
                    let end = word_end(b, i);
                    if &b[start..end] == b"import" && (start == 0 || b[start - 1] != b'.')
                        && let Some(span) = source_phase(b, end)
                    {
                        out.push(span);
                    }
                    prev = b[end - 1];
                    i = end;
                    continue;
                }
                _ => {}
            }
            if !c.is_ascii_whitespace() || c == b'\n' {
                prev = c;
            }
            i += 1;
        }
        out
    }

    /// End of a type argument list that starts at the `<` at `i`, when it is one
    /// this grammar misreads: right after a name, balanced, followed by `(` or a
    /// template (or starting with `<`), and valid as type arguments on its own.
    fn type_args_at(&mut self, i: usize) -> Option<usize> {
        let b = self.b;
        if i == 0 || !is_ident_byte(b[i - 1]) {
            return None;
        }
        let mut s = i;
        while s > 0 && is_ident_byte(b[s - 1]) {
            s -= 1;
        }
        if b[s].is_ascii_digit() || b.get(i + 1) == Some(&b'=') {
            return None;
        }
        let end = balanced_angle(b, i)?;
        let after = b.get(end).copied();
        if !(after == Some(b'(') || after == Some(b'`') || b.get(i + 1) == Some(&b'<')) {
            return None;
        }
        let inner = std::str::from_utf8(&b[i + 1..end - 1]).ok()?;
        self.valid_type_args(inner).then_some(end)
    }

    fn valid_type_args(&mut self, inner: &str) -> bool {
        if self.checker.is_none() {
            let mut p = Parser::new();
            if p.set_language(&Lang::Ts.grammar()).is_err() {
                return false;
            }
            self.checker = Some(p);
        }
        let Some(p) = self.checker.as_mut() else { return false };
        let probe = format!("type __greenwash = __greenwash<{inner}>;\n");
        p.parse(&probe, None).is_some_and(|t| !t.root_node().has_error() && t.root_node().named_child_count() == 1)
    }
}

/// End (exclusive) of the `<...>` that opens at `i`, or `None` when it does not
/// close as a type would: unbalanced brackets, a `;` outside braces, a template,
/// or more than 8 KiB.
fn balanced_angle(b: &[u8], i: usize) -> Option<usize> {
    let mut angle = 0usize;
    let mut brackets: Vec<u8> = Vec::new();
    let mut j = i;
    while j < b.len() && j - i < 8192 {
        let c = b[j];
        match c {
            b'\'' | b'"' => {
                j = skip_string(b, j);
                continue;
            }
            b'/' if b.get(j + 1) == Some(&b'/') => {
                j = skip_line_comment(b, j);
                continue;
            }
            b'/' if b.get(j + 1) == Some(&b'*') => {
                j = skip_block_comment(b, j);
                continue;
            }
            b'`' => return None,
            b'=' if b.get(j + 1) == Some(&b'>') => {
                j += 2;
                continue;
            }
            b'(' => brackets.push(b')'),
            b'[' => brackets.push(b']'),
            b'{' => brackets.push(b'}'),
            b')' | b']' | b'}' => {
                if brackets.pop() != Some(c) {
                    return None;
                }
            }
            b';' if brackets.is_empty() => return None,
            b'<' => angle += 1,
            b'>' => {
                angle -= 1;
                if angle == 0 {
                    return brackets.is_empty().then_some(j + 1);
                }
            }
            _ => {}
        }
        j += 1;
    }
    None
}

/// The span to blank in `import source x from '...'` or `import.source(...)`,
/// given the end of the `import` keyword.
fn source_phase(b: &[u8], kw_end: usize) -> Option<(usize, usize)> {
    if b[kw_end..].starts_with(b".source") {
        let end = kw_end + ".source".len();
        let rest = skip_spaces(b, end);
        return (b.get(end).is_none_or(|c| !is_ident_byte(*c)) && b.get(rest) == Some(&b'(')).then_some((kw_end, end));
    }
    let s = skip_spaces(b, kw_end);
    if s == kw_end || !b[s..].starts_with(b"source") {
        return None;
    }
    let s_end = s + "source".len();
    let n = skip_spaces(b, s_end);
    if n == s_end || n >= b.len() || !is_ident_byte(b[n]) || b[n].is_ascii_digit() {
        return None;
    }
    let n_end = word_end(b, n);
    let f = skip_spaces(b, n_end);
    if f == n_end || !b[f..].starts_with(b"from") || b.get(f + 4).is_some_and(|c| is_ident_byte(*c)) {
        return None;
    }
    Some((s, s_end))
}

fn word_end(b: &[u8], mut i: usize) -> usize {
    while i < b.len() && is_ident_byte(b[i]) {
        i += 1;
    }
    i
}

fn skip_spaces(b: &[u8], mut i: usize) -> usize {
    while i < b.len() && b[i].is_ascii_whitespace() {
        i += 1;
    }
    i
}

/// End of the string literal that opens at `i` (stops at an unescaped newline).
fn skip_string(b: &[u8], i: usize) -> usize {
    let q = b[i];
    let mut j = i + 1;
    while j < b.len() {
        match b[j] {
            b'\\' => j += 2,
            b'\n' => return j,
            c if c == q => return j + 1,
            _ => j += 1,
        }
    }
    b.len()
}

fn skip_line_comment(b: &[u8], i: usize) -> usize {
    b[i..].iter().position(|c| *c == b'\n').map_or(b.len(), |p| i + p)
}

fn skip_block_comment(b: &[u8], i: usize) -> usize {
    b[i + 2..].windows(2).position(|w| w == b"*/").map_or(b.len(), |p| i + 2 + p + 2)
}

/// End of the regex literal that opens at `i`; just past the `/` when the line
/// ends first (it was a division after all).
fn skip_regex(b: &[u8], i: usize) -> usize {
    let mut j = i + 1;
    let mut class = false;
    while j < b.len() {
        match b[j] {
            b'\\' => j += 2,
            b'\n' => return i + 1,
            b'[' => {
                class = true;
                j += 1;
            }
            b']' => {
                class = false;
                j += 1;
            }
            b'/' if !class => return j + 1,
            _ => j += 1,
        }
    }
    i + 1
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
    // Words joined by one space. Reading stops at the 161st character: only 157 are shown,
    // and a snippet per level of a deep tree must not cost the size of the tree each time.
    let mut out = String::new();
    let mut count = 0usize;
    let mut gap = false;
    for c in s.chars() {
        if c.is_whitespace() {
            gap = true;
            continue;
        }
        if gap && count > 0 {
            out.push(' ');
            count += 1;
        }
        gap = false;
        out.push(c);
        count += 1;
        if count > 160 {
            let cut: String = out.chars().take(157).collect();
            return format!("{cut}...");
        }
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
