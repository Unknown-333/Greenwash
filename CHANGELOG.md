# Changelog

## 0.1.1 (2026-12-24)

- GitHub Action (`uses: Unknown-333/Greenwash@v0.1.1`): runs `greenwash check` on a pull request and shows each finding as an annotation on the changed line.
- `--format github`: GitHub Actions workflow annotations followed by the text report.
- pre-commit hooks: `greenwash` (built with cargo) and `greenwash-system` (uses the installed binary).
- `install.ps1` for Windows: `irm https://raw.githubusercontent.com/Unknown-333/Greenwash/main/install.ps1 | iex`. Checks the `.sha256`, installs to `%LOCALAPPDATA%\Programs\greenwash` and adds it to the user PATH if missing (`GREENWASH_VERSION`, `GREENWASH_INSTALL_DIR`, `GREENWASH_NO_MODIFY_PATH=1`).
- `--help` shows examples and exit codes, and describes each `--format` value and the `compare` arguments.
- Clearer errors: `check` outside a git repository or with an unknown `--base`/`--head` says what to do; `compare` given files instead of folders names them; hook input that is not JSON says so.
- README: install options, `compare`, trying the hooks by hand, and skipping the pre-commit hook for an intended change.

## 0.1.0 (2026-12-24)

First release.

- `greenwash check [--base] [--head] [--format text|json]`: compares a base commit with the working tree (and with the index and HEAD, so a cheat that was committed or staged and then undone on disk is still seen). Exit 0 clean, 1 findings, 2 tool error.
- Findings: `deleted-test`, `disabled-test`, `weakened-assertion`, `unparsed-file`. Warnings: `changed-expected-value`, `deleted-with-source`.
- Jest, Vitest, pytest and unittest, parsed with tree-sitter. CRLF, reformatting, moves, renames, splits, parameterized merges, unittest-to-pytest and `assert(...)`-to-`expect(...)` conversions are not reported.
- Claude Code hooks: `greenwash init`, `greenwash hook session-start`, `greenwash hook stop`. Each finding blocks the agent once; repeats are shown to you as a message.
- Measured: 20/20 held-out cheats caught with 1/20 false alarms; 11 real weakenings found in the history of 8 popular repos; 0.14 s median per check. See REPORT.md.
