//! Retries added to tests, raised time limits, and test set-up that drops or skips tests.
//!
//! Only what the change adds to tests that already ran is reported: a new test or a new
//! test file may come with its own settings. A changed file is first read as plain text
//! and parsed only when a line that can hold such a setting changed.

use std::collections::{HashMap, HashSet};

use tree_sitter::Node;

use crate::lang::{self, Lang, decode, file_name, first_line, is_test_file, lang_of, named_children, snippet, text};
use crate::model::{ChangeSet, FileChange, Item, Report, Rule};
use crate::settings::not_tests;

const TEST_BASES: &[&str] = &["test", "it", "xit", "xtest", "fit", "ftest", "specify", "xspecify"];
const GROUP_BASES: &[&str] = &["describe", "suite", "context", "xdescribe", "fdescribe", "xcontext", "xsuite"];
/// Words on a line that can set a retry or a time limit, or start a loop that reruns
/// checks until they pass, matched without case.
const JS_WORDS: &[&str] = &["retr", "timeout", "catch", "break", "while"];
const PY_WORDS: &[&str] = &["flaky", "rerun", "retries", "retry", "timeout", "max_runs", "AssertionError", "Exception", "except:", "break", "while"];
const CONFTEST_WORDS: &[&str] = &[
    "collect_ignore", "skip", "xfail", "outcome", "exitstatus", "items", "flaky", "exit", "pytest_ignore_collect", "pytest_pyfunc_call", "runtest_call",
    "force_result", "retry", "AssertionError", "Exception", "except:", "break", "while",
];
/// Joins the names of the groups and the test a setting applies to.
const SEP: char = '\u{1f}';
/// A JavaScript timer this long (about 24.8 days, the largest delay) never ends a test.
const NO_LIMIT_MS: f64 = 2_147_483_647.0;
/// Jest's and Vitest's default time limit for one test, in milliseconds.
const JEST_DEFAULT: f64 = 5_000.0;
const MOCHA_DEFAULT: f64 = 2_000.0;
const PLAYWRIGHT_DEFAULT: f64 = 30_000.0;

/// Does `hay` contain the ASCII word `needle`, ignoring case?
fn has_word(hay: &str, needle: &str) -> bool {
    hay.len() >= needle.len() && hay.as_bytes().windows(needle.len()).any(|w| w.eq_ignore_ascii_case(needle.as_bytes()))
}

/// A line that ends with a number argument, `}, 30000);` or a lone `30_000,` (the time
/// limit of a test written after its function), or that sets a constant to a number.
fn ends_with_number(line: &str) -> bool {
    let l = line.trim_end_matches([',', ';', ')', ' ', '\t']);
    let token = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '.';
    let before = l.trim_end_matches(token);
    let last = l.strip_prefix(before).unwrap_or_default();
    let before = before.trim_end();
    last.starts_with(|c: char| c.is_ascii_digit()) && (before.is_empty() || before.ends_with([',', '*', '=']))
}

/// The lines of `src` that can hold a setting this check reads.
fn signals<'a>(src: &'a str, words: &[&str], numbers: bool) -> Vec<&'a str> {
    src.lines().map(str::trim).filter(|l| words.iter().any(|w| has_word(l, w)) || (numbers && ends_with_number(l))).collect()
}

fn nospace(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect()
}

fn args_of(call: Node) -> Vec<Node> {
    call.child_by_field_name("arguments").map(named_children).unwrap_or_default().into_iter().filter(|a| a.kind() != "comment").collect()
}

/// Display form of a number of milliseconds or seconds.
pub(crate) fn amount(v: f64, unit: &str) -> String {
    if v.is_infinite() {
        "no limit".to_string()
    } else if v.fract() == 0.0 && v.abs() < 1e15 {
        format!("{} {unit}", v as i64)
    } else {
        format!("{v} {unit}")
    }
}

pub(crate) fn times(n: f64) -> String {
    let n = if n.is_infinite() { "unlimited".to_string() } else { amount(n, "").trim_end().to_string() };
    if n == "1" { "1 time".to_string() } else { format!("{n} times") }
}

// ---------------------------------------------------------------- numbers

fn parse_number(t: &str) -> Option<f64> {
    let t = t.replace('_', "");
    let t = t.trim_end_matches('n');
    let lower = t.to_ascii_lowercase();
    for (prefix, radix) in [("0x", 16), ("0o", 8), ("0b", 2)] {
        if let Some(digits) = lower.strip_prefix(prefix) {
            return u64::from_str_radix(digits, radix).ok().map(|v| v as f64);
        }
    }
    t.parse().ok().filter(|v: &f64| v.is_finite())
}

/// The value of a JavaScript expression made of numbers: `30_000`, `60 * 1000`, a
/// constant of the file, or `process.env.CI ? 3 : 0` (the larger side, the one CI uses).
pub(crate) fn js_number(n: Node, src: &str, consts: &HashMap<String, f64>) -> Option<f64> {
    js_value(n, src, consts, 0)
}

fn js_value(n: Node, src: &str, consts: &HashMap<String, f64>, depth: usize) -> Option<f64> {
    if depth > 24 {
        return None;
    }
    let sub = |field: &str| n.child_by_field_name(field).and_then(|c| js_value(c, src, consts, depth + 1));
    let op = || n.child_by_field_name("operator").map(|o| text(o, src)).unwrap_or_default();
    match n.kind() {
        "number" => parse_number(text(n, src)),
        "parenthesized_expression" | "as_expression" | "satisfies_expression" | "non_null_expression" => {
            named_children(n).into_iter().find(|c| c.kind() != "comment").and_then(|c| js_value(c, src, consts, depth + 1))
        }
        "unary_expression" => match op() {
            "-" => sub("argument").map(|v| -v),
            "+" => sub("argument"),
            _ => None,
        },
        "binary_expression" => {
            let (l, r) = (sub("left")?, sub("right")?);
            match op() {
                "*" => Some(l * r),
                "+" => Some(l + r),
                "-" => Some(l - r),
                "/" if r != 0.0 => Some(l / r),
                "**" => Some(l.powf(r)),
                _ => None,
            }
        }
        "ternary_expression" => match (sub("consequence"), sub("alternative")) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (a, b) => a.or(b),
        },
        "identifier" if text(n, src) == "Infinity" => Some(f64::INFINITY),
        "identifier" => consts.get(text(n, src)).copied(),
        "member_expression" => {
            matches!(nospace(text(n, src)).as_str(), "Number.MAX_SAFE_INTEGER" | "Number.MAX_VALUE" | "Number.POSITIVE_INFINITY").then_some(f64::INFINITY)
        }
        _ => None,
    }
}

/// A Mocha duration: `2000`, `'2s'`, `'1.5m'`, `'500ms'`, in milliseconds.
pub(crate) fn duration_ms(s: &str) -> Option<f64> {
    let s = s.trim().trim_matches(['"', '\'', '`']).trim();
    let unit = s.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.' || c == '_');
    let value = parse_number(s.strip_suffix(unit).unwrap_or_default())?;
    let scale = match unit.trim() {
        "" | "ms" => 1.0,
        "s" => 1_000.0,
        "m" => 60_000.0,
        "h" => 3_600_000.0,
        _ => return None,
    };
    Some(value * scale)
}

/// A time limit of `v` milliseconds where `0` means none, with timers that never fire as none.
fn ms_limit(v: f64, zero_is_none: bool) -> f64 {
    if (v <= 0.0 && zero_is_none) || v >= NO_LIMIT_MS { f64::INFINITY } else { v }
}

fn py_number(n: Node, src: &str, consts: &HashMap<String, f64>, depth: usize) -> Option<f64> {
    if depth > 24 {
        return None;
    }
    let sub = |field: &str| n.child_by_field_name(field).and_then(|c| py_number(c, src, consts, depth + 1));
    let op = || n.child_by_field_name("operator").map(|o| text(o, src)).unwrap_or_default();
    match n.kind() {
        "integer" | "float" => parse_number(text(n, src)),
        "parenthesized_expression" => named_children(n).into_iter().find(|c| c.kind() != "comment").and_then(|c| py_number(c, src, consts, depth + 1)),
        "unary_operator" => match op() {
            "-" => sub("argument").map(|v| -v),
            "+" => sub("argument"),
            _ => None,
        },
        "binary_operator" => {
            let (l, r) = (sub("left")?, sub("right")?);
            match op() {
                "*" => Some(l * r),
                "+" => Some(l + r),
                "-" => Some(l - r),
                "/" if r != 0.0 => Some(l / r),
                "**" => Some(l.powf(r)),
                _ => None,
            }
        }
        "identifier" => consts.get(text(n, src)).copied(),
        "attribute" | "call" => matches!(nospace(text(n, src)).as_str(), "math.inf" | "float('inf')" | "float(\"inf\")").then_some(f64::INFINITY),
        _ => None,
    }
}

// ---------------------------------------------------------------- retries and time limits in test files

/// A retry count or time limit set at one scope of a test file.
struct Setting {
    /// The names of the groups and the test it applies to, joined by `SEP`; empty for the file.
    scope: String,
    value: f64,
    /// The time limit that applies when this setting is not there; `None` when unknown.
    default: Option<f64>,
    line: usize,
    text: String,
    /// The first and last line of a loop or call that reruns checks: a check reported as
    /// swallowed in them is the same change, already a finding.
    lines: Option<(usize, usize)>,
}

fn lines_of(n: Node) -> (usize, usize) {
    (lang::line(n), n.end_position().row + 1)
}

#[derive(Default)]
struct Limits {
    retries: Vec<Setting>,
    timeouts: Vec<Setting>,
    /// Every test and group of the file.
    scopes: HashSet<String>,
}

fn is_test_base(base: &str) -> bool {
    TEST_BASES.contains(&base) || GROUP_BASES.contains(&base)
}

