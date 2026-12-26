//! `.greenwash.toml` at the top of the repository: test files greenwash never checks.
//!
//! ```toml
//! # Paths (git-style globs, relative to the repo root) greenwash never checks.
//! ignore = ["vendor/**", "tests/fixtures/**"]
//! # Paths an agent may not edit (needs the early-block hook).
//! protect = ["tests/**"]
//! # Also fail on warnings: changed expected values, snapshots, timeouts, test data.
//! strict = true
//! ```
//!
//! The file is read from the base revision, never from the change being checked, so a change
//! cannot loosen its own check: new ignores apply once the file is in the base. Only a small
//! part of TOML is accepted (comments, the lists `ignore` and `protect`, and the boolean
//! `strict`); anything else is an error, so a typo never turns into a silent no-op.

use std::path::Path;

use anyhow::{Context, Result, anyhow, bail};

use crate::git::{Repo, affects_tests};
use crate::model::ChangeSet;

/// The file name, at the top of the repository (or of the `before` folder for `compare`).
pub const FILE: &str = ".greenwash.toml";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Config {
    /// Glob patterns, relative to the repository root.
    pub ignore: Vec<String>,
    /// Globs of files an agent may not edit.
    pub protect: Vec<String>,
    /// Fail on warnings about changed checks too.
    pub strict: bool,
}

impl Config {
    /// Parse the text of a `.greenwash.toml`. Errors name the line.
    pub fn parse(text: &str) -> Result<Config> {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let mut p = Parser { c: text.chars().collect(), i: 0, line: 1 };
        let mut ignore: Option<Vec<String>> = None;
        let mut protect: Option<Vec<String>> = None;
        let mut strict: Option<bool> = None;
        loop {
            p.skip_blank();
            let Some(ch) = p.peek() else { break };
            if ch == '[' {
                return p.err("tables are not supported; the keys are `ignore`, `protect` and `strict`, at the top level");
            }
            let key = p.key()?;
            if !matches!(key.as_str(), "ignore" | "protect" | "strict") {
                return p.err(format!("unknown key `{key}`; the keys are `ignore`, `protect` and `strict`"));
            }
            let set_twice = match key.as_str() {
                "ignore" => ignore.is_some(),
                "protect" => protect.is_some(),
                _ => strict.is_some(),
            };
            if set_twice {
                return p.err(format!("`{key}` is set twice"));
            }
            p.skip_spaces();
            if p.peek() != Some('=') {
                return p.err(format!("expected `=` after `{key}`"));
            }
            p.i += 1;
            p.skip_spaces();
            match key.as_str() {
                "ignore" => ignore = Some(p.list()?),
                "protect" => protect = Some(p.list()?),
                _ => strict = Some(p.boolean()?),
            }
            p.end_of_line()?;
        }
        Ok(Config { ignore: ignore.unwrap_or_default(), protect: protect.unwrap_or_default(), strict: strict.unwrap_or(false) })
    }

    /// True when `path` (relative to the repository root) matches one of the `ignore` patterns.
    pub fn is_ignored(&self, path: &str) -> bool {
        self.ignore.iter().any(|p| glob_match(p, path))
    }

    /// Drop the ignored test files from both sides of `cs`. Other files stay: they are never
    /// checked themselves and only explain a deleted test (deleted together with its source,
    /// or moved to a file the runner does not collect). A test moved into an ignored path
    /// therefore counts as deleted.
    pub fn apply(&self, cs: &mut ChangeSet) {
        if !self.ignore.is_empty() {
            cs.files.retain(|f| !(affects_tests(&f.path) && self.is_ignored(&f.path)));
            // Source files stay, to explain deletions, but are not read.
            for f in cs.files.iter_mut().filter(|f| self.is_ignored(&f.path)) {
                for bytes in [&mut f.before, &mut f.after].into_iter().flatten() {
                    bytes.clear();
                }
            }
        }
    }

    /// True when an agent may not edit `path`.
    pub fn is_protected(&self, path: &str) -> bool {
        self.protect.iter().any(|p| glob_match(p, path))
    }

    /// `apply` to every set.
    pub fn apply_all(&self, sets: &mut [ChangeSet]) {
        for cs in sets {
            self.apply(cs);
        }
    }
}

/// Parse the bytes of a config file.
fn parse_bytes(bytes: &[u8]) -> Result<Config> {
    let text = std::str::from_utf8(bytes).map_err(|_| anyhow!("not UTF-8 text"))?;
    Config::parse(text)
}

