# Progress (temporary: delete in the release PR)

Last updated: 2026-12-25, paused at the owner's request until the Kiro credit limit resets.

## Rules for whoever continues

- **Credits:** stop at the owner's Kiro plan credit limit; overage costs $0.04 per credit. Ask the owner how many credits you may use before starting, and spawn no subagents until then.
- **Git:** never push to `main`. Push `dev` or feature branches with `git push origin <branch>`, run as a command on its own. Changes reach `main` through a PR, merged with `gh pr merge N --repo Unknown-333/Greenwash --merge --match-head-commit <sha>` after all checks pass.
- **Fixtures and tests:** never read `fixtures/heldout`, never edit `fixtures/`, and never weaken, skip or delete a test to make numbers pass.
- **Build:** before cargo, set `$env:CARGO_TARGET_DIR = "$PWD\target"`; the machine default `C:\t` is shared.
- **Gate:** `cargo test --locked`, `cargo clippy --all-targets --locked -- -D warnings`, and `target\debug\greenwash.exe fixtures fixtures\dev`, which must give 30/30 caught, 0/30 false alarms and 60/60 warnings.
- **Local only:** `.work/` and `research/` are git-ignored and exist only on the owner's PC. They hold sweep scripts, baselines and review notes. Everything needed to continue is in this file.

## State

| What | Where |
|---|---|
| Released | v0.1.0, v0.1.1, v0.2.0 (latest, 8 binaries each). `main` = `1570af2` = v0.2.0 |
| Ready for v0.3.0 | `dev` = `4139c71`. Go, Rust and Java (preview) support; two missed-cheat fixes; safer release workflow; docs; version still `0.2.0` in Cargo.toml |
| Unverified | `feat/robust` = `a06017a`. Depth cap (deeper than 5,000 levels gives `unparsed-file`, not a stack overflow), 6 speed fixes, and a fuzz harness in `scripts/`. Its helper timed out without a report |

Gate on `dev` `4139c71`: 429 tests pass, clippy clean, dev fixtures 30/30 caught, 0/30 false alarms, 60/60 warnings.

### Done so far

- **Engine:**
  - Jest, Vitest, Mocha + Chai, `node:test`, pytest and unittest.
  - Go: `go test` and testify.
  - Rust: `cargo test`, the `assert*!` family, rstest, test-case and proptest.
  - Java (preview): JUnit 3/4/5, AssertJ, Truth, Hamcrest and Mockito.
  - Parameter tables row by row, including `as const`, stacked `parametrize` and literal loops.
  - Newer TypeScript syntax is re-read with the unreadable parts blanked out.
- **Integrations:**
  - Claude Code hooks, plus `init --agent codex|copilot|cursor|devin|gemini`.
  - GitHub Action with annotations, a job summary and the `greenwash-allow` label.
  - pre-commit hooks running `check --staged`.
  - `install.sh` and `install.ps1`.
  - `.greenwash.toml` `ignore` list, read from the base revision.
  - Output formats `--format sarif|markdown` and `--summary <file>`.
- **Measured** on the last 100 test-touching commits of 8 JS/Python repos (v0.2.0 rules):
  - 78 of 800 commits flagged.
  - All 11 known real weakenings caught, plus requests `071796d83f`.
  - Median 0.2 s per check.
  - Held-out set, scored once on the frozen v0.1 rules: 20/20 caught, 1/20 false alarms.
- **Measured on new languages** (100 commits each, after tuning):

| Repo | Flagged | Notes |
|---|---|---|
| testify (Go) | 8 | 1 real |
| cobra (Go) | 10 | 2 real |
| clap (Rust) | 1 | fair |
| serde_json (Rust) | 1 | fair |
| greenwash itself (Rust) | 0 | |
| gson (Java) | 9 | 2 real |
| commons-lang (Java) | 40 | almost all false alarms: helpers and base classes in other files are not read. This is why Java is a preview |

## Plan, in order