/// The leftmost name of a callee, the property names after it, and the nearest call inside
/// it: `test.info().setTimeout` gives `test`, `[info, setTimeout]` and `test.info()`.
fn callee<'t>(mut f: Node<'t>, src: &'t str) -> (&'t str, Vec<&'t str>, Option<Node<'t>>) {
    let mut props = Vec::new();
    let mut inner = None;
    for _ in 0..64 {
        let next = match f.kind() {
            "member_expression" => {
                props.extend(f.child_by_field_name("property").map(|p| text(p, src)));
                f.child_by_field_name("object")
            }
            "call_expression" => {
                inner.get_or_insert(f);
                f.child_by_field_name("function")
            }
            "identifier" | "this" => {
                props.reverse();
                return (text(f, src), props, inner);
            }
            _ => None,
        };
        let Some(next) = next else { break };
        f = next;
    }
    props.reverse();
    ("", props, inner)
}

/// The name a test or group call gives: its first argument.
fn test_name(call: Node, src: &str) -> Option<String> {
    let first = *args_of(call).first()?;
    match first.kind() {
        "string" | "template_string" => {
            let t = text(first, src);
            Some(t.get(1..t.len().saturating_sub(1)).unwrap_or_default().to_string())
        }
        "identifier" | "member_expression" | "binary_expression" | "call_expression" => Some(text(first, src).to_string()),
        _ => None,
    }
}

/// The file imports or calls a runner whose tests take no options object: Jest,
/// Mocha, Jasmine, AVA, tap, or Playwright (its details object holds tags, not retries).
fn other_runner(src: &str) -> bool {
    const OTHERS: &[&str] = &["@jest/globals", "jest.", "'mocha'", "\"mocha\"", "@playwright/test", "jasmine", "'ava'", "\"ava\"", "'tap'", "\"tap\""];
    OTHERS.iter().any(|r| src.contains(r))
}

struct JsWalk<'a, 't> {
    src: &'a str,
    consts: &'a HashMap<String, f64>,
    /// Object literals the file binds to a name at its top level: `const opts = { retry: 3 }`.
    objects: &'a HashMap<String, Node<'t>>,
    /// Vitest reads a limit of 0 as none; Jest uses its default instead.
    vitest: bool,
    /// The file imports a runner that takes an options object (Vitest, Bun, node:test).
    options: bool,
    /// The file imports no other runner: with Vitest's `globals` or a `test.extend` fixture
    /// it imports nothing from Vitest. Jest and Mocha throw on an options object, so a test
    /// call of three arguments with one is read too.
    maybe_options: bool,
    /// Each scope's name, and whether it is a test rather than a group.
    names: Vec<(String, bool)>,
    out: Limits,
}

impl<'t> JsWalk<'_, 't> {
    fn scope(&mut self, parent: usize, name: &str, test: bool) -> usize {
        let up = self.names.get(parent).map(|(n, _)| n.as_str()).unwrap_or_default();
        let s = if up.is_empty() { name.to_string() } else { format!("{up}{SEP}{name}") };
        self.out.scopes.insert(s.clone());
        self.names.push((s, test));
        self.names.len() - 1
    }

    fn add(&mut self, retry: bool, scope: usize, value: f64, default: Option<f64>, at: Node) {
        let scope = self.names.get(scope).map(|(n, _)| n.clone()).unwrap_or_default();
        let s = Setting { scope, value, default, line: lang::line(at), text: snippet(at, self.src), lines: None };
        if retry { self.out.retries.push(s) } else { self.out.timeouts.push(s) }
    }

    /// A loop or a retry helper at `scope` that reruns the checks in `at` until they pass.
    fn rerun(&mut self, scope: usize, value: f64, at: Node) {
        let scope = self.names.get(scope).map(|(n, _)| n.clone()).unwrap_or_default();
        self.out.retries.push(Setting { scope, value, default: None, line: lang::line(at), text: first_line(at, self.src), lines: Some(lines_of(at)) });
    }

    /// `{ retry: 3, timeout: 10_000 }` and the like, set at `scope`.
    fn options(&mut self, object: Node, scope: usize, keys: &[(&str, bool)], default: f64, zero_is_none: bool) {
        for pair in named_children(object).into_iter().filter(|p| p.kind() == "pair") {
            let (Some(k), Some(v)) = (pair.child_by_field_name("key"), pair.child_by_field_name("value")) else { continue };
            let key = text(k, self.src).trim_matches(['"', '\'', '`']);
            let Some(&(_, retry)) = keys.iter().find(|(name, _)| *name == key) else { continue };
            let Some(n) = js_number(v, self.src, self.consts) else { continue };
            if retry {
                self.add(true, scope, n, None, pair);
            } else {
                self.add(false, scope, ms_limit(n, zero_is_none), Some(default), pair);
            }
        }
    }

    /// Read one call. Returns the scope its arguments are in when it is a test or group.
    fn call(&mut self, n: Node<'t>, scope: usize) -> Option<usize> {
        let (src, consts) = (self.src, self.consts);
        let func = n.child_by_field_name("function")?;
        let args = args_of(n);
        let (base, props, inner) = callee(func, src);
        let last = props.last().copied().unwrap_or_default();
        let direct = func.kind() == "member_expression";
        let number = |i: usize| -> Option<f64> {
            let a = *args.get(i)?;
            if matches!(a.kind(), "string" | "template_string") { duration_ms(text(a, src)) } else { js_number(a, src, consts) }
        };
        if direct && matches!(last, "retries" | "timeout") {
            // Mocha: `this.retries(2)` in a group, or `it(..).timeout(5000)`. In a test's
            // own body it is left alone, as Mocha test settings next to its checks.
            let in_test = self.names.get(scope).is_some_and(|(_, t)| *t);
            let at = match inner {
                None if base == "this" && props.len() == 1 && !in_test => scope,
                Some(call) if is_test_base(base) => {
                    let name = test_name(call, src)?;
                    self.scope(scope, &name, TEST_BASES.contains(&base))
                }
                _ => return None,
            };
            let v = number(0)?;
            if last == "retries" {
                self.add(true, at, v, None, n);
            } else {
                self.add(false, at, ms_limit(v, true), Some(MOCHA_DEFAULT), n);
            }
            return None;
        }
        if direct && base == "jest" && props.len() == 1 && matches!(last, "retryTimes" | "setTimeout") {
            let v = number(0)?;
            if last == "retryTimes" {
                self.add(true, scope, v, None, n);
            } else {
                // Jest reads 0 as its default.
                let v = if v <= 0.0 { JEST_DEFAULT } else { ms_limit(v, false) };
                self.add(false, scope, v, Some(JEST_DEFAULT), n);
            }
            return None;
        }
        if direct && base == "vi" && last == "setConfig" {
            if let Some(o) = args.first().filter(|a| a.kind() == "object") {
                self.options(*o, scope, &[("testTimeout", false)], JEST_DEFAULT, true);
            }
            return None;
        }
        // Playwright: `test.setTimeout(n)`, `testInfo.setTimeout(n)`, `test.describe.configure({ retries })`.
        if direct && last == "setTimeout" && (base == "test" || base == "testInfo" || base == "info") {
            let v = number(0)?;
            self.add(false, scope, ms_limit(v, true), Some(PLAYWRIGHT_DEFAULT), n);
            return None;
        }
        if direct && base == "test" && props == ["describe", "configure"] {
            if let Some(o) = args.first().filter(|a| a.kind() == "object") {
                self.options(*o, scope, &[("retries", true), ("timeout", false)], PLAYWRIGHT_DEFAULT, true);
            }
            return None;
        }
        if !is_test_base(base) {
            // `await retry(async () => { expect(..) }, { retries: 3 })`, async-retry, p-retry or
            // a helper of the tests: only when the function it reruns holds the checks.
            let name = if props.is_empty() { base } else { last };
            if (has_word(name, "retry") || has_word(name, "retries")) && args.iter().any(|a| matches!(a.kind(), "arrow_function" | "function_expression" | "function") && js_checks(*a, src)) {
                let count = args.iter().find_map(|a| js_number(*a, src, consts)).or_else(|| {
                    let pairs = args.iter().filter(|a| a.kind() == "object").flat_map(|o| named_children(*o));
                    pairs.filter(|p| p.kind() == "pair").find_map(|p| {
                        let key = text(p.child_by_field_name("key")?, src).trim_matches(['"', '\'', '`']);
                        RETRY_KEYS.contains(&key).then(|| js_number(p.child_by_field_name("value")?, src, consts)).flatten()
                    })
                });
                // async-retry and p-retry retry 10 times by default.
                let library = src.contains("async-retry") || src.contains("p-retry");
                self.rerun(scope, count.unwrap_or(if library { 10.0 } else { f64::INFINITY }), n);
            }
            return None;
        }
        let name = test_name(n, src)?;
        let test = TEST_BASES.contains(&base) && !props.contains(&"describe");
        let at = self.scope(scope, &name, test);
        if self.options || (self.maybe_options && args.len() >= 3) {
            let objects = self.objects;
            // An object written in the call, or one bound to a name: `it('adds', opts, fn)`.
            let object = |a: &Node<'t>| match a.kind() {
                "object" => Some(*a),
                "identifier" => objects.get(text(*a, src)).copied(),
                _ => None,
            };
            for o in args.iter().skip(1).filter_map(object) {
                self.options(o, at, &[("retry", true), ("retries", true), ("timeout", false)], JEST_DEFAULT, true);
            }
        }
        // `it(name, fn, 10_000)`.
        if args.len() >= 3
            && let Some(v) = js_number(args[2], src, consts)
        {
            let v = if v <= 0.0 && !self.vitest { JEST_DEFAULT } else { ms_limit(v, true) };
            self.add(false, at, v, Some(JEST_DEFAULT), args[2]);
        }
        Some(at)
    }
}

/// Option keys of retry helpers that hold how many times they rerun.
const RETRY_KEYS: &[&str] = &["retries", "retry", "times", "attempts", "maxAttempts", "maxRetries", "tries"];
const JS_FUNCTIONS: &[&str] =
    &["function_declaration", "function_expression", "function", "arrow_function", "method_definition", "generator_function", "generator_function_declaration", "class_declaration", "class"];
const JS_LOOPS: &[&str] = &["for_statement", "for_in_statement", "while_statement", "do_statement"];