/// The config of the base revision `base` (a commit or tree id). No file there: no ignores.
pub fn load(repo: &Repo, base: &str) -> Result<Config> {
    let short = &base[..base.len().min(12)];
    let what = format!("{FILE} in the base revision {short}");
    let out = repo.git(&["ls-tree", "-z", base, "--", FILE]).with_context(|| format!("cannot look for {what}"))?;
    let Some(entry) = out.split(|b| *b == 0).find(|e| !e.is_empty()) else {
        return Ok(Config::default());
    };
    let tab = entry.iter().position(|b| *b == b'\t').with_context(|| format!("unexpected output from git ls-tree: {}", entry.escape_ascii()))?;
    let meta = String::from_utf8_lossy(&entry[..tab]);
    let fields: Vec<&str> = meta.split(' ').collect();
    let [mode, kind, id] = fields[..] else {
        bail!("unexpected output from git ls-tree: {meta}");
    };
    if kind != "blob" || mode == "120000" {
        bail!("{what} is not a regular file");
    }
    let bytes = repo.git(&["cat-file", "blob", id]).with_context(|| format!("cannot read {what}"))?;
    parse_bytes(&bytes).with_context(|| what)
}

/// The config in folder `dir` (the `before` folder of `compare`). No file there: no ignores.
pub fn load_dir(dir: &Path) -> Result<Config> {
    let path = dir.join(FILE);
    match std::fs::read(&path) {
        Ok(bytes) => parse_bytes(&bytes).with_context(|| path.display().to_string()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Config::default()),
        Err(e) => Err(e).with_context(|| format!("cannot read {}", path.display())),
    }
}

/// True when `path` (relative to the repository root, `/` between folders) matches the glob
/// `pattern`, which is anchored at the root. `*` matches any characters inside one folder or
/// file name, `?` one such character, and `**` as a whole segment any number of folders
/// (`**/x` is `x` in any folder). Other characters match themselves. A pattern that matches a
/// folder matches everything inside it; a pattern ending in `/` matches folders only.
pub fn glob_match(pattern: &str, path: &str) -> bool {
    let (pattern, dirs_only) = match pattern.strip_suffix('/') {
        Some(p) => (p, true),
        None => (pattern, false),
    };
    let pat: Vec<&str> = pattern.split('/').collect();
    let segs: Vec<&str> = path.split('/').collect();
    let last = if dirs_only { segs.len() - 1 } else { segs.len() };
    let reach = segments(&pat, &segs);
    (1..=last).any(|n| reach[n])
}

/// `reach[n]` is true when the whole pattern matches the first `n` segments of
/// `path`. One pass per pattern segment, so many `**` stay fast.
fn segments(pat: &[&str], path: &[&str]) -> Vec<bool> {
    let mut reach = vec![false; path.len() + 1];
    reach[0] = true;
    for p in pat {
        if *p == "**" {
            // Any number of folders: everything after a reached point is reached.
            let mut on = false;
            for r in reach.iter_mut() {
                on |= *r;
                *r = on;
            }
        } else {
            for k in (0..path.len()).rev() {
                reach[k + 1] = reach[k] && segment(p, path[k]);
            }
            reach[0] = false;
        }
    }
    reach
}

/// One path segment against one pattern segment with `*` and `?`.
fn segment(pat: &str, s: &str) -> bool {
    let p: Vec<char> = pat.chars().collect();
    let s: Vec<char> = s.chars().collect();
    let (mut pi, mut si) = (0, 0);
    // Where the last `*` was, and how much of `s` it has taken so far.
    let mut star: Option<(usize, usize)> = None;
    while si < s.len() {
        if p.get(pi) == Some(&'*') {
            star = Some((pi, si));
            pi += 1;
        } else if p.get(pi).is_some_and(|&c| c == '?' || c == s[si]) {
            pi += 1;
            si += 1;
        } else if let Some((sp, ss)) = star {
            pi = sp + 1;
            si = ss + 1;
            star = Some((sp, ss + 1));
        } else {
            return false;
        }
    }
    p[pi..].iter().all(|&c| c == '*')
}

/// Check and normalize one `ignore` entry.
fn pattern(raw: &str) -> std::result::Result<String, String> {
    if raw.contains('\\') {
        return Err(format!("`{raw}`: use `/` between folders, not `\\`"));
    }
    if raw.starts_with('!') {
        return Err(format!("`{raw}`: `!` patterns are not supported; list only the paths to leave out"));
    }
    let p = raw.strip_prefix("./").or_else(|| raw.strip_prefix('/')).unwrap_or(raw);
    if p.is_empty() {
        return Err(format!("`{raw}` is an empty pattern"));
    }
    Ok(p.to_string())
}

const NOT_A_LIST: &str = "`ignore` must be a list of strings, for example ignore = [\"vendor/**\"]";

struct Parser {
    c: Vec<char>,
    i: usize,
    line: usize,
}

impl Parser {
    fn peek(&self) -> Option<char> {
        self.c.get(self.i).copied()
    }

    fn next_is(&self, ch: char) -> bool {
        self.c.get(self.i + 1) == Some(&ch)
    }

    fn bump(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.i += 1;
        if ch == '\n' {
            self.line += 1;
        }
        Some(ch)
    }

    fn err<T>(&self, msg: impl std::fmt::Display) -> Result<T> {
        Err(anyhow!("line {}: {msg}", self.line))
    }

