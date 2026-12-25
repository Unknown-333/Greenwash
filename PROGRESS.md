# Progress (temporary: not for main)

Last updated: 2026-12-25, after the v0.3.1 release.

## Rules

- Stop at the owner's Kiro credit limit (overage costs $0.04 per credit). `kirocrew usage` shows spend, not the limit. No subagents without a number from the owner.
- Never push to `main`. `git push origin dev` alone; PR; merge with `--match-head-commit`; tag the merge commit and push the tag (release.yml publishes when all 8 files are attached).
- Never read `fixtures/heldout`, edit `fixtures/`, or weaken a test. Set `$env:CARGO_TARGET_DIR = "$PWD\target"`.

## State

v0.3.1 released. 446 tests, clippy clean, dev fixtures 30/30 and 0/30; 800 history commits same as v0.2.0.

## Next, in order

1. Ask the owner what greenwash found on their own project and on launch feedback (drafts in `.work/launch.md`). Fix real reports first.
2. Java: read helpers, base classes and providers in other changed files; re-run commons-lang (40 of 100 flagged) and gson.
3. Small: a `break` before asserts in a loop is not seen; `disabled-test` before/after show the `def` line, not the marker; SARIF `endLine`/columns; `CLAUDE_PROJECT_DIR` beats `cwd` for Codex and Copilot.
4. Publishing that needs the owner: crates.io token; GitHub Marketplace checkbox on the release page.
5. Later: Homebrew and Scoop; a live test of one agent hook with the owner.