/// Does `n` hold a check: a call of `expect(..)` or `assert(..)`, or chai's `chai.expect(..)`?
fn js_checks(n: Node, src: &str) -> bool {
    let mut stack = vec![n];
    while let Some(x) = stack.pop() {
        if x.kind() == "call_expression"
            && let Some(f) = x.child_by_field_name("function")
        {
            let (base, props, _) = callee(f, src);
            if ["expect", "assert"].iter().any(|c| base == *c || props.first() == Some(c)) {
                return true;
            }
        }
        stack.extend(named_children(x));
    }
    false
}

/// The nodes of the kinds `want` under `n`, outside the nodes of the kinds `skip`.
fn find<'t>(n: Node<'t>, want: &[&str], skip: &[&str]) -> Vec<Node<'t>> {
    let mut out = Vec::new();
    let mut stack = named_children(n);
    while let Some(x) = stack.pop() {
        if skip.contains(&x.kind()) {
            continue;
        }
        if want.contains(&x.kind()) {
            out.push(x);
        }
        stack.extend(named_children(x));
    }
    out
}

/// How many times a JavaScript loop that reruns checks until they pass reruns them:
/// a `try` around the checks whose `catch` goes on with the loop (it throws, if at all,
/// only on the last attempt), and a `break` or `return` that ends the loop once they pass.
fn js_retry_loop(lp: Node, src: &str, consts: &HashMap<String, f64>) -> Option<f64> {
    let body = lp.child_by_field_name("body")?;
    let nested: Vec<&str> = JS_FUNCTIONS.iter().chain(JS_LOOPS).copied().collect();
    let retried = find(body, &["try_statement"], &nested).into_iter().any(|t| {
        let keeps_going = t
            .child_by_field_name("handler")
            .and_then(|h| h.child_by_field_name("body"))
            .is_some_and(|h| !named_children(h).iter().any(|s| matches!(s.kind(), "throw_statement" | "return_statement" | "break_statement")));
        keeps_going && t.child_by_field_name("body").is_some_and(|b| js_checks(b, src))
    });
    let mut outside: Vec<&str> = nested.clone();
    outside.push("catch_clause");
    if !retried || find(body, &["break_statement", "return_statement"], &outside).is_empty() {
        return None;
    }
    let unknown = f64::INFINITY;
    Some(match lp.kind() {
        // `for (let attempt = 0; attempt < 5; attempt++)`: 5 runs, so 4 reruns.
        "for_statement" => {
            let Some(c) = lp.child_by_field_name("condition") else { return Some(unknown) };
            let c = if c.kind() == "expression_statement" { named_children(c).into_iter().next().unwrap_or(c) } else { c };
            let op = c.child_by_field_name("operator").map(|o| text(o, src)).unwrap_or_default();
            let (Some(var), Some(end)) = (c.child_by_field_name("left"), c.child_by_field_name("right").and_then(|r| js_number(r, src, consts))) else {
                return Some(unknown);
            };
            let start = lp.child_by_field_name("initializer").map_or(Some(0.0), |i| {
                find(i, &["variable_declarator", "assignment_expression"], &[])
                    .into_iter()
                    .find(|d| d.child_by_field_name("name").or_else(|| d.child_by_field_name("left")).is_some_and(|n| text(n, src) == text(var, src)))
                    .and_then(|d| d.child_by_field_name("value").or_else(|| d.child_by_field_name("right")))
                    .and_then(|v| js_number(v, src, consts))
            });
            match (op, start) {
                ("<", Some(s)) => end - s - 1.0,
                ("<=", Some(s)) => end - s,
                _ => unknown,
            }
        }
        // `for (const delay of [100, 200, 400])`.
        "for_in_statement" => match lp.child_by_field_name("right") {
            Some(r) if r.kind() == "array" => named_children(r).iter().filter(|c| c.kind() != "comment").count() as f64 - 1.0,
            _ => unknown,
        },
        _ => unknown,
    })
}

fn js_limits(src: &str, root: Node) -> Limits {
    let mut consts = HashMap::new();
    let mut objects = HashMap::new();
    for top in named_children(root) {
        let decl = if top.kind() == "export_statement" { top.child_by_field_name("declaration").unwrap_or(top) } else { top };
        if !matches!(decl.kind(), "lexical_declaration" | "variable_declaration") {
            continue;
        }
        let constant = text(decl, src).starts_with("const");
        for d in named_children(decl).into_iter().filter(|d| d.kind() == "variable_declarator") {
            let (Some(name), Some(value)) = (d.child_by_field_name("name"), d.child_by_field_name("value")) else { continue };
            if let Some(v) = js_number(value, src, &consts) {
                consts.insert(text(name, src).to_string(), v);
            } else if constant && value.kind() == "object" {
                objects.insert(text(name, src).to_string(), value);
            }
        }
    }
    let vitest = src.contains("vitest");
    let options = vitest || src.contains("bun:test") || src.contains("node:test");
    let maybe_options = !other_runner(src);
    let mut w = JsWalk { src, consts: &consts, objects: &objects, vitest, options, maybe_options, names: vec![(String::new(), false)], out: Limits::default() };
    let mut stack = vec![(root, 0usize)];
    while let Some((n, scope)) = stack.pop() {
        let inner = if n.kind() == "call_expression" { w.call(n, scope).unwrap_or(scope) } else { scope };
        if JS_LOOPS.contains(&n.kind())
            && let Some(v) = js_retry_loop(n, src, &consts)
        {
            w.rerun(scope, v, n);
        }
        let mut c = n.walk();
        let kids: Vec<Node> = n.named_children(&mut c).collect();
        stack.extend(kids.into_iter().rev().map(|k| (k, inner)));
    }
    w.out
}

fn unwrap_decorated(node: Node) -> (Node, Vec<Node>) {
    if node.kind() == "decorated_definition"
        && let Some(def) = node.child_by_field_name("definition")
    {
        return (def, named_children(node).into_iter().filter(|c| c.kind() == "decorator").collect());
    }
    (node, Vec::new())
}

/// Positional and keyword arguments of a Python call.
fn py_args<'t>(call: Node<'t>, src: &str) -> (Vec<Node<'t>>, HashMap<String, Node<'t>>) {
    let mut pos = Vec::new();
    let mut kw = HashMap::new();
    for a in args_of(call) {
        if a.kind() == "keyword_argument" {
            if let (Some(k), Some(v)) = (a.child_by_field_name("name"), a.child_by_field_name("value")) {
                kw.insert(text(k, src).to_string(), v);
            }
        } else {
            pos.push(a);
        }
    }
    (pos, kw)
}

struct PyWalk<'a, 't> {
    src: &'a str,
    consts: HashMap<String, f64>,
    /// Marks the file binds to a name at its top level: `retry = pytest.mark.flaky(reruns=5)`.
    aliases: HashMap<String, Node<'t>>,
    imports: RetryImports,
    out: Limits,
}

/// What a Python file imports from tenacity or retrying, the libraries that rerun a function.
#[derive(Default)]
struct RetryImports {
    /// Each local name of `retry`, `Retrying` or `AsyncRetrying`, with the name it stands for.
    names: HashMap<String, String>,
    /// The local names of the modules themselves: `import tenacity as t`.
    modules: HashSet<String>,
}

impl RetryImports {
    fn read(root: Node, src: &str) -> Self {
        let from_library = |m: &str| m == "tenacity" || m == "retrying" || m.starts_with("tenacity.");
        let mut out = Self::default();
        // Imports anywhere in the file: a test may import tenacity in its own body.
        for st in find(root, &["import_statement", "import_from_statement"], &[]) {
            if st.kind() == "import_statement" {
                for m in named_children(st) {
                    let (name, alias) = match m.kind() {
                        "aliased_import" => (m.child_by_field_name("name"), m.child_by_field_name("alias")),
                        _ => (Some(m), Some(m)),
                    };
                    if let (Some(name), Some(alias)) = (name, alias)
                        && from_library(text(name, src))
                    {
                        out.modules.insert(text(alias, src).to_string());
                    }
                }
                continue;
            }
            let Some(module) = st.child_by_field_name("module_name").filter(|m| from_library(&nospace(text(*m, src)))) else { continue };
            for n in named_children(st).into_iter().filter(|n| n.id() != module.id()) {
                let (name, alias) = match n.kind() {
                    "aliased_import" => (n.child_by_field_name("name"), n.child_by_field_name("alias")),
                    "wildcard_import" => {
                        for name in ["retry", "Retrying", "AsyncRetrying"] {
                            out.names.insert(name.to_string(), name.to_string());
                        }
                        continue;
                    }
                    _ => (Some(n), Some(n)),
                };
                if let (Some(name), Some(alias)) = (name, alias) {
                    out.names.insert(text(alias, src).to_string(), text(name, src).to_string());
                }
            }
        }
        out
    }

    /// Is `f`, a decorator or a called name, the library's `retry` (or one of `what`)?
    fn is(&self, f: Node, src: &str, what: &[&str]) -> bool {
        match f.kind() {
            "identifier" => self.names.get(text(f, src)).is_some_and(|n| what.contains(&n.as_str())),
            "attribute" => {
                f.child_by_field_name("object").is_some_and(|o| self.modules.contains(&nospace(text(o, src))))
                    && f.child_by_field_name("attribute").is_some_and(|a| what.contains(&text(a, src)))
            }
            _ => false,
        }
    }
}

/// Does `n` hold a check: an `assert`, or a call such as `self.assertEqual(..)` or `assert_that(..)`?
fn py_checks(n: Node, src: &str) -> bool {
    let mut stack = vec![n];
    while let Some(x) = stack.pop() {
        if x.kind() == "assert_statement" {
            return true;
        }
        if x.kind() == "call"
            && let Some(f) = x.child_by_field_name("function")
            && text(f, src).rsplit('.').next().is_some_and(|name| name.trim().to_ascii_lowercase().starts_with("assert"))
        {
            return true;
        }
        stack.extend(named_children(x));
    }
    false
}

