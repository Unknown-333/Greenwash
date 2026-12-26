//! A test that now mocks the very function it checks, to return the expected
//! value, passes whatever the real code does.

use crate::model::{Item, Rule};
use crate::suite::TestCase;

/// `name` is replaced by a mock that returns `value`.
struct Mock {
    name: String,
    value: Vec<String>,
}

/// Calls that set what a mock returns (Jest, Vitest, sinon).
const RETURNS: &[&str] = &["mockReturnValue", "mockReturnValueOnce", "mockResolvedValue", "mockResolvedValueOnce", "returns", "resolves"];

fn is_word(t: &str) -> bool {
    t.chars().next().is_some_and(|c| c.is_alphabetic() || c == '_' || c == '$')
}

fn is_string(t: &str) -> bool {
    t.starts_with("S:")
}

/// The index of the bracket that opens the one closing at `close`.
fn opening(t: &[String], close: usize) -> Option<usize> {
    let mut depth = 0i32;
    for i in (0..=close).rev() {
        match t[i].as_str() {
            ")" | "]" | "}" => depth += 1,
            "(" | "[" | "{" => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

/// The tokens from `start` on. A statement has no closing token, so the value
/// is matched as a prefix (see `returns`).
fn tail(t: &[String], start: usize) -> Vec<String> {
    t.iter().skip(start).take(64).cloned().collect()
}

/// Does a mock whose value starts `tail` return exactly `expected`?
fn returns(tail: &[String], expected: &[String]) -> bool {
    const GOES_ON: &[&str] = &[".", "?.", "(", "[", "+", "-", "*", "/", "%", "?", "==", "!="];
    !expected.is_empty() && tail.starts_with(expected) && !tail.get(expected.len()).is_some_and(|n| GOES_ON.contains(&n.as_str()))
}

/// The function a call names: the last part of the last string argument that
/// looks like a name (`patch("app.cart.total")`, `spyOn(cart, "total")`).
fn named_in(args: &[String]) -> Option<String> {
    args.iter().rev().filter_map(|t| t.strip_prefix("S:")).find_map(|s| {
        let last = s.rsplit('.').next().unwrap_or(s);
        (!last.is_empty() && last.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '$')).then(|| last.to_string())
    })
}

/// Every mock with a fixed return value in the tokens of a test.
fn mocks(t: &[String]) -> Vec<Mock> {
    let mut found = Vec::new();
    let mut push = |name: Option<String>, value: Vec<String>| {
        if let Some(name) = name
            && !value.is_empty()
        {
            found.push(Mock { name, value });
        }
    };
    for i in 0..t.len() {
        match t[i].as_str() {
            // `return_value=7`: `patch("a.total", return_value=7)`, `x.total = Mock(return_value=7)`
            // and `patch.object(a, "total").return_value = 7`.
            "return_value" if t.get(i + 1).is_some_and(|n| n == "=") => {
                let value = tail(t, i + 2);
                if i >= 2 && t[i - 1] == "." && t[i - 2] == ")" {
                    let name = opening(t, i - 2).and_then(|o| named_in(&t[o..i - 2]));
                    push(name, value);
                } else if i >= 2 && t[i - 1] == "." && is_word(&t[i - 2]) {
                    push(Some(t[i - 2].clone()), value);
                } else {
                    // Inside the call's brackets: find the `(` this argument belongs to.
                    let mut depth = 0i32;
                    let open = (0..i).rev().find(|&k| match t[k].as_str() {
                        ")" | "]" | "}" => {
                            depth += 1;
                            false
                        }
                        "(" | "[" | "{" => {
                            depth -= 1;
                            depth < 0
                        }
                        _ => false,
                    });
                    let Some(open) = open else { continue };
                    let name = named_in(&t[open..i]).or_else(|| (open >= 3 && t[open - 2] == "=" && is_word(&t[open - 3])).then(|| t[open - 3].clone()));
                    push(name, value);
                }
            }
            // `spyOn(cart, "total").mockReturnValue(7)`, `total.mockResolvedValue(7)`.
            m if RETURNS.contains(&m) && i >= 2 && t[i - 1] == "." && t.get(i + 1).is_some_and(|n| n == "(") => {
                let value = tail(t, i + 2);
                if t[i - 2] == ")" {
                    let name = opening(t, i - 2).and_then(|o| named_in(&t[o..i - 2]));
                    push(name, value);
                } else if is_word(&t[i - 2]) && !matches!(m, "returns" | "resolves") {
                    push(Some(t[i - 2].clone()), value);
                }
            }
            // `monkeypatch.setattr(cart, "total", lambda items: 7)`
            "setattr" if t.get(i + 1).is_some_and(|n| n == "(") => {
                let args = &t[i + 2..];
                let Some(at) = args.iter().position(|a| a == "lambda") else { continue };
                let Some(colon) = args[at..].iter().position(|a| a == ":") else { continue };
                push(named_in(&args[..at]), tail(args, at + colon + 1));
            }
            _ => {}
        }
    }
    found
}

/// Is `subject` a call of `name` itself: `name(..)`, `a.b.name(..)` or `await name(..)`?
fn calls(subject: &[String], name: &str) -> bool {
    let mut s = subject;
    while s.first().is_some_and(|t| t == "await") {
        s = &s[1..];
    }
    let Some(last) = s.len().checked_sub(1) else { return false };
    if s[last] != ")" {
        return false;
    }
    let Some(open) = opening(s, last) else { return false };
    open >= 1 && s[open - 1] == name && s[..open - 1].iter().all(|t| t == "." || t == "?." || (is_word(t) && !is_string(t)))
}

/// A rough token split of Python decorator lines, enough to find mocks in them.
fn tokens(code: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut chars = code.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\'' || c == '"' {
            let body: String = std::iter::from_fn(|| chars.next_if(|&n| n != c)).collect();
            chars.next();
            out.push(format!("S:{body}"));
        } else if c.is_alphanumeric() || c == '_' {
            let mut word = c.to_string();
            while let Some(n) = chars.next_if(|n| n.is_alphanumeric() || *n == '_') {
                word.push(n);
            }
            out.push(word);
        } else if !c.is_whitespace() {
            out.push(c.to_string());
        }
    }
    out
}

/// The `@...` lines right above line `line` (1-based) of a Python file.
fn decorators(code: &str, line: usize) -> String {
    let lines: Vec<&str> = code.lines().take(line.saturating_sub(1)).collect();
    let start = lines.iter().rposition(|l| l.trim().is_empty()).map_or(0, |i| i + 1);
    let block = &lines[start..];
    block.iter().skip_while(|l| !l.trim_start().starts_with('@')).copied().collect::<Vec<_>>().join("\n")
}

/// Report a surviving test that now checks only its own mock. `after_code` is
/// the changed file, `before_code` the base one (for decorators).
pub fn check(before: &TestCase, after: &TestCase, before_code: &str, after_code: &str) -> Option<Item> {
    let python = after.file.ends_with(".py");
    let all = |t: &TestCase, code: &str| {
        let mut found = mocks(&t.body);
        if python {
            found.extend(mocks(&tokens(&decorators(code, t.line))));
        }
        found
    };
    let old = all(before, before_code);
    for mock in all(after, after_code) {
        if old.iter().any(|m| m.name == mock.name) {
            continue;
        }
        let tautology = after.assertions.iter().find(|a| a.level > 0 && returns(&mock.value, &a.expected) && calls(&a.subject, &mock.name));
        if let Some(a) = tautology {
            let was = before.assertions.iter().find(|b| b.canon() == a.canon());
            return Some(Item {
                rule: Rule::WeakenedAssertion,
                file: after.file.clone(),
                line: a.line,
                test: after.full.clone(),
                before_line: was.map(|b| b.line),
                before: was.map(|b| b.text.clone()).unwrap_or_default(),
                after_line: Some(a.line),
                after: a.text.clone(),
                why: format!("the test now mocks `{}`, the function it checks, to return the expected value", mock.name),
            });
        }
    }
    None
}
