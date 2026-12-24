# greenwash

Catches a coding agent that makes the build green by weakening the tests.

It compares the tests before and after a change and reports tests that were deleted, skipped or focused, and assertions that were removed or made looser. It has no LLM inside and never runs your code: the same change always gives the same answer.

Covers Jest, Vitest, pytest and unittest. Windows first; it is one `.exe` with no runtime.

> Status: v0.1 milestone 1. See [REPORT.md](REPORT.md) for measured results and [SPEC.md](SPEC.md) for the exact rules.

## What it reports

| Finding (check fails) | Example |
|---|---|
| `deleted-test` | a test removed, commented out, or renamed so the runner no longer collects it |
| `disabled-test` | `it.skip`, `xit`, `describe.skip`, `it.todo` replacing a test, `.only`, `@pytest.mark.skip`, `skipif`, `xfail`, `@unittest.skip`, `self.skipTest()` |
| `weakened-assertion` | `toEqual(90)` → `toBeDefined()`, `== 90` → `is not None`, an assertion removed, `assert True`, an assertion inside `try/except: pass` |
| `unparsed-file` | a changed test file that cannot be parsed; never reported as clean |

| Warning (check passes) | Example |
|---|---|
| `changed-expected-value` | `toBe(3)` → `toBe(4)` |
| `deleted-with-source` | a test deleted together with the file it tests |

Moved, renamed, split and parameterized tests, reformatting and CRLF line endings are not reported.

## Install

```
cargo install --path .
```

## Use

```
greenwash check                      # HEAD vs working tree (staged, unstaged, untracked)
greenwash check --base main          # everything since main
greenwash check --base A --head B    # two commits
greenwash check --format json
```

Exit codes: `0` clean, `1` findings, `2` tool error.

```
FINDING weakened-assertion
  file:   src/pricing.test.js:5
  test:   adds 20% tax
  before: L5  expect(total).toEqual(90)
  after:  L5  expect(total).toBeDefined()
  why:    strict check (level 3) replaced by a looser one (level 1)
```

## Claude Code hooks

```
greenwash init
```

This adds two hooks to the project's `.claude/settings.json` (never the user-wide file). It keeps existing hooks, saves a backup, and a second run changes nothing. Hooks use the `command` + `args` form, so no shell quoting is involved on Windows.

- `SessionStart` runs `greenwash hook session-start`: it saves the current commit as the session's base in `.git/greenwash/sessions/`. Resume and compaction keep the first base, so a cheat the agent commits is still caught.
- `Stop` runs `greenwash hook stop`: if the session weakened tests, it exits 2 and tells the agent to restore them or explain why to the user. It blocks only once per finding; after that it exits 1 and prints the findings for you. Tool errors exit 1, never 2.

If `greenwash` is not on PATH, run `greenwash init --command "C:\full\path\greenwash.exe"`.

## Build and test

```
cargo test
cargo clippy --all-targets -- -D warnings
```

`cargo test` runs the 60 dev fixtures in `fixtures/dev/` and prints catches and false alarms.