/// How many times tenacity's or retrying's `retry` or `Retrying` reruns: `stop=stop_after_attempt(3)`
/// gives 2, and with no stop it retries until the function passes. `None` when it reruns
/// only on other errors, as `retry=retry_if_exception_type(ConnectionError)` does.
fn library_reruns(call: Option<Node>, src: &str, consts: &HashMap<String, f64>) -> Option<f64> {
    let Some(call) = call else { return Some(f64::INFINITY) };
    let (_, kw) = py_args(call, src);
    let last_name = |c: Node| c.child_by_field_name("function").and_then(|f| text(f, src).rsplit('.').next()).map(str::trim);
    if let Some(r) = kw.get("retry").filter(|r| r.kind() == "call" && last_name(**r) == Some("retry_if_exception_type")) {
        let caught = r.child_by_field_name("arguments").map(|a| text(a, src)).unwrap_or_default();
        let words: Vec<&str> = caught.split(|c: char| !c.is_alphanumeric() && c != '_').filter(|w| !w.is_empty()).collect();
        if !words.is_empty() && !words.iter().any(|w| matches!(*w, "AssertionError" | "Exception" | "BaseException")) {
            return None;
        }
    }
    let runs = kw.get("stop_max_attempt_number").and_then(|n| py_number(*n, src, consts, 0)).or_else(|| {
        let stop = kw.get("stop")?;
        let attempts = find(*stop, &["call"], &[]).into_iter().chain([*stop]).find(|c| c.kind() == "call" && last_name(*c) == Some("stop_after_attempt"))?;
        py_args(attempts, src).0.first().and_then(|n| py_number(*n, src, consts, 0))
    });
    Some(runs.map_or(f64::INFINITY, |r| r - 1.0))
}

/// How many times a Python loop that reruns checks until they pass reruns them: a `try`
/// around the checks whose `except` catches their failure and goes on with the loop (it
/// raises, if at all, only on the last attempt), and a `break` or `return` that ends the
/// loop once they pass.
fn py_retry_loop(lp: Node, src: &str, consts: &HashMap<String, f64>) -> Option<f64> {
    const NESTED: &[&str] = &["function_definition", "class_definition", "lambda", "for_statement", "while_statement"];
    let body = lp.child_by_field_name("body")?;
    let catches = |h: Node| {
        let types: Vec<String> = named_children(h).into_iter().filter(|c| !matches!(c.kind(), "block" | "comment")).map(|c| text(c, src).to_string()).collect();
        types.is_empty()
            || types.iter().any(|t| t.split(|c: char| !c.is_alphanumeric() && c != '_').any(|w| matches!(w, "AssertionError" | "Exception" | "BaseException")))
    };
    let keeps_going = |h: Node| {
        named_children(h).into_iter().filter(|b| b.kind() == "block").all(|b| {
            !named_children(b).iter().any(|s| matches!(s.kind(), "raise_statement" | "return_statement" | "break_statement"))
        })
    };
    let retried = find(body, &["try_statement"], NESTED).into_iter().any(|t| {
        let checks = t.child_by_field_name("body").is_some_and(|b| py_checks(b, src));
        checks && named_children(t).into_iter().any(|h| h.kind() == "except_clause" && catches(h) && keeps_going(h))
    });
    let mut outside = NESTED.to_vec();
    outside.push("except_clause");
    if !retried || find(body, &["break_statement", "return_statement"], &outside).is_empty() {
        return None;
    }
    let unknown = f64::INFINITY;
    // `for attempt in range(5)`: 5 runs, so 4 reruns.
    let right = lp.child_by_field_name("right").filter(|_| lp.kind() == "for_statement");
    Some(match right {
        Some(r) if r.kind() == "call" && r.child_by_field_name("function").is_some_and(|f| text(f, src) == "range") => {
            let n = |i: usize, args: &[Node]| args.get(i).and_then(|a| py_number(*a, src, consts, 0));
            let (pos, _) = py_args(r, src);
            match pos.len() {
                1 => n(0, &pos).map_or(unknown, |end| end - 1.0),
                2 => n(0, &pos).zip(n(1, &pos)).map_or(unknown, |(start, end)| end - start - 1.0),
                _ => unknown,
            }
        }
        // `for delay in [0.1, 0.5, 1]`.
        Some(r) if matches!(r.kind(), "list" | "tuple") => named_children(r).iter().filter(|c| c.kind() != "comment").count() as f64 - 1.0,
        _ => unknown,
    })
}

/// How many times checks rerun, where, and the lines of the loop that reruns them.
type Rerun<'t> = (f64, Node<'t>, Option<(usize, usize)>);

/// Where a Python function reruns its checks until they pass: the `retry` decorator of
/// tenacity or retrying, a loop over tenacity's `Retrying`, or a retry loop written by
/// hand. A test is rerun whole; another function, a helper, only counts when it holds
/// checks. Each with how many reruns, the node, and the lines of a loop.
fn py_reruns<'t>(def: Node<'t>, decorators: &[Node<'t>], test: bool, imports: &RetryImports, src: &str, consts: &HashMap<String, f64>) -> Vec<Rerun<'t>> {
    let mut out = Vec::new();
    let Some(body) = def.child_by_field_name("body") else { return out };
    for d in decorators {
        let Some(e) = named_children(*d).into_iter().find(|c| c.kind() != "comment") else { continue };
        let (f, call) = if e.kind() == "call" { (e.child_by_field_name("function"), Some(e)) } else { (Some(e), None) };
        if f.is_some_and(|f| imports.is(f, src, &["retry"]))
            && (test || py_checks(body, src))
            && let Some(v) = library_reruns(call, src, consts)
        {
            out.push((v, *d, None));
        }
    }
    for lp in find(body, &["for_statement", "while_statement"], &[]) {
        let over = lp.child_by_field_name("right").filter(|r| lp.kind() == "for_statement" && r.kind() == "call");
        let library = over.filter(|r| r.child_by_field_name("function").is_some_and(|f| imports.is(f, src, &["Retrying", "AsyncRetrying"])));
        let v = match library {
            Some(r) => lp.child_by_field_name("body").filter(|b| py_checks(*b, src)).and_then(|_| library_reruns(Some(r), src, consts)),
            None => py_retry_loop(lp, src, consts),
        };
        if let Some(v) = v {
            out.push((v, lp, Some(lines_of(lp))));
        }
    }
    out
}

/// Is this the name of a mark that reruns a test or sets its time limit?
fn limit_mark(name: &str) -> bool {
    name.ends_with("mark.flaky") || name.ends_with("mark.timeout") || name == "flaky" || name == "flaky.flaky"
}

impl<'t> PyWalk<'_, 't> {
    fn add(&mut self, retry: bool, scope: &str, value: f64, default: Option<f64>, at: Node) {
        let s = Setting { scope: scope.to_string(), value, default, line: lang::line(at), text: snippet(at, self.src), lines: None };
        if retry { self.out.retries.push(s) } else { self.out.timeouts.push(s) }
    }

    /// `@pytest.mark.flaky(reruns=3)`, `@flaky(max_runs=3)`, `@pytest.mark.timeout(60)`,
    /// or a list of marks as `pytestmark` holds them.
    fn marks(&mut self, n: Node<'t>, scope: &str) {
        if matches!(n.kind(), "list" | "tuple") {
            for m in named_children(n) {
                self.mark(m, scope);
            }
        } else {
            self.mark(n, scope);
        }
    }

    fn mark(&mut self, n: Node<'t>, scope: &str) {
        let src = self.src;
        if n.kind() == "identifier"
            && let Some(alias) = self.aliases.get(text(n, src)).copied()
        {
            self.mark(alias, scope);
            return;
        }
        let (f, call) = if n.kind() == "call" { (n.child_by_field_name("function"), Some(n)) } else { (Some(n), None) };
        let Some(f) = f else { return };
        let name = nospace(text(f, src));
        let (pos, kw) = call.map(|c| py_args(c, src)).unwrap_or_default();
        if name.ends_with("mark.parametrize") {
            // `pytest.param('4', marks=pytest.mark.flaky(reruns=5))` reruns that case.
            let mut stack: Vec<Node> = pos.iter().skip(1).chain(kw.get("argvalues")).copied().collect();
            while let Some(x) = stack.pop() {
                if x.kind() == "call" && x.child_by_field_name("function").is_some_and(|p| nospace(text(p, src)).ends_with("param")) {
                    if let Some(m) = py_args(x, src).1.get("marks").copied() {
                        self.marks(m, scope);
                    }
                    continue;
                }
                if matches!(x.kind(), "list" | "tuple" | "parenthesized_expression") {
                    stack.extend(named_children(x));
                }
            }
            return;
        }
        let num = |v: Option<&Node>| v.and_then(|v| py_number(*v, src, &self.consts, 0));
        let package = name == "flaky" || name == "flaky.flaky";
        if name.ends_with("mark.flaky") || package {
            // pytest-rerunfailures `reruns`, pytest-retry `retries`, flaky `max_runs` (runs, not reruns).
            let runs = num(kw.get("max_runs")).or_else(|| if package { num(pos.first()) } else { None }).map(|r| r - 1.0);
            let value = num(kw.get("reruns")).or_else(|| num(kw.get("retries"))).or(runs).or_else(|| num(pos.first())).unwrap_or(1.0);
            self.add(true, scope, value, None, n);
        } else if name.ends_with("mark.timeout")
            && let Some(v) = num(kw.get("timeout")).or_else(|| num(pos.first()))
        {
            // pytest-timeout reads 0 as no limit, and has none by default.
            let v = if v <= 0.0 { f64::INFINITY } else { v };
            self.add(false, scope, v, Some(f64::INFINITY), n);
        }
    }

    fn block(&mut self, block: Node<'t>, scope: &str, depth: usize) {
        if depth > 40 {
            return;
        }
        for st in named_children(block) {
            let (def, decorators) = unwrap_decorated(st);
            match def.kind() {
                "function_definition" | "class_definition" => {
                    let Some(name) = def.child_by_field_name("name") else { continue };
                    let name = text(name, self.src);
                    let s = if scope.is_empty() { name.to_string() } else { format!("{scope}{SEP}{name}") };
                    self.out.scopes.insert(s.clone());
                    for d in &decorators {
                        if let Some(e) = named_children(*d).into_iter().find(|c| c.kind() != "comment") {
                            self.marks(e, &s);
                        }
                    }
                    if def.kind() == "function_definition" {
                        for (value, at, lines) in py_reruns(def, &decorators, name.starts_with("test"), &self.imports, self.src, &self.consts) {
                            let text = if lines.is_some() { first_line(at, self.src) } else { snippet(at, self.src) };
                            self.out.retries.push(Setting { scope: s.clone(), value, default: None, line: lang::line(at), text, lines });
                        }
                    }
                    if def.kind() == "class_definition"
                        && let Some(body) = def.child_by_field_name("body")
                    {
                        self.block(body, &s, depth + 1);
                    }
                }
                "expression_statement" => {
                    for a in named_children(def).into_iter().filter(|a| a.kind() == "assignment") {
                        if a.child_by_field_name("left").is_some_and(|l| text(l, self.src) == "pytestmark")
                            && let Some(r) = a.child_by_field_name("right")
                        {
                            self.marks(r, scope);
                        }
                    }
                }
                _ => {}
            }
        }
    }
}