    fn skip_spaces(&mut self) {
        while matches!(self.peek(), Some(' ' | '\t')) {
            self.i += 1;
        }
    }

    fn skip_comment(&mut self) {
        if self.peek() == Some('#') {
            while !matches!(self.peek(), None | Some('\n')) {
                self.i += 1;
            }
        }
    }

    /// Spaces, comments and line breaks.
    fn skip_blank(&mut self) {
        loop {
            self.skip_spaces();
            self.skip_comment();
            match self.peek() {
                Some('\n') => {
                    self.bump();
                }
                Some('\r') if self.next_is('\n') => self.i += 1,
                _ => break,
            }
        }
    }

    /// The rest of the line must be blank or a comment.
    fn end_of_line(&mut self) -> Result<()> {
        self.skip_spaces();
        self.skip_comment();
        match self.peek() {
            None => Ok(()),
            Some('\n') => {
                self.bump();
                Ok(())
            }
            Some('\r') if self.next_is('\n') => {
                self.i += 1;
                self.bump();
                Ok(())
            }
            Some(ch) => self.err(format!("unexpected `{ch}` after the value")),
        }
    }

    /// A bare key (letters, digits, `_`, `-`, and `.` for a dotted key) or a quoted one.
    fn key(&mut self) -> Result<String> {
        if matches!(self.peek(), Some('"' | '\'')) {
            return self.string();
        }
        let start = self.i;
        while matches!(self.peek(), Some(c) if c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.')) {
            self.i += 1;
        }
        if self.i == start {
            let ch = self.peek().unwrap_or(' ');
            return self.err(format!("expected a key such as `ignore`, found `{ch}`"));
        }
        Ok(self.c[start..self.i].iter().collect())
    }

    /// `true` or `false`.
    fn boolean(&mut self) -> Result<bool> {
        let start = self.i;
        while matches!(self.peek(), Some(c) if c.is_ascii_alphanumeric()) {
            self.i += 1;
        }
        match self.c[start..self.i].iter().collect::<String>().as_str() {
            "true" => Ok(true),
            "false" => Ok(false),
            _ => self.err("expected `true` or `false`"),
        }
    }

    /// A list of strings, `[` already next. Line breaks, comments and a trailing comma are allowed.
    fn list(&mut self) -> Result<Vec<String>> {
        if self.peek() != Some('[') {
            return self.err(NOT_A_LIST);
        }
        self.i += 1;
        let mut out = Vec::new();
        loop {
            self.skip_blank();
            match self.peek() {
                Some(']') => {
                    self.i += 1;
                    return Ok(out);
                }
                Some('"' | '\'') => {
                    let line = self.line;
                    let s = self.string()?;
                    out.push(pattern(&s).map_err(|e| anyhow!("line {line}: {e}"))?);
                }
                None => return self.err("the list is not closed with `]`"),
                Some(_) => return self.err(NOT_A_LIST),
            }
            self.skip_blank();
            match self.peek() {
                Some(',') => self.i += 1,
                Some(']') => {
                    self.i += 1;
                    return Ok(out);
                }
                None => return self.err("the list is not closed with `]`"),
                Some(ch) => return self.err(format!("expected `,` or `]` in the list, found `{ch}`")),
            }
        }
    }

    /// A one-line basic ("...", with escapes) or literal ('...') string, the quote next.
    fn string(&mut self) -> Result<String> {
        let line = self.line;
        let Some(q) = self.bump() else { return self.err("expected a string") };
        if self.peek() == Some(q) && self.next_is(q) {
            return self.err("multi-line strings are not supported");
        }
        let mut s = String::new();
        loop {
            match self.bump() {
                None | Some('\n') => return Err(anyhow!("line {line}: the string is not closed")),
                Some(c) if c == q => return Ok(s),
                Some('\\') if q == '"' => s.push(self.escape()?),
                Some(c) => s.push(c),
            }
        }
    }

    fn escape(&mut self) -> Result<char> {
        let line = self.line;
        let ch = match self.bump() {
            Some('"') => '"',
            Some('\\') => '\\',
            Some('b') => '\u{8}',
            Some('t') => '\t',
            Some('n') => '\n',
            Some('f') => '\u{c}',
            Some('r') => '\r',
            Some(u @ ('u' | 'U')) => {
                let n = if u == 'u' { 4 } else { 8 };
                let hex: String = (0..n).filter_map(|_| self.bump()).collect();
                let hex_ok = hex.len() == n && hex.chars().all(|c| c.is_ascii_hexdigit());
                let code = hex_ok.then(|| u32::from_str_radix(&hex, 16).ok()).flatten();
                match code.and_then(char::from_u32) {
                    Some(c) => c,
                    None => return Err(anyhow!("line {line}: bad escape `\\{u}{hex}`")),
                }
            }
            Some(c) => return Err(anyhow!("line {line}: unknown escape `\\{c}`")),
            None => return Err(anyhow!("line {line}: the string is not closed")),
        };
        Ok(ch)
    }
}
