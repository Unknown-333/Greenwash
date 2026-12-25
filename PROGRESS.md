# Progress (temporary: not for main)

Last updated: 2026-12-25, after the v0.3.0 release.

## Rules for whoever continues

- **Credits:** stop at the owner's Kiro plan credit limit; overage costs $0.04 per credit. `kirocrew usage` shows what was spent (not the plan limit). Use no subagents unless the owner gives a number of credits.
- **Git:** never push to `main`. Push `dev` or feature branches with `git push origin <branch>`, as a command on its own. Reach `main` through a PR, merged with `--match-head-commit` after all checks pass.
- **Fixtures and tests:** never read `fixtures/heldout`, never edit `fixtures/`, never weaken or delete a test.
- **Build:** set `$env:CARGO_TARGET_DIR = "$PWD\target"` before cargo.
- **Release:** bump `Cargo.toml`, merge the PR, tag the merge commit, `git push origin vX.Y.Z`. `release.yml` publishes only when all 8 files are attached.

## State

v0.3.0 is released (`main` = `e417f71`). 437 tests pass, clippy clean, dev fixtures 30/30 caught and 0/30 false alarms. The 800 JS/Python history commits give the same result as v0.2.0.

## Plan, in order

1. **Missed cheats** (from the v0.2.0 review, all small):
   - A readable base table rewritten as computed code drops rows silently (`[...].slice(0,1)`, `.filter(...)`, `[...][:1]`, `del CASES[1:]`).
   - A row replaced by a copy of another row only warns; it should be `deleted-test`.
   - node:test options from a variable or spread are not read; `const self = this; self.skip()`; a `break` before the asserts in a loop; `void expect(x).to.equal(1);`.
2. **Config:** a broken `.greenwash.toml` in the base fails every PR, even the fix (warn and check every file, and fail the PR that breaks it). `**` globs take exponential time.
3. **Agents:** strip comments in `.gemini/settings.json`; also double U+2018 to U+201B in Cursor's Windows quoting; use that form for Gemini on Windows; `CLAUDE_PROJECT_DIR` should not beat `cwd` for Codex and Copilot.
4. **Report and Action:** SARIF `startColumn`/`endLine`/`endColumn`; escape bidi characters; `fail-on-findings` without regard to case; write `exit-code=2` when `greenwash --version` fails.
5. **Java:** read helpers, base classes and `@MethodSource` providers from other changed files, then re-run commons-lang (40 of 100 flagged today) and gson.
6. **Later:** live-test one agent hook with the owner; Kiro hooks once documented; crates.io (needs the owner's token); Homebrew and Scoop.

## Local only

`.work/` (sweep scripts `history.py`, `count.py`, `real.py`, baselines `v020-*.json`) and `research/` (repo clones) are on the owner's PC.