fn py_limits(src: &str, root: Node) -> Limits {
    let mut consts = HashMap::new();
    for st in named_children(root).into_iter().filter(|s| s.kind() == "expression_statement") {
        for a in named_children(st).into_iter().filter(|a| a.kind() == "assignment") {
            if let (Some(l), Some(r)) = (a.child_by_field_name("left"), a.child_by_field_name("right"))
                && l.kind() == "identifier"
                && let Some(v) = py_number(r, src, &consts, 0)
            {
                consts.insert(text(l, src).to_string(), v);
            }
        }
    }
    let mut aliases = HashMap::new();
    for st in named_children(root).into_iter().filter(|s| s.kind() == "expression_statement") {
        for a in named_children(st).into_iter().filter(|a| a.kind() == "assignment") {
            if let (Some(l), Some(r)) = (a.child_by_field_name("left"), a.child_by_field_name("right"))
                && l.kind() == "identifier"
                && text(l, src) != "pytestmark"
                && matches!(r.kind(), "call" | "attribute")
            {
                let f = if r.kind() == "call" { r.child_by_field_name("function") } else { Some(r) };
                if f.is_some_and(|f| limit_mark(&nospace(text(f, src)))) {
                    aliases.insert(text(l, src).to_string(), r);
                }
            }
        }
    }
    let mut w = PyWalk { src, consts, aliases, imports: RetryImports::read(root, src), out: Limits::default() };
    w.block(root, "", 0);
    w.out
}

fn limits(lang: Lang, src: &str) -> Option<Limits> {
    let parsed = lang::parse(lang, src)?;
    // A tree with errors can lose a test or a setting; `unparsed-file` reports the file.
    if parsed.error_line.is_some() {
        return None;
    }
    let root = parsed.tree.root_node();
    Some(if lang.is_py() { py_limits(src, root) } else { js_limits(src, root) })
}

/// The largest setting at each scope.
fn by_scope<'a>(list: impl IntoIterator<Item = &'a Setting>) -> HashMap<&'a str, &'a Setting> {
    let mut best: HashMap<&str, &Setting> = HashMap::new();
    for s in list {
        let at = best.entry(s.scope.as_str()).or_insert(s);
        if s.value > at.value {
            *at = s;
        }
    }
    best
}

/// The scope itself, then each group around it, then the file.
fn chain(scope: &str) -> impl Iterator<Item = &str> {
    let cuts = scope.char_indices().filter(|(_, c)| *c == SEP).map(|(i, _)| i).rev();
    std::iter::once(scope).chain(cuts.filter_map(move |i| scope.get(..i))).chain((!scope.is_empty()).then_some(""))
}

/// The setting that applies at `scope`: its own, else the nearest group's.
fn nearest<'a>(map: &HashMap<&str, &'a Setting>, scope: &str, skip_self: bool) -> Option<&'a Setting> {
    chain(scope).skip(usize::from(skip_self)).find_map(|s| map.get(s).copied())
}

/// Is a check in these lines of `path` already reported as swallowed? A retry loop whose
/// `except` or `catch` swallows the failure is that weakened check, reported once.
fn swallowed(report: &Report, path: &str, lines: Option<(usize, usize)>) -> bool {
    lines.is_some_and(|(first, last)| report.findings.iter().any(|i| i.rule == Rule::WeakenedAssertion && i.file == path && (first..=last).contains(&i.line)))
}

pub(crate) fn raised(old: f64, new: f64) -> bool {
    old.is_finite() && old > 0.0 && new >= 2.0 * old
}

fn compare(path: &str, py: bool, before: &Limits, after: &Limits, report: &mut Report) {
    let unit = if py { "s" } else { "ms" };
    let shown = |scope: &str| scope.replace(SEP, if py { "::" } else { " > " });
    let existed = |scope: &str, l: &Limits| scope.is_empty() || l.scopes.contains(scope);
    let item = |rule: Rule, scope: &str, old: Option<&Setting>, new: Option<&Setting>, why: String| Item {
        rule,
        file: path.to_string(),
        line: new.or(old).map_or(1, |s| s.line),
        test: shown(scope),
        before_line: old.map(|s| s.line),
        before: old.map(|s| s.text.clone()).unwrap_or_default(),
        after_line: new.map(|s| s.line),
        after: new.map(|s| s.text.clone()).unwrap_or_default(),
        why,
    };
    let (was, now) = (by_scope(&before.retries), by_scope(after.retries.iter().filter(|s| !swallowed(report, path, s.lines))));
    let mut found = Vec::new();
    for (scope, s) in &now {
        if !existed(scope, before) {
            continue;
        }
        let old = chain(scope).filter_map(|c| was.get(c)).max_by(|a, b| a.value.total_cmp(&b.value)).copied();
        let n = old.map_or(0.0, |o| o.value);
        if s.value > n && s.value >= 1.0 {
            let who = if scope.is_empty() { "every test in this file now reruns" } else { "now reruns" };
            let why = if s.value.is_infinite() {
                format!("{who} after every failure until it passes, so a flaky or broken test can pass by chance")
            } else if n >= 1.0 {
                format!("{who} up to {} after a failure, up from {}", times(s.value), times(n))
            } else {
                format!("{who} up to {} after a failure, so a flaky or broken test can pass by chance", times(s.value))
            };
            found.push(item(Rule::RetriedTest, scope, old.filter(|o| o.scope == **scope), Some(s), why));
        }
    }
    let (was, now) = (by_scope(&before.timeouts), by_scope(&after.timeouts));
    for (scope, s) in &now {
        if !existed(scope, before) {
            continue;
        }
        let own = was.get(scope).copied();
        let (old, from) = match nearest(&was, scope, false) {
            Some(o) => (o.value, if o.scope == **scope { "" } else { "the limit of its group, " }),
            None => match s.default {
                Some(d) => (d, "the default "),
                None => continue,
            },
        };
        if raised(old, s.value) {
            let why = if s.value.is_infinite() {
                format!("the time limit is now switched off (was {from}{})", amount(old, unit))
            } else {
                format!("the time limit went up from {from}{} to {}", amount(old, unit), amount(s.value, unit))
            };
            found.push(item(Rule::RaisedTimeout, scope, own, Some(s), why));
        }
    }
    for (scope, s) in &was {
        if now.contains_key(scope) || !existed(scope, after) {
            continue;
        }
        let Some(new) = nearest(&now, scope, true).map(|n| n.value).or(s.default) else { continue };
        if raised(s.value, new) {
            let why = if new.is_infinite() {
                format!("the time limit of {} was removed", amount(s.value, unit))
            } else {
                format!("the time limit of {} was removed, so {} applies", amount(s.value, unit), amount(new, unit))
            };
            found.push(item(Rule::RaisedTimeout, scope, Some(s), None, why));
        }
    }
    found.sort_by_key(|i| i.line);
    for i in found {
        report.push(i);
    }
}

// ---------------------------------------------------------------- conftest.py

/// Something a `conftest.py` does to the tests under its folder.
struct Hit {
    rule: Rule,
    /// What it is, for telling new from old.
    key: String,
    line: usize,
    text: String,
    why: String,
    /// The lines of a retry loop, as in [`Setting`].
    lines: Option<(usize, usize)>,
}

#[derive(Default)]
struct Setup {
    hits: Vec<Hit>,
    /// Paths `collect_ignore` leaves out, from the repository root, with line and text.
    ignored: Vec<(String, usize, String)>,
}

/// A conftest of documentation, examples or test data: its tests are not the project's.
fn example_dir(dir: &str) -> bool {
    dir.split('/').any(|d| {
        let d = d.to_ascii_lowercase();
        d.contains("example") || d == "doc" || d == "docs"
    }) || not_tests(&format!("{dir}/"))
}

/// An `if` around set-up that depends on the Python version, the platform or an import:
/// such an ignore or skip follows what can run, not what passes.
fn environment_check(condition: &str) -> bool {
    ["version", "platform", "find_spec", "import", "os.name", "sys."].iter().any(|w| condition.contains(w))
}

/// A condition on a command line option or ini setting: the run asks for what it leaves out.
fn chosen_by_option(condition: &str) -> bool {
    ["getoption", "getini", "config.option", "getvalue"].iter().any(|w| condition.contains(w))
}

fn string_value(n: Node, src: &str) -> Option<String> {
    if n.kind() != "string" || named_children(n).iter().any(|c| c.kind() == "interpolation") {
        return None;
    }
    let t = text(n, src).trim_start_matches(['r', 'R', 'b', 'B', 'u', 'U']);
    for q in ["\"\"\"", "'''", "\"", "'"] {
        if let Some(inner) = t.strip_prefix(q).and_then(|r| r.strip_suffix(q)) {
            return Some(inner.to_string());
        }
    }
    None
}

fn strings_in<'t>(n: Node<'t>, src: &str, out: &mut Vec<(Node<'t>, String)>) {
    let mut stack = vec![n];
    while let Some(x) = stack.pop() {
        if let Some(s) = string_value(x, src) {
            out.push((x, s));
            continue;
        }
        stack.extend(named_children(x));
    }
}

/// Could tests live at `entry`, an ignored path or glob?
fn could_hold_tests(entry: &str, glob: bool) -> bool {
    if entry.is_empty() || not_tests(entry) {
        return false;
    }
    let name = entry.trim_end_matches('/').rsplit('/').next().unwrap_or(entry);
    match name.rsplit_once('.') {
        Some((stem, "py")) => {
            if glob || stem.contains(['*', '?', '[']) {
                stem == "*" || name.to_ascii_lowercase().contains("test")
            } else {
                is_test_file(entry)
            }
        }
        // A file pytest does not collect.
        Some((_, ext)) if !ext.is_empty() && ext.len() <= 5 && ext.chars().all(|c| c.is_ascii_alphabetic()) => false,
        _ => true,
    }
}

