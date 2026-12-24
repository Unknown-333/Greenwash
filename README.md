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

This adds two hooks to the project's `.claude/settings.json` (never the user-wide file). It keeps existing hooks, saves a backup before it changes the file, and a second identical run changes nothing. Hooks use the `command` + `args` form, so no shell quoting is involved on Windows.

If `greenwash` is not on PATH, run `greenwash init --command "C:\full\path\greenwash.exe"`. After a plain `init`, this updates the command of the greenwash hooks already in the file, in place, and says so.

- `SessionStart` runs `greenwash hook session-start`: it saves the current commit and the checkout's folder as the session's base. The record goes to `greenwash/sessions/` in the git dir that all worktrees share (`git rev-parse --git-common-dir`). Resume and compaction keep the first base, so a cheat the agent commits is still caught.
- `Stop` runs `greenwash hook stop`: it compares the base with the working tree of the checkout the session started in.

Both hooks find the repository from `CLAUDE_PROJECT_DIR`, then the `cwd` in the hook input, then their own working folder. Stop then prefers the checkout saved at SessionStart, so a `cd` or a move into another worktree of the same repository does not change what is checked.

| Stop result | Exit | Output |
|---|---|---|
| no findings | 0 | nothing |
| a finding not blocked before in this session | 2 | the findings on stderr, which Claude Code passes to the agent: restore the tests or tell the user why they changed |
| findings, all blocked before | 0 | one JSON object, `{"systemMessage": "…"}`, on stdout; Claude Code shows it to you |
| no findings, but the session base was lost or replaced | 0 | the same `systemMessage` object, saying so |
| tool error (bad hook input, no repository, git failure) | 1 | the error on stderr; never 2 |

- Each finding blocks once per session, also when `stop_hook_active` is true, so a cheat added while Claude continues after a block still blocks. The loop ends because a finding never blocks twice, and Claude Code itself ends the turn after 8 Stop-hook continuations in a row.
- If the session record is missing or cannot be read, Stop compares with HEAD and says that the session base is lost. A resume or compaction that finds no record starts a new base, and every Stop says so.
- If the record cannot be saved, Stop still exits 2 and adds the save error to stderr; those findings then block again on the next Stop.
- When stderr contains `No such file` or `can't open`, Stop also prints one line on stdout, because Claude Code reads exit 2 with a blank stdout and such text as a missing script.

## Build and test

```
cargo test
cargo clippy --all-targets -- -D warnings
```

`cargo test` runs the 60 dev fixtures in `fixtures/dev/` and prints catches and false alarms.
