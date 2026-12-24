# Progress (temporary, delete before the v0.1.1 release PR)

Last updated: 2026-12-24, before the PC was shut down.

## Where things are

- `main` = `57a3bbd`, released as v0.1.0 (4 binaries).
- `dev` = v0.1.1 work, not merged to main yet. It holds:
  - GitHub Action (`action.yml`) installing via `install.sh` (curl + sha256 check).
    action-test passes on Linux, Windows and macOS (run 51616885662).
  - `--format github`, pre-commit hooks, `install.sh`.
  - Merged `fix/js-parse` (newer TS syntax parses; jest false `unparsed-file` 22 -> 0).
  - Merged `fix/engine-r5` (flask helper locals, requests split test, better pairing).
  - Fix for a flaky CI test (`tool_errors_exit_1_never_2`: broken pipe when the
    child exits before reading stdin).
- Gate on merged dev: 141 tests pass, clippy clean, dev fixtures 30/30 caught, 0/30 false alarms.

## History sweep (100 commits per repo, flagged / findings)

| repo | r4 | r5 (merged dev) |
|---|---|---|
| vue | 2/3 | 2/3 |
| requests | 10/11 | 9/10 |
| flask | 22/57 | 21/54 |
| date-fns | 7/76 | 7/76 |
| jest | 25/60 | 14/38 |
| vitest | 10/20 | 10/20 |
| pytest | 9/38 | 9/38 |
| django | 5/6 | 5/6 |

All 11 real weakenings are still caught. Outputs: `.work/r5-*.json` (count with `python .work/count.py .work` after renaming, or point it at a folder of `<repo>.json`).

## Unfinished

1. Docs/usability helper was still running at shutdown. Its work is uncommitted in
   `.work/wt-docs` (branch `docs/usability`): `src/main.rs` help text and a new `install.ps1`.
   Check it, finish it, test `install.ps1` against v0.1.0, commit, merge into dev.
2. Review findings to fix (full text: `.work/review-v011.md`):
   - `check --staged` for the pre-commit hook (untracked files currently block commits).
   - Merge commits: report only findings present against both parents.
   - Escape CR/LF/control chars in the text report (workflow-command injection).
   - Cap annotations at 9 per severity plus an "N more" note (GitHub drops past 10).
   - Deleted-test annotations: say "(was line N in the base)".
   - Nits: README `version` default, `stages: [pre-commit]` and
     `minimum_pre_commit_version` in `.pre-commit-hooks.yaml`, README "needs Rust 1.88+".
3. Update SPEC.md / DECISIONS.md / CHANGELOG.md for the round 5 rule changes
   (split with changed values = warning; membership check on another member does not
   cover a removed one; `raises(E)` + message check = level 3). See `.work/result-engine-r5.md`.
4. Known gap: deleting a row from a `test.each` table is not reported (analyze.rs).
5. Then: PR dev -> main, wait for CI, merge with `--match-head-commit`,
   `gh release create v0.1.1`, check 8 assets, run action-test with `version=latest`.

## Rules to keep

- Push only `dev` or feature branches (`git push origin <branch>`), never main.
- Never read `fixtures/heldout`; never edit `fixtures/`; never weaken tests.
- Set `$env:CARGO_TARGET_DIR = "$PWD\target"` before cargo.