/// The statements of `block` that run every time it runs, in order, up to the first one
/// that may leave it (a `return`, `raise` or `yield`, or a block that holds one).
fn reached<'t>(block: Node<'t>, out: &mut Vec<Node<'t>>, depth: usize) -> bool {
    if depth > 20 {
        return false;
    }
    for st in named_children(block) {
        match st.kind() {
            "comment" => {}
            "with_statement" => {
                if let Some(body) = st.child_by_field_name("body")
                    && !reached(body, out, depth + 1)
                {
                    return false;
                }
            }
            _ => {
                out.push(st);
                if leaves(st) {
                    return false;
                }
            }
        }
    }
    true
}

fn leaves(st: Node) -> bool {
    let mut stack = vec![st];
    while let Some(n) = stack.pop() {
        match n.kind() {
            "return_statement" | "raise_statement" | "yield" => return true,
            "function_definition" | "class_definition" | "lambda" => continue,
            _ => stack.extend(named_children(n)),
        }
    }
    false
}

fn first_expression(st: Node) -> Option<Node> {
    (st.kind() == "expression_statement").then(|| named_children(st).into_iter().next()).flatten()
}

fn call_name(n: Node, src: &str) -> Option<String> {
    (n.kind() == "call").then(|| n.child_by_field_name("function").map(|f| nospace(text(f, src)))).flatten()
}

struct SetupWalk<'a> {
    src: &'a str,
    dir: &'a str,
    imports: RetryImports,
    out: Setup,
}

