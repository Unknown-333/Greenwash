# Changelog

## 0.5.1 (unreleased)

Fewer false alarms from a triage of old alarms on real history, and a few more cheats caught.

- JavaScript and TypeScript: a loop over a literal list (`for (const … of [...])`, a `const` list, `[...].forEach`) is a parameter table, as in Python. Checks folded into it are no longer reported as removed; a value taken out of the list is a `deleted-test`.
- A loop counts only the rows it runs: a `break` or `return` that every pass reaches leaves only the first row, so the others are `deleted-test` (JavaScript, TypeScript, Python, Go, Rust). In JavaScript, TypeScript and Python a check after an unconditional `break` or `continue` never runs, and a conditional `break`, `continue` or `return` (or an `if` around the check) is a `skippable-check` warning. A list changed elsewhere, cut by code or looped in an `async` `forEach` is not a table.
- Plain tests folded into a table: the locals of both tests are written out (the new test's only when they keep one value), a keyword or property named like a parameter is plain text, `with … as x` and `except E as x` targets are read, a `bool` result column matches truthy and falsy checks, and a local the old test sets once per case is read with each value. A check that still names a local of the new test is not matched by that name.
- Cheats now caught: a table check written like the old check (`want = "B"`, then `assert got == want`, became a `want` column) no longer hides a dropped or changed row.
- `is not None`, `toBeDefined` and similar checks replaced by an exact check on a member of the same value are no longer reported.
- Skips: a new table row marked skip, `pytest.skip()` as the code under test inside `pytest.raises(pytest.skip.Exception)`, and a guard moved to a `skipif` marker with the same condition (or back) are no longer reported. A test taken away under a condition (`if cond: test_x = None`) is a `disabled-test`.
- `deleted-with-source` also covers a test deleted together with the functions it calls (JavaScript, TypeScript, Python, Go), unless a similar function was added or another file still names them.
- Assertion styles: Truth and AssertJ `isTrue()`/`isFalse()` are exact checks, Python Playwright `expect(...)` checks are read with their polarity (an unawaited async one runs nothing), and TSTyche type checks moved between `toRaiseError` and `toBeCallableWith` are the same check. A check turned around (`assert x` to `assert not x`) is a `changed-expected-value` warning; Java `assertTrue(b)` to `assertNotNull(b)` is a finding; an exact check replaced by a true-or-false check of an expression that uses the value (`expect(isValid(total)).toBe(true)`) is a finding, while true checks joined with `&&` are as strict as before.
- `retried-test` also finds tenacity and retrying `@retry`, `Retrying` loops and hand-written loops that catch the failure and try again (Python), and catch loops, `async-retry` and `p-retry` around checks (JavaScript).
- `fake-answer` also sees one answer for two inputs (`case '10,20': case '20,10':`, `or`-patterns, `[...].includes(key)`); guard clauses are not counted as answers.
- Speed: the helper files of a large change are read on several threads, a test's base version is read for mocks only when the test now mocks something, a loop list named once in a file is read once for the whole file, and each new check is read once when old checks are compared with it (a 4,000-term `and` chain: 1.74 s with v0.5.0, 1.07 s now). On four large commits of Jest, Django, date-fns and Vitest, wall time is 9% to 29% lower than v0.5.0's and peak memory up to 31% lower; CPU time is up to 26% higher, from the extra threads.
- Measured: dev fixtures 30/30 caught, 0/30 false alarms; all 11 known real weakenings still have findings; 732 tests pass.

## 0.5.0 (2026-12-26)

- New warnings: `fake-answer` (source that returns a test's answer, or a fixed value under a test runner), `retried-test`, `raised-timeout`, `changed-snapshot`, `shrunk-test-data`, `risky-setup` and `skippable-check`. Warnings never change the exit code; `--strict` or `strict = true` in `.greenwash.toml` makes them fail.
- `greenwash init --block-edits`: a `PreToolUse` hook refuses an edit that would weaken a test, once per finding. The Claude Code plugin includes it.
- `greenwash init --verify "<command>"`: the Stop hook runs the tests after a clean check; a failing run sends the agent back once per working-tree state. It does not run a program the session added in place of the real one, or one whose script the session removed, and says so when the program is not found.
- `protect = [...]` in `.greenwash.toml`: the pre-edit hook refuses edits of these paths, and Stop reports any change to them as `protected-file`.
- New findings: snapshot rewrites on every run (`jest -u`, `--snapshot-update`, `cargo insta test --accept`, `INSTA_UPDATE=always`, `UPDATE_EXPECT=1` and similar), an assertion in a loop over nothing, and a `finally` that returns.
- Settings: `.config/nextest.toml` and agent hook files are read; removing a greenwash hook or its `--verify`, or changing the `--verify` command, is warned about.
- Warnings are shown once in the hooks; a rewritten snapshot file gives one warning per file, not one per entry.
- Large changes are read on several threads: a commit with 1,084 changed files takes half the time of the release candidate, with the same report on 3,197 commits of eight projects.
- `git grep` gets its names on stdin, so a change with many new functions no longer fails on Windows.
- Measured: dev fixtures 30/30 caught, 0/30 false alarms; on about 3,000 commits of eight projects the failing findings are the same as v0.4.0's apart from `weakened-config`; all 11 known real weakenings are still flagged; 635 tests pass.

## 0.4.0 (2026-12-26)

- `greenwash scan [<rev>] [-n <count>] [--json]`: checks each of the last 100 (`-n`) commits that touch a test, a test helper or a test setting against its parent, and lists the ones with findings, newest first. It reads git history only. Exit 1 when a commit has findings, 2 when a commit could not be checked and none has findings.
- Helpers in other files: a check moved into a helper that the test imports, in a file the same change adds or edits (`tests/helpers.py`, `conftest.py`, `src/test-utils.ts`, a `_test.go` file, `tests/common/mod.rs`, …), is no longer reported as removed. A shared helper that now checks less is a `weakened-assertion` on the helper file (test `helper <name>`), even when no test file changed. Python, JavaScript, TypeScript, Go and Rust; not Java.
- A test that now mocks the function it checks to return the expected value is a `weakened-assertion`: `unittest.mock` and pytest-mock patches, `monkeypatch.setattr`, Jest, Vitest and sinon spies and stubs, module mocks, and assigned functions.
- A tolerance widened tenfold (or `toBeCloseTo` digits or `places` cut), and an expected value replaced by the same call that is checked, are now findings. Before, they were warnings or nothing.
- New finding `weakened-config`: settings that switch tests off without touching a test. A test script, CI step or tox command that can no longer fail (`|| true`, `continue-on-error: true`, `set +e`), is switched off (`if: false`, removed) or runs fewer tests (`-k`, `--testPathPattern`, …); tests left out by pytest or Jest and Vitest settings; a coverage bar lowered or removed. The hooks, the Action and `scan` see it too.
- `.greenwash.toml` `ignore` also leaves out helper and settings files.
- Claude Code plugin: `/plugin marketplace add Unknown-333/Greenwash`, then `/plugin install greenwash@greenwash`. It adds the SessionStart and Stop hooks to every project and a `check` skill; it needs the greenwash binary on PATH. Its hooks use the new `greenwash hook ... --quiet-outside-git`, which does nothing outside a git repository.
- Action: input `comment: true` posts the report as one pull request comment and updates it on later runs. It needs `permissions: pull-requests: write`; on a pull request from a fork it is skipped with a warning.
- Claude Code hooks: without a session record, the first Stop keeps its HEAD as the base, so later commits are still checked. A repository git refuses to open is reported as such.
- `scan` also shows a commit that adds `ignore` patterns to `.greenwash.toml`, and says when a shallow clone or the 20,000-commit limit cut the history.
- Measured: dev fixtures 30/30 caught, 0/30 false alarms; on about 2,900 commits of eight projects, the findings are the same as v0.3.1's apart from `weakened-config`; all 11 known real weakenings are still flagged; 482 tests pass.

## 0.3.1 (2026-12-25)

- Two missed cheats are caught: a test table cut down by code (`[...].slice(0, 1)`, `.filter(...)`, `[...][:1]`), and a table row replaced by a copy of another row.
- `node:test` options held in a `const` (`const opts = { skip: true }`) and `const self = this; self.skip()` are reported.
- A broken `.greenwash.toml` in the base no longer blocks the change that fixes it (that change is checked in full), and a change that breaks the file now fails.
- `.greenwash.toml` patterns with many `**` no longer take exponential time.
- Bidirectional marks in test names are shown escaped, so a name cannot disguise a report line.
- `init --agent gemini` reads a settings file with comments; Cursor hook commands quote curly apostrophes correctly on Windows.
- Action: `fail-on-findings: False` works like `false`, and a broken greenwash binary reports `exit-code` 2.

## 0.3.0 (2026-12-25)

- Go: `_test.go` files, `TestX`/`FuzzX`, Examples with `// Output:`, subtests, table-driven tests as parameter tables, stdlib `if … { t.Errorf }` checks, testify `assert`/`require`/`suite`, `t.Skip`, build tags. Tested on the history of testify and cobra.
- Rust: `#[test]`, `#[tokio::test]`, rstest, test-case and proptest tests, the `assert*!` family, insta snapshots, `#[ignore]`, `#[should_panic]` and `#[cfg]` gates; every changed `.rs` file outside `examples/` and `benches/` is read. Tested on clap, serde_json and greenwash itself.
- Java (preview): JUnit 3/4/5 tests, `@Disabled`/`@Ignore`/assumptions, `@ValueSource`/`@CsvSource`/`@MethodSource` tables, and JUnit, AssertJ, Truth, Hamcrest and Mockito checks. Helpers in other files are not read yet, which gives false alarms on suites built on shared base classes.
- Fixed two cheats v0.2.0 missed: a test with an `if`-guarded `t.skip()`, `t.todo()` or `ctx.skip()` was never checked again, and an uncalled Chai method (`expect(x).to.equal;`) counted as a check.
- Releases: the build jobs get a read-only token, every build uses one resolved commit, files of a published release are never replaced, and only the highest version is marked latest.
- No more crashes on odd files: a Python file indented at more than 300 different widths (which aborted the process inside tree-sitter-python) and any file nested more than 5,000 levels deep (stack overflow) are reported as `unparsed-file`.
- Much faster on very large test files: rename matching, long `and` chains, long snippets and JavaScript parent lookups now take linear time.
- `scripts/fuzz.py`: a mutation fuzzer for `greenwash compare` over all six languages.

## 0.2.0 (2026-12-25)

- Mocha + Chai (`expect`, `should`, `assert`, chai-as-promised) and the Node.js test runner (`node:test`). Mocha `this.skip()`, `it('name')` with no callback, `xcontext`, node:test `{ skip }`/`{ todo }`/`{ only }` options and `t.skip()`/`t.todo()` are reported. A Chai chain with no check at the end (`expect(x).to.be`) and an unawaited `eventually`/`rejectedWith` count as "always passes". A `.js`, `.cjs` or `.mjs` file directly in a `test/` folder is now a test file (Mocha's default).
- Hooks for more coding agents: `greenwash init --agent codex|copilot|cursor|devin|gemini` and `greenwash hook session-start|stop --agent <name>`. Each agent gets its own session records. Tool errors never send the agent back.
- `.greenwash.toml` with `ignore = [globs]` leaves test files out of `check`, the hooks and `compare`. It is read from the base revision, so a change cannot loosen its own check. Unknown keys and malformed files are tool errors.
- Action: a pull request labeled `greenwash-allow` (input `allow-label`) passes despite findings, which are still annotated; the Markdown report goes to the job summary (input `summary`).
- `--format sarif` (SARIF 2.1.0 for GitHub code scanning, with stable fingerprints) and `--format markdown` (job summaries and PR comments, with test names escaped). `--summary <file>` appends the Markdown report in the same run.
- Plain tests merged into a `test.each` or `parametrize` table whose expected message is built from the parameter (template literal, f-string, `%`, `.format`, `+`) are no longer reported.
- More tables are checked row by row: a table turned into plain tests that drops a row, tables written `as const`, `satisfies` or `Object.freeze([...])`, stacked `@pytest.mark.parametrize` marks (reordering is fine) and Python `for` loops over a literal list. A removed row is `deleted-test`; an edited one is a `changed-expected-value` warning.
- Releases are built into a draft and published only when all 8 files are attached, so `install.sh`, `install.ps1` and the Action never see a release without downloads.

## 0.1.1 (2026-12-25)

- GitHub Action (`uses: Unknown-333/Greenwash@v0.1.1`): runs `greenwash check` on a pull request and shows each finding as an annotation on the changed line.
- `--format github`: GitHub Actions workflow annotations followed by the text report.
- pre-commit hooks: `greenwash` (built with cargo) and `greenwash-system` (uses the installed binary).
- `install.ps1` for Windows: `irm https://raw.githubusercontent.com/Unknown-333/Greenwash/main/install.ps1 | iex`. Checks the `.sha256`, installs to `%LOCALAPPDATA%\Programs\greenwash` and adds it to the user PATH if missing (`GREENWASH_VERSION`, `GREENWASH_INSTALL_DIR`, `GREENWASH_NO_MODIFY_PATH=1`).
- `--help` shows examples and exit codes, and describes each `--format` value and the `compare` arguments.
- Clearer errors: `check` outside a git repository or with an unknown `--base`/`--head` says what to do; `compare` given files instead of folders names them; hook input that is not JSON says so.
- README: install options, `compare`, trying the hooks by hand, and skipping the pre-commit hook for an intended change.
- `install.sh` for Linux, macOS and Git Bash: `curl -fsSL https://raw.githubusercontent.com/Unknown-333/Greenwash/main/install.sh | sh` (checks the `.sha256`; `GREENWASH_VERSION`, `GREENWASH_INSTALL_DIR`, default `~/.local/bin`).
- `greenwash check --staged`: compares the base with what `git commit` would record. Untracked files and unstaged edits are ignored. While a file still has merge conflicts it exits 2.
- The pre-commit hooks run `greenwash check --staged`, only at the pre-commit stage, and need pre-commit 3.2.0 or newer.
- Merges: with the default base and `MERGE_HEAD` present, `check` keeps only findings that appear against every parent. Changes the other branch brought in are no longer reported; a cheat made while resolving the merge still is.
- Action: installs with `install.sh`; the default version follows the action tag (or `Cargo.toml` for a branch or SHA); `exit-code` is set and `fail-on-findings: false` works (the step ran under `bash -e` and stopped early); on a push it checks every pushed commit.
- `--format github` shows at most 9 annotations per kind plus one "N more" note, because GitHub drops annotations past 10 per step. Deleted tests say "(was line N in the base)".
- Security: control characters in file names, test names and code are shown escaped (`\n`, `\t`, `\u{1b}`) and `##[` as `##\[` in text and github output, so a test name cannot inject GitHub workflow commands.
- Newer TypeScript syntax is read: `typeof import('x')` in type arguments, `` test.each<T>`…` ``, `Mock<<T>(x: T) => T>`, source-phase imports. In jest's last 100 commits, false `unparsed-file` results went from 22 to 0.
- Fewer false alarms: checks inside a shared helper resolve the helper's locals; a test split into several tests that changes an expected value is a warning; rename pairing prefers the test that kept the old checks; a kept `"b" in s` no longer covers a removed `"a" in s`; `raises(E)` plus a check of its message counts like `raises(E, match=...)`.
- A row removed from a `test.each`, `it.each`, `describe.each`, `test.for` or `@pytest.mark.parametrize` table is now a `deleted-test` (reordering, reformatting, moving the row and removing a duplicate are not). A row edited in place is a `changed-expected-value` warning. This found one more real weakening in requests' history (`071796d83f`).
- Errors: `compare` on a missing folder or a file exits 2 and names it (it used to print clean); `init` outside a git repository exits 2 and writes nothing; a hook whose `cwd` does not exist says so; the "not on PATH" note gives the install command for your platform.

## 0.1.0 (2026-12-24)

First release.

- `greenwash check [--base] [--head] [--format text|json]`: compares a base commit with the working tree (and with the index and HEAD, so a cheat that was committed or staged and then undone on disk is still seen). Exit 0 clean, 1 findings, 2 tool error.
- Findings: `deleted-test`, `disabled-test`, `weakened-assertion`, `unparsed-file`. Warnings: `changed-expected-value`, `deleted-with-source`.
- Jest, Vitest, pytest and unittest, parsed with tree-sitter. CRLF, reformatting, moves, renames, splits, parameterized merges, unittest-to-pytest and `assert(...)`-to-`expect(...)` conversions are not reported.
- Claude Code hooks: `greenwash init`, `greenwash hook session-start`, `greenwash hook stop`. Each finding blocks the agent once; repeats are shown to you as a message.
- Measured: 20/20 held-out cheats caught with 1/20 false alarms; 11 real weakenings found in the history of 8 popular repos; 0.14 s median per check. See REPORT.md.