1. **Verify and merge `feat/robust`:**
   - Merge it into `dev`. Expect conflicts in `src/analyze.rs`, `src/extract_js.rs` and `src/extract_py.rs`, because the branch is based on `1570af2`.
   - Run the gate, then re-run the 8-repo sweep and compare with v0.2.0: flagged vue 2, requests 10, flask 21, date-fns 7, jest 13, vitest 11, pytest 9, django 5; 11/11 real weakenings caught.
   - Drop any commit that changes results without a reason.
2. **Release v0.3.0:**
   - Bump `Cargo.toml` to `0.3.0` and run `cargo build` to update `Cargo.lock`.
   - Delete this file.
   - Open a PR from `dev` to `main`, wait for all checks, then merge pinned to the head commit.
   - Tag the merge commit: `git tag -a v0.3.0 <sha> -m "greenwash v0.3.0"`, then `git push origin v0.3.0`.
   - `release.yml` builds into a draft, attaches the 8 files, and then publishes the release. Check that the release has 8 files.
   - Run `gh workflow run action-test.yml --repo Unknown-333/Greenwash --ref main -f version=latest` and check that it passes.
3. **Fix the remaining v0.2.0 review findings.** All are real, small and independent:
   - **Engine, missed cheats:**
     - A readable base table rewritten as computed code drops rows silently: `test.each([...].slice(0,1))`, `.filter(...)`, `parametrize(..., [...][:1])`, `del CASES[1:]`. When the base table is readable and the new one is not, report the base rows.
     - A row replaced by a copy of another row only gives a warning (`[[1,2],[2,3]]` → `[[1,2],[1,2]]`, also with stacked parametrize). It should be `deleted-test`.
     - node:test options from a variable or a spread are not read: `const o = { skip: true }; test('x', o, fn)`.
     - `const self = this; self.skip()` is not seen as a skip.
     - A `break` before the asserts in a loop is not seen, in JS and Python.
     - `void expect(v()).to.equal(1);` is not reported.
   - **Config:**
     - A broken `.greenwash.toml` in the base fails every PR, even the one that fixes it. For `check`, warn and check every file, as the Stop hook does. Also validate the changed side's config, so the PR that breaks it fails.
     - `**` globs take exponential time (8 × `**` takes 175 s). Collapse repeated `**` and memoize the match.
   - **Agents:**
     - `init --agent gemini` refuses a `.gemini/settings.json` with comments, although Gemini strips comments. Strip them before parsing.
     - Cursor quoting on Windows must also double the quote characters U+2018 to U+201B.
     - Gemini on Windows runs hooks through PowerShell, so use the Cursor `& '…'` form instead of refusing.
     - `CLAUDE_PROJECT_DIR` should not win over the input `cwd` for Codex and Copilot.
   - **Report:**
     - SARIF regions: add `startColumn`, `endLine` and `endColumn`.
     - Escape bidi and format characters (U+202E, U+2066 to U+2069) in the text, annotation and markdown output.
     - Markdown: a `|` after an odd number of backslashes gains one extra backslash.
   - **Action:**
     - Compare `fail-on-findings` without regard to case.
     - Write `exit-code=2` when `greenwash --version` fails.
     - Document that `pull_request_target` checks the base, so the result is always clean.
4. **Java noise:** read helpers, base classes and `@MethodSource` providers from the other changed files of the same change. Then re-run commons-lang and gson. Remove "preview" only if commons-lang drops a lot.
5. **Ideas after that:** live-test one agent hook with the owner, test Kiro hooks once their docs define the Stop input and output, publish to crates.io (needs the owner's token), and add Homebrew and Scoop packages.

## Commands

```powershell
# Sweep (local only): python .work\history.py <repo> <greenwash.exe> <out.json> 100
# Count:  python .work\count.py <folder with vue.json requests.json flask.json datefns.json jest.json vitest.json pytest.json django.json>
# Real:   python .work\real.py <same folder>   # must print 11/11
# Repos:  research\{vue-core,requests,flask,date-fns,clap,serde_json,gson,commons-lang,...}, .work\sweep\repos\{jest,vitest,pytest,django}
```