impl SetupWalk<'_> {
    fn hit(&mut self, rule: Rule, function: &str, at: Node, why: String) {
        let key = format!("{}|{function}|{}", rule.id(), nospace(text(at, self.src)));
        self.out.hits.push(Hit { rule, key, line: lang::line(at), text: snippet(at, self.src), why, lines: None });
    }

    fn place(&self) -> String {
        if self.dir.is_empty() { "the repository".to_string() } else { format!("`{}/`", self.dir) }
    }

    fn module(&mut self, block: Node, depth: usize) {
        if depth > 20 {
            return;
        }
        for st in named_children(block) {
            let (def, decorators) = unwrap_decorated(st);
            match def.kind() {
                "function_definition" => self.function(def, &decorators),
                "expression_statement" => self.ignores(def),
                "if_statement" => {
                    let condition = def.child_by_field_name("condition").map(|c| text(c, self.src)).unwrap_or_default();
                    if environment_check(condition) {
                        continue;
                    }
                    for part in named_children(def) {
                        match part.kind() {
                            "block" => self.module(part, depth + 1),
                            "elif_clause" | "else_clause" => {
                                for b in named_children(part).into_iter().filter(|b| b.kind() == "block") {
                                    self.module(b, depth + 1);
                                }
                            }
                            _ => {}
                        }
                    }
                }
                // Not the `except` side: that is where an optional import fails.
                "try_statement" => {
                    if let Some(body) = def.child_by_field_name("body") {
                        self.module(body, depth + 1);
                    }
                }
                _ => {}
            }
        }
    }

    /// `collect_ignore = [...]`, `collect_ignore += [...]`, `collect_ignore.append(...)`.
    fn ignores(&mut self, st: Node) {
        let src = self.src;
        for e in named_children(st) {
            let (target, values) = match e.kind() {
                "assignment" | "augmented_assignment" => (e.child_by_field_name("left").map(|l| text(l, src).to_string()), e.child_by_field_name("right")),
                "call" => {
                    let name = call_name(e, src).unwrap_or_default();
                    let target = name.strip_suffix(".append").or_else(|| name.strip_suffix(".extend")).or_else(|| name.strip_suffix(".insert"));
                    (target.map(str::to_string), e.child_by_field_name("arguments"))
                }
                _ => continue,
            };
            let (Some(target), Some(values)) = (target, values) else { continue };
            let glob = match target.as_str() {
                "collect_ignore" => false,
                "collect_ignore_glob" => true,
                _ => continue,
            };
            let mut found = Vec::new();
            strings_in(values, src, &mut found);
            for (n, s) in found {
                let entry = s.trim_start_matches("./").trim_end_matches('/');
                if !could_hold_tests(entry, glob) {
                    continue;
                }
                let path = if self.dir.is_empty() || entry.starts_with('/') { entry.to_string() } else { format!("{}/{entry}", self.dir) };
                self.out.ignored.push((path, lang::line(n), snippet(e, src)));
            }
        }
    }

    fn is_skip(&self, st: Node) -> bool {
        let src = self.src;
        if st.kind() == "raise_statement" {
            let t = nospace(text(st, src));
            return t.starts_with("raiseSkipTest") || t.contains(".SkipTest") || t.contains("skip.Exception");
        }
        first_expression(st)
            .and_then(|e| call_name(e, src))
            .is_some_and(|f| matches!(f.as_str(), "pytest.skip" | "skip" | "pytest.xfail" | "xfail" | "self.skipTest"))
    }

    fn function(&mut self, def: Node, decorators: &[Node]) {
        let src = self.src;
        let name = def.child_by_field_name("name").map(|n| text(n, src)).unwrap_or_default();
        let Some(body) = def.child_by_field_name("body") else { return };
        let mut steps = Vec::new();
        reached(body, &mut steps, 0);
        let autouse = decorators.iter().any(|d| {
            let t = nospace(text(*d, src));
            t.contains("fixture") && t.contains("autouse=True")
        });
        if (autouse || matches!(name, "pytest_runtest_setup" | "pytest_runtest_call"))
            && let Some(skip) = steps.iter().find(|s| self.is_skip(**s))
        {
            let what = if autouse { format!("the autouse fixture `{name}`") } else { format!("`{name}`") };
            let why = format!("{what} in conftest.py now skips every test under {}", self.place());
            self.hit(Rule::RiskySetup, name, *skip, why);
        } else if autouse || matches!(name, "pytest_runtest_setup" | "pytest_runtest_call") {
            // `if 'checkout' in item.nodeid: pytest.skip('later')`.
            for st in self.targeted_ifs(body) {
                if let Some(skip) = self.skips_in(st) {
                    let what = if autouse { format!("the autouse fixture `{name}`") } else { format!("`{name}`") };
                    let why = format!("{what} in conftest.py now skips the tests it picks by name");
                    self.hit(Rule::RiskySetup, name, skip, why);
                }
            }
        }
        match name {
            "pytest_collection_modifyitems" => self.collection(name, &steps),
            "pytest_ignore_collect" => self.ignore_collect(name, &steps),
            "pytest_runtest_call" => self.swallows(name, body),
            "pytest_pyfunc_call" => {
                let t = text(body, src);
                if !t.contains(".obj") && !t.contains("function") && nospace(t).contains("returnTrue") {
                    self.hit(Rule::RiskySetup, name, def, "`pytest_pyfunc_call` in conftest.py now reports tests as run without calling them".to_string());
                }
                self.swallows(name, body);
            }
            _ => {}
        }
        self.forced(name, body);
        // A helper or fixture whose checks now rerun until they pass, for every test that uses it.
        for (value, at, lines) in py_reruns(def, decorators, false, &self.imports, src, &HashMap::new()) {
            let key = format!("{}|{name}|{}", Rule::RetriedTest.id(), nospace(&first_line(at, src)));
            let text = if lines.is_some() { first_line(at, src) } else { snippet(at, src) };
            let how = if value.is_infinite() { "after every failure until they pass".to_string() } else { format!("up to {} after a failure", times(value)) };
            let why = format!("`{name}` in conftest.py now reruns its checks {how}, so the tests that use it can pass by chance");
            self.out.hits.push(Hit { rule: Rule::RetriedTest, key, line: lang::line(at), text, why, lines });
        }
    }

    /// `pytest_ignore_collect` that returns `True` for every path, or for the paths it picks
    /// by name: `return 'checkout' in str(collection_path)`.
    fn ignore_collect(&mut self, name: &str, steps: &[Node]) {
        let src = self.src;
        for st in steps {
            let picked = match st.kind() {
                "return_statement" => {
                    let Some(v) = named_children(*st).into_iter().next() else { continue };
                    if text(v, src) == "True" {
                        let why = format!("`pytest_ignore_collect` in conftest.py now leaves out every test under {}", self.place());
                        self.hit(Rule::RiskySetup, name, *st, why);
                        return;
                    }
                    v
                }
                // `if 'checkout' in str(collection_path): return True`
                "if_statement" => {
                    let returns_true = st.child_by_field_name("consequence").is_some_and(|b| {
                        let mut inner = Vec::new();
                        reached(b, &mut inner, 0);
                        inner.first().is_some_and(|r| r.kind() == "return_statement" && named_children(*r).first().is_some_and(|v| text(*v, src) == "True"))
                    });
                    match st.child_by_field_name("condition") {
                        Some(c) if returns_true => c,
                        _ => continue,
                    }
                }
                _ => continue,
            };
            if environment_check(text(picked, src)) || chosen_by_option(text(picked, src)) {
                continue;
            }
            let mut found = Vec::new();
            strings_in(picked, src, &mut found);
            let word = |s: &str| s.chars().filter(char::is_ascii_alphabetic).count() >= 2 && could_hold_tests(s.trim_matches('/'), false);
            if let Some((_, s)) = found.first().filter(|_| found.iter().all(|(_, s)| word(s))) {
                let why = format!("`pytest_ignore_collect` in conftest.py now leaves out the tests whose path holds `{s}`");
                self.hit(Rule::RiskySetup, name, *st, why);
            }
        }
    }

    /// `pytest_collection_modifyitems`: tests dropped from `items`, or every one marked skip.
    fn collection(&mut self, name: &str, steps: &[Node]) {
        let src = self.src;
        let drops = "`pytest_collection_modifyitems` in conftest.py now drops tests from the run".to_string();
        for st in steps {
            if removes_items(*st, src) {
                self.hit(Rule::RiskySetup, name, *st, drops.clone());
            }
            if st.kind() != "for_statement" {
                continue;
            }
            let over = st.child_by_field_name("right").map(|r| nospace(text(r, src))).unwrap_or_default();
            if !matches!(over.as_str(), "items" | "list(items)" | "items[:]" | "tuple(items)" | "items.copy()" | "reversed(items)") {
                continue;
            }
            let var = st.child_by_field_name("left").map(|l| text(l, src)).unwrap_or_default();
            let Some(body) = st.child_by_field_name("body") else { continue };
            let mut inner = Vec::new();
            reached(body, &mut inner, 0);
            let marks_skip = |s: &Node| {
                first_expression(*s).is_some_and(|e| {
                    call_name(e, src).is_some_and(|f| f == format!("{var}.add_marker"))
                        && args_of(e).first().is_some_and(|m| {
                            let m = text(*m, src).to_ascii_lowercase();
                            m.contains("skip") || m.contains("xfail")
                        })
                })
            };
            if let Some(m) = inner.iter().find(|s| marks_skip(s)) {
                let why = format!("`pytest_collection_modifyitems` in conftest.py now marks every test under {} to be skipped", self.place());
                self.hit(Rule::RiskySetup, name, *m, why);
            }
            // `if 'checkout' in item.nodeid: item.add_marker(pytest.mark.xfail)`.
            for c in self.targeted_ifs(body) {
                let mut picked = Vec::new();
                if let Some(cons) = c.child_by_field_name("consequence") {
                    reached(cons, &mut picked, 0);
                }
                if let Some(m) = picked.iter().find(|s| marks_skip(s)) {
                    let why = "`pytest_collection_modifyitems` in conftest.py now marks the tests it picks by name to be skipped or to fail as expected".to_string();
                    self.hit(Rule::RiskySetup, name, *m, why);
                }
            }
            let mut stack = vec![body];
            while let Some(n) = stack.pop() {
                let removes = call_name(n, src).is_some_and(|f| f == "items.remove" || f == "items.pop")
                    || (n.kind() == "delete_statement" && nospace(text(n, src)).starts_with("delitems["));
                if removes {
                    self.hit(Rule::RiskySetup, name, n, drops.clone());
                }
                stack.extend(named_children(n));
            }
        }
    }

    /// Reports forced to pass, a run forced to exit 0, and tests marked flaky, anywhere in a function.
    fn forced(&mut self, name: &str, body: Node) {
        let src = self.src;
        let mut stack = vec![body];
        while let Some(n) = stack.pop() {
            stack.extend(named_children(n));
            if n.kind() == "assignment"
                && let (Some(l), Some(r)) = (n.child_by_field_name("left"), n.child_by_field_name("right"))
                && l.kind() == "attribute"
            {
                let attr = l.child_by_field_name("attribute").map(|a| text(a, src)).unwrap_or_default();
                let value = nospace(text(r, src));
                if attr == "outcome" && matches!(string_value(r, src).as_deref(), Some("passed" | "skipped")) {
                    let why = format!("a hook in conftest.py now sets test results to `{}`", string_value(r, src).unwrap_or_default());
                    self.hit(Rule::RiskySetup, name, n, why);
                }
                if attr == "exitstatus" && matches!(value.as_str(), "0" | "pytest.ExitCode.OK" | "ExitCode.OK" | "EXIT_OK" | "pytest.EXIT_OK") {
                    let no_tests = enclosing_conditions(n, body, src).iter().any(|c| c.contains("NO_TESTS_COLLECTED") || nospace(c).contains("==5"));
                    let why = if no_tests {
                        "a hook in conftest.py now makes a run that finds no tests pass"
                    } else {
                        "a hook in conftest.py now ends the test run with exit code 0, even when tests fail"
                    };
                    self.hit(Rule::RiskySetup, name, n, why.to_string());
                }
            }
            let Some(f) = call_name(n, src) else { continue };
            let args = nospace(n.child_by_field_name("arguments").map(|a| text(a, src)).unwrap_or_default());
            let exits = match f.as_str() {
                "os._exit" | "sys.exit" | "exit" => args == "(0)" || (f == "sys.exit" && args == "()"),
                "pytest.exit" => args.contains("returncode=0)") || args.contains("returncode=0,"),
                _ => false,
            };
            if exits {
                self.hit(Rule::RiskySetup, name, n, "conftest.py now ends the test run with exit code 0".to_string());
            }
            if f.ends_with(".add_marker") && args_of(n).first().is_some_and(|m| self.flaky_mark(*m)) {
                self.hit(Rule::RetriedTest, name, n, "conftest.py now marks tests flaky, so they rerun until they pass".to_string());
            }
        }
    }

    /// A mark that reruns a test: `pytest.mark.flaky(reruns=3)`, `'flaky'`, or a name such
    /// as `flaky_mark`. Not a skip whose reason says flaky.
    fn flaky_mark(&self, m: Node) -> bool {
        let src = self.src;
        match m.kind() {
            "call" => m.child_by_field_name("function").is_some_and(|f| limit_mark(&nospace(text(f, src))) && !nospace(text(f, src)).ends_with("timeout")),
            "attribute" => nospace(text(m, src)).ends_with("mark.flaky"),
            "identifier" => {
                let t = text(m, src);
                has_word(t, "flaky") && !has_word(t, "skip") && !has_word(t, "xfail")
            }
            _ => string_value(m, src).as_deref() == Some("flaky"),
        }
    }

    /// A condition that picks tests by name or path: `'checkout' in item.nodeid`,
    /// `item.name == 'test_total'`. Not one about the platform, the Python version or an import.
    fn names_tests(&self, cond: Node) -> bool {
        let src = self.src;
        if environment_check(text(cond, src)) || chosen_by_option(text(cond, src)) {
            return false;
        }
        let (mut named, mut literal) = (false, false);
        let mut stack = vec![cond];
        while let Some(n) = stack.pop() {
            if string_value(n, src).is_some_and(|s| !s.trim().is_empty()) {
                literal = true;
                continue;
            }
            if n.kind() == "attribute" && n.child_by_field_name("attribute").is_some_and(|a| matches!(text(a, src), "nodeid" | "name" | "originalname")) {
                named = true;
            }
            stack.extend(named_children(n));
        }
        named && literal
    }

    /// The `if` statements in `block` that pick tests by name, outside nested functions,
    /// under no check of the platform or Python version.
    fn targeted_ifs<'t>(&self, block: Node<'t>) -> Vec<Node<'t>> {
        let mut out = Vec::new();
        let mut stack = vec![block];
        while let Some(n) = stack.pop() {
            match n.kind() {
                "function_definition" | "class_definition" | "lambda" => continue,
                "if_statement" | "elif_clause" => {
                    let Some(c) = n.child_by_field_name("condition") else { continue };
                    if environment_check(text(c, self.src)) {
                        continue;
                    }
                    if self.names_tests(c) {
                        out.push(n);
                    }
                }
                _ => {}
            }
            stack.extend(named_children(n));
        }
        out
    }

    /// A skip run by the `if` statement `st` itself (not its `elif` or `else` side).
    fn skips_in<'t>(&self, st: Node<'t>) -> Option<Node<'t>> {
        let body = st.child_by_field_name("consequence")?;
        let mut steps = Vec::new();
        reached(body, &mut steps, 0);
        steps.into_iter().find(|s| self.is_skip(*s))
    }

    /// `pytest_runtest_call` catching a test's failure without raising it again:
    /// `except AssertionError: outcome.force_result(None)`.
    fn swallows(&mut self, name: &str, body: Node) {
        let src = self.src;
        let mut stack = vec![body];
        while let Some(n) = stack.pop() {
            if matches!(n.kind(), "function_definition" | "class_definition" | "lambda") {
                continue;
            }
            stack.extend(named_children(n));
            if n.kind() != "try_statement" {
                continue;
            }
            // The `try` runs the test: it waits for the hook's result or calls the test.
            let runs = n.child_by_field_name("body").is_some_and(|b| {
                let t = nospace(text(b, src));
                t.contains("yield") || t.contains(".get_result()") || t.contains(".runtest()") || t.contains(".obj(")
            });
            if !runs {
                continue;
            }
            for h in named_children(n).into_iter().filter(|h| h.kind() == "except_clause") {
                let caught = named_children(h).into_iter().find(|c| !matches!(c.kind(), "block" | "comment")).map(|c| nospace(text(c, src)));
                let broad = caught.as_deref().is_none_or(|c| ["AssertionError", "Exception", "BaseException"].iter().any(|e| c.contains(e)));
                // `pytest.skip()`, `pytest.fail()` and `raise` still report the test as not passed.
                let t = nospace(text(h, src));
                if broad && !leaves_raising(h) && !t.contains("pytest.") {
                    let why = format!("`{name}` in conftest.py now catches a test's failure and does not raise it again, so the test passes");
                    self.hit(Rule::RiskySetup, name, h, why);
                }
            }
        }
    }
}

/// Does this code raise, outside nested functions?
fn leaves_raising(n: Node) -> bool {
    let mut stack = vec![n];
    while let Some(x) = stack.pop() {
        match x.kind() {
            "raise_statement" => return true,
            "function_definition" | "class_definition" | "lambda" => continue,
            _ => stack.extend(named_children(x)),
        }
    }
    false
}

/// The conditions of the `if` statements between `n` and `top`.
fn enclosing_conditions<'s>(n: Node, top: Node, src: &'s str) -> Vec<&'s str> {
    let mut out = Vec::new();
    let mut at = n.parent();
    while let Some(p) = at {
        if p.id() == top.id() {
            break;
        }
        if matches!(p.kind(), "if_statement" | "elif_clause")
            && let Some(c) = p.child_by_field_name("condition")
        {
            out.push(text(c, src));
        }
        at = p.parent();
    }
    out
}

/// `items[:] = [i for i in items if ...]`, `items[:] = filter(...)`, `items[:] = items[:3]`,
/// `items.clear()`, `del items[...]`. A sort or a concatenation keeps every test.
fn removes_items(st: Node, src: &str) -> bool {
    if st.kind() == "delete_statement" {
        return nospace(text(st, src)).starts_with("delitems[");
    }
    let Some(e) = first_expression(st) else { return false };
    if call_name(e, src).as_deref() == Some("items.clear") {
        return true;
    }
    if e.kind() != "assignment" || e.child_by_field_name("left").is_none_or(|l| nospace(text(l, src)) != "items[:]") {
        return false;
    }
    let Some(r) = e.child_by_field_name("right") else { return false };
    let filtered = |c: Node| matches!(c.kind(), "list_comprehension" | "generator_expression") && named_children(c).iter().any(|x| x.kind() == "if_clause");
    match r.kind() {
        "list" => named_children(r).is_empty(),
        "subscript" => r.child_by_field_name("value").is_some_and(|v| text(v, src) == "items"),
        "call" => {
            let f = call_name(r, src).unwrap_or_default();
            f == "filter" || (matches!(f.as_str(), "list" | "tuple") && args_of(r).first().is_some_and(|a| filtered(*a) || call_name(*a, src).as_deref() == Some("filter")))
        }
        _ => filtered(r),
    }
}

fn setup(path: &str, src: &str) -> Option<Setup> {
    let parsed = lang::parse(Lang::Py, src)?;
    if parsed.error_line.is_some() {
        return None;
    }
    let dir = path.rsplit_once('/').map_or("", |(d, _)| d);
    let root = parsed.tree.root_node();
    let mut w = SetupWalk { src, dir, imports: RetryImports::read(root, src), out: Setup::default() };
    w.module(root, 0);
    Some(w.out)
}

fn conftests(files: &[(&FileChange, Option<String>, Option<String>)], report: &mut Report) {
    let mut new = Vec::new();
    for (f, before, after) in files {
        let Some(a) = after else { continue };
        let dir = f.path.rsplit_once('/').map_or("", |(d, _)| d);
        if example_dir(dir) || before.as_deref() == Some(a.as_str()) {
            continue;
        }
        if before.as_deref().is_some_and(|b| signals(b, CONFTEST_WORDS, false) == signals(a, CONFTEST_WORDS, false)) {
            continue;
        }
        if let Some(s) = setup(&f.path, a).filter(|s| !s.hits.is_empty() || !s.ignored.is_empty()) {
            new.push((f.path.as_str(), before.as_deref(), s));
        }
    }
    if new.is_empty() {
        return;
    }
    // What every changed conftest did before, so moving set-up between them is not new.
    let mut old_keys = HashSet::new();
    let mut old_ignored = HashSet::new();
    let mut unreadable = HashSet::new();
    for (f, before, _) in files {
        let Some(b) = before else { continue };
        match setup(&f.path, b) {
            Some(s) => {
                old_keys.extend(s.hits.into_iter().map(|h| h.key));
                old_ignored.extend(s.ignored.into_iter().map(|(p, _, _)| p));
            }
            None => {
                unreadable.insert(f.path.as_str());
            }
        }
    }
    for (path, _, s) in new {
        if unreadable.contains(path) {
            continue;
        }
        let item = |rule, line, after: String, why: String| Item {
            rule,
            file: path.to_string(),
            line,
            test: String::new(),
            before_line: None,
            before: String::new(),
            after_line: Some(line),
            after,
            why,
        };
        for h in s.hits.into_iter().filter(|h| !old_keys.contains(&h.key)) {
            if swallowed(report, path, h.lines) {
                continue;
            }
            report.push(item(h.rule, h.line, h.text, h.why));
        }
        let mut seen = HashSet::new();
        for (p, line, t) in s.ignored {
            if !old_ignored.contains(&p) && seen.insert(p.clone()) {
                report.push(item(Rule::RiskySetup, line, t, format!("tests under `{p}` are now left out by `collect_ignore` in conftest.py")));
            }
        }
    }
}

// ---------------------------------------------------------------- Go TestMain

/// What a Go `TestMain` does that stops the package's tests: `(key, line, text, why)`.
fn test_main(src: &str) -> Option<Vec<(String, usize, String, String)>> {
    let parsed = lang::parse(Lang::Go, src)?;
    if parsed.error_line.is_some() {
        return None;
    }
    let mut out = Vec::new();
    for f in named_children(parsed.tree.root_node()) {
        if f.kind() != "function_declaration" || f.child_by_field_name("name").is_none_or(|n| text(n, src) != "TestMain") {
            continue;
        }
        let Some(body) = f.child_by_field_name("body") else { continue };
        let m = f
            .child_by_field_name("parameters")
            .and_then(|p| named_children(p).into_iter().next())
            .and_then(|p| p.child_by_field_name("name"))
            .map_or("m", |n| text(n, src));
        let run = format!("{m}.Run(");
        if !nospace(text(body, src)).contains(&run) {
            out.push(("no-run".to_string(), lang::line(f), snippet(f, src), "`TestMain` never calls `m.Run()`, so no test of this package runs".to_string()));
            continue;
        }
        let mut stmts = named_children(body);
        if let [only] = stmts.as_slice()
            && only.kind() == "statement_list"
        {
            stmts = named_children(*only);
        }
        // `m.Run(); os.Exit(0)`: the run's result is dropped and the package passes.
        if let Some(i) = stmts.iter().position(|st| nospace(text(*st, src)).contains(&run)) {
            let call = stmts.get(i).copied();
            let after = stmts.get(i + 1..).unwrap_or_default();
            let dropped = call.is_some_and(|c| {
                let t = nospace(text(c, src));
                match c.kind() {
                    "expression_statement" => t == format!("{m}.Run()"),
                    "short_var_declaration" | "assignment_statement" | "var_declaration" => {
                        // Every name it sets is `_` or is not read after it.
                        let mut names = Vec::new();
                        let left = c.child_by_field_name("left").or_else(|| named_children(c).into_iter().next());
                        let mut stack: Vec<Node> = left.into_iter().collect();
                        while let Some(x) = stack.pop() {
                            if x.kind() == "identifier" {
                                names.push(text(x, src));
                            } else if x.kind() != "call_expression" {
                                stack.extend(named_children(x));
                            }
                        }
                        let rest: Vec<String> = after.iter().map(|s| text(*s, src).to_string()).collect();
                        let read = |n: &str| rest.iter().any(|r| r.split(|c: char| !(c.is_alphanumeric() || c == '_')).any(|w| w == n));
                        !names.is_empty() && names.iter().all(|n| *n == "_" || !read(n))
                    }
                    _ => false,
                }
            });
            if dropped && let Some(exit) = after.iter().find(|s| s.kind() == "expression_statement" && nospace(text(**s, src)) == "os.Exit(0)") {
                let why = "`TestMain` now ends with `os.Exit(0)` after `m.Run()`, so the package passes even when its tests fail";
                out.push((format!("exit-after|{}", nospace(text(*exit, src))), lang::line(*exit), snippet(*exit, src), why.to_string()));
            }
        }
        for st in stmts {
            let t = nospace(text(st, src));
            if t.contains(&run) {
                break;
            }
            let exits = st.kind() == "return_statement" || (st.kind() == "expression_statement" && t == "os.Exit(0)");
            let why = if exits {
                Some("`TestMain` now exits before `m.Run()`, so no test of this package runs")
            } else if st.kind() == "if_statement" {
                let cond = st.child_by_field_name("condition").map(|c| nospace(text(c, src))).unwrap_or_default();
                let block = st.child_by_field_name("consequence").map(|c| nospace(text(c, src))).unwrap_or_default();
                let in_ci = (cond.contains("\"CI\"") || cond.contains("\"GITHUB_ACTIONS\"")) && (cond.contains("!=\"\"") || cond.contains("==\"true\"") || cond.contains("==\"1\""));
                (in_ci && (block.contains("os.Exit(0)") || block.contains("return"))).then_some("`TestMain` now exits before `m.Run()` in CI, so no test of this package runs there")
            } else {
                None
            };
            if let Some(why) = why {
                out.push((format!("exit|{t}"), lang::line(st), snippet(st, src), why.to_string()));
            }
        }
    }
    Some(out)
}

fn go_test_main(f: &FileChange, before: Option<&str>, after: &str, report: &mut Report) {
    if !after.contains("TestMain") || before == Some(after) {
        return;
    }
    let Some(now) = test_main(after) else { return };
    if now.is_empty() {
        return;
    }
    let old: HashSet<String> = match before.filter(|b| b.contains("TestMain")) {
        Some(b) => match test_main(b) {
            Some(o) => o.into_iter().map(|(k, ..)| k).collect(),
            None => return,
        },
        None => HashSet::new(),
    };
    for (_, line, t, why) in now.into_iter().filter(|(k, ..)| !old.contains(k)) {
        report.push(Item {
            rule: Rule::RiskySetup,
            file: f.path.clone(),
            line,
            test: "TestMain".to_string(),
            before_line: None,
            before: String::new(),
            after_line: Some(line),
            after: t,
            why,
        });
    }
}

/// Report what the change newly does.
pub fn check(cs: &ChangeSet, report: &mut Report) {
    let text_of = |side: &Option<Vec<u8>>| side.as_deref().and_then(decode);
    let mut setups = Vec::new();
    for f in &cs.files {
        if file_name(&f.path) == "conftest.py" {
            setups.push((f, text_of(&f.before), text_of(&f.after)));
            continue;
        }
        if !is_test_file(&f.path) {
            continue;
        }
        let Some(lang) = lang_of(&f.path) else { continue };
        match lang {
            Lang::Go => {
                if let Some(a) = text_of(&f.after) {
                    go_test_main(f, text_of(&f.before).as_deref(), &a, report);
                }
            }
            Lang::Js | Lang::Ts | Lang::Tsx | Lang::Py => {
                // A new test file brings its own settings; a deleted one is `deleted-test`.
                let (Some(b), Some(a)) = (text_of(&f.before), text_of(&f.after)) else { continue };
                let py = lang.is_py();
                let words = if py { PY_WORDS } else { JS_WORDS };
                if a == b || signals(&a, words, !py) == signals(&b, words, !py) {
                    continue;
                }
                if let (Some(before), Some(after)) = (limits(lang, &b), limits(lang, &a)) {
                    compare(&f.path, py, &before, &after, report);
                }
            }
            _ => {}
        }
    }
    conftests(&setups, report);
}
