# greenwash

Catches a coding agent that makes the build green by weakening the tests.

It compares the tests before and after a change and reports tests that were deleted, skipped or focused, and assertions that were removed or made looser. It has no LLM inside and never runs your code: the same change always gives the same answer.

Covers Jest, Vitest, Mocha + Chai, the Node.js test runner (`node:test`), pytest and unittest. It runs as a hook in Claude Code, Codex, GitHub Copilot, Cursor, Devin and Gemini CLI, as a GitHub Action, as a pre-commit hook, or by hand. One binary with no runtime, for Windows, Linux and macOS.

> v0.2. See [REPORT.md](REPORT.md) for measured results, [SPEC.md](SPEC.md) for the exact rules and [CHANGELOG.md](CHANGELOG.md) for changes.

## Measured

| | Cheats caught | False alarms |
|---|---|---|
| 40 held-out cases written from SPEC.md by someone who never saw the code (scored once) | 20 / 20 | 1 / 20 |
| 60 dev cases | 30 / 30 | 0 / 30 |

On the last 100 test-touching commits of eight popular repos (vue core, requests, jest, vitest, pytest, django, flask, date-fns) it found 12 real weakenings, among them a dropped `assert` in requests, an `it.only` left in date-fns for 31 commits, and flask's only HttpOnly cookie test deleted. A check takes about 0.2 s (median) and at most 1.5 s. Most other flags are honest changes that SPEC still asks a human to look at, such as a feature removed together with its tests. Details and every miss: [REPORT.md](REPORT.md).

## What it reports

| Finding (check fails) | Example |
|---|---|
| `deleted-test` | a test removed, commented out, or renamed so the runner no longer collects it; a row removed from a `test.each` or `parametrize` table |
| `disabled-test` | `it.skip`, `xit`, `describe.skip`, `it.todo` replacing a test, `.only`, Mocha `this.skip()`, `node:test` `{ skip: true }` and `t.skip()`, `@pytest.mark.skip`, `skipif`, `xfail`, `@unittest.skip`, `self.skipTest()` |
| `weakened-assertion` | `toEqual(90)` → `toBeDefined()`, Chai `.to.equal(90)` → `.to.exist`, `== 90` → `is not None`, an assertion removed, `assert True`, an assertion inside `try/except: pass` |
| `unparsed-file` | a changed test file that cannot be parsed; never reported as clean |

| Warning (check passes) | Example |
|---|---|
| `changed-expected-value` | `toBe(3)` → `toBe(4)` |
| `deleted-with-source` | a test deleted together with the file it tests |

Moved, renamed, split and parameterized tests, reformatting, CRLF line endings, unittest-to-pytest conversion and node `assert(...)`-to-`expect(...)` conversion are not reported.

## Limits

- Test files are found by the runners' default names (`*.test.*`, `*.spec.*`, `__tests__/`, `.js`/`.cjs`/`.mjs` files directly in a `test/` folder, `test*.py`, `*_test.py`). Custom `testMatch`, `.mocharc` or `collect_ignore` settings are not read; use `ignore` in `.greenwash.toml` to leave paths out.
- The bundled grammars cannot read some newer syntax (`typeof import('x')` in type arguments, `` test.each<T>`…` ``, `Mock<<T>(x: T) => T>`, source-phase imports). greenwash re-reads such a file with that syntax blanked out; any other syntax a grammar cannot read still gives `unparsed-file`, never a clean result.
- A change that keeps every assertion but stops them from testing anything (for example a setup change) is not seen.

## Install

Windows (PowerShell 5.1 or 7):

```
irm https://raw.githubusercontent.com/Unknown-333/Greenwash/main/install.ps1 | iex
```

Linux and macOS:

```
curl -fsSL https://raw.githubusercontent.com/Unknown-333/Greenwash/main/install.sh | sh
```

Both scripts download a release, check it against its `.sha256` file and install `greenwash`. Settings, as environment variables:

- `GREENWASH_VERSION`: the release tag, for example `v0.2.0`. Default: the latest release.
- `GREENWASH_INSTALL_DIR`: where `greenwash` goes. Default: `%LOCALAPPDATA%\Programs\greenwash` on Windows, `~/.local/bin` on Linux and macOS.
- `GREENWASH_NO_MODIFY_PATH=1` (Windows): `install.ps1` adds the folder to your user PATH when it is missing and tells you; this skips that.

```
$env:GREENWASH_VERSION = 'v0.2.0'; irm https://raw.githubusercontent.com/Unknown-333/Greenwash/main/install.ps1 | iex
curl -fsSL https://raw.githubusercontent.com/Unknown-333/Greenwash/main/install.sh | GREENWASH_VERSION=v0.2.0 sh
```

With Rust 1.88 or newer:

```
cargo install --git https://github.com/Unknown-333/Greenwash --tag v0.2.0 --locked
```

Or download the archive for your system from the [latest release](https://github.com/Unknown-333/Greenwash/releases/latest) (Windows x64, Linux x64, macOS Apple Silicon and Intel), check it against the `.sha256` file next to it, unpack it and put `greenwash` (`greenwash.exe` on Windows) on your PATH.

Open a new terminal and run `greenwash --version` to check.

## Quick start with Claude Code

```
cd your-project          # the git checkout of your project
greenwash init           # adds the SessionStart and Stop hooks to .claude/settings.json
```

Start Claude Code in the project (restart it if it was running) and run `/hooks`: both hooks should be listed. Then use Claude Code as usual. When the agent stops after deleting, skipping or loosening a test, it is sent back once with the list of findings and asked to restore the tests or explain the change to you.

If `init` says `greenwash` is not on PATH, open a new terminal, or give the full path: `greenwash init --command "C:\full\path\greenwash.exe"`.

To try the hooks without Claude Code, feed them the JSON that Claude Code would send (this works in bash and PowerShell):

```
echo '{"session_id":"try","cwd":"."}' | greenwash hook session-start
# skip or delete a test, then:
echo '{"session_id":"try","cwd":"."}' | greenwash hook stop
```

The first `stop` exits 2 and prints the findings on stderr, as the agent would see them. A second `stop` exits 0 and prints a `systemMessage` instead, because each finding blocks once.

## Use

```
greenwash check                      # HEAD vs working tree (staged, unstaged, untracked)
greenwash check --base main          # everything since main, committed or not
greenwash check --staged             # HEAD vs what `git commit` would record
greenwash check --base A --head B    # two commits
greenwash check --format json        # also: github (Actions annotations), sarif, markdown
greenwash check --summary report.md  # also append a Markdown report to a file
greenwash compare old-copy new-copy  # two folders laid out like the repository, no git needed
```

Run `check` inside the git checkout. The default base is `HEAD`, so it sees only uncommitted changes; after commits, pass `--base main` or the commit you started from.

During a merge (`MERGE_HEAD` exists, default base), `check` reports only what weakens tests compared with every parent: what the other branch brought in is not reported, a cheat made while resolving the merge is.

Exit codes: `0` clean (warnings allowed), `1` findings (including `unparsed-file`), `2` tool error (not a git repository, unknown revision, unreadable file, missing folder).

```
greenwash: 1 finding(s), 0 warning(s) in 1 changed test file(s) (base 13155f7a53).

FINDING weakened-assertion
  file:   src/pricing.test.js:6
  test:   pricing > adds 20% tax
  before: L6  expect(total).toEqual(90)
  after:  L6  expect(total).toBeDefined()
  why:    strict check (level 3) replaced by a looser one (level 1)
```

## In CI (GitHub Actions)

```yaml
# .github/workflows/greenwash.yml
on:
  pull_request:
    types: [opened, synchronize, reopened, labeled, unlabeled]
jobs:
  greenwash:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
        with:
          fetch-depth: 0          # the history is needed to find the merge base
      - uses: Unknown-333/Greenwash@v0.2.0
```

Each finding shows up as an annotation on the changed line of the pull request, the job summary gets a Markdown report, and the job fails. GitHub keeps only 10 annotations of each kind per step, so greenwash shows the first 9 and one "N more" note; the job log and the summary have the full list. A deleted test's annotation says which line it was on in the base.

**An intended test change:** add the `greenwash-allow` label to the pull request. The findings are still shown, but the check passes and the log says `greenwash: findings accepted by the "greenwash-allow" label`. Only people with triage access can add labels, so the label is the human approval. The `labeled`/`unlabeled` types above re-run the check when the label changes. The label also covers commits pushed after it was added; remove it if more commits follow.

Inputs:

- `base`: default the merge base with the pull request's target branch; on a push, the commit before the push (or the parent commit).
- `version`: by default the release that matches the action tag (`@v0.2.0` runs greenwash v0.2.0). For a branch or a commit SHA it is the version in that copy's `Cargo.toml`, or the latest release if that version is not released yet. A tag such as `v0.1.0` pins a release; `latest` takes the newest; `installed` uses a greenwash already on PATH.
- `working-directory`: the folder of the git checkout. Default `.`.
- `fail-on-findings`: `false` annotates without failing the job.
- `allow-label`: the label that accepts findings. Default `greenwash-allow`; `""` turns it off.
- `summary`: `false` skips the job summary.

The output `exit-code` is `0` clean, `1` findings, `2` tool error.

**GitHub code scanning:** `--format sarif` writes SARIF 2.1.0, so findings can also appear as code scanning alerts (needs `permissions: security-events: write`):

```yaml
      - run: greenwash check --base "origin/${{ github.base_ref }}" --head HEAD --format sarif > greenwash.sarif || [ $? = 1 ]
      - uses: github/codeql-action/upload-sarif@v3
        if: always()
        with:
          sarif_file: greenwash.sarif
          category: greenwash
```

## Configuration

Put a `.greenwash.toml` at the top of the repository to leave paths out of the check, for example vendored code, generated tests or fixture data under `__tests__`:

```toml
# Paths (globs, relative to the repository root) greenwash never checks.
ignore = ["vendor/**", "tests/fixtures/**"]
```

Patterns start at the repository root. `*` matches inside one file or folder name, `?` one character, `**` any number of folders (`**/fixtures/**` is a `fixtures` folder anywhere), and a pattern that names a folder covers everything in it. `ignore` is the only key: any other key, or a file that does not parse, is an error (exit 2), so a typo never switches the check off.

greenwash reads this file from the base revision, not from the change it checks, so a change cannot loosen its own check. A change that edits `.greenwash.toml` gets the new ignores only once the file is in the base: merged into the target branch for CI, or in the commit an agent session started from. `compare` reads `<before>/.greenwash.toml`. A test moved into an ignored path counts as deleted.

## Before each commit (pre-commit)

```yaml
# .pre-commit-config.yaml
repos:
  - repo: https://github.com/Unknown-333/Greenwash
    rev: v0.2.0
    hooks:
      - id: greenwash
```

The `greenwash` hook builds greenwash with cargo the first time (Rust 1.88 or newer; it takes a minute or two). If greenwash is already installed, use `id: greenwash-system` instead.

The hook runs `greenwash check --staged`: it compares HEAD with what the commit will record, so untracked files and unstaged edits do not matter. It needs pre-commit 3.2 or newer and runs at the pre-commit stage only. To commit an intended test change anyway, skip the hook for that commit: `SKIP=greenwash git commit ...`, or in PowerShell `$env:SKIP = 'greenwash'` before `git commit` and `Remove-Item Env:SKIP` after. Use the hook id you configured.

## Claude Code hooks

```
greenwash init
```

This adds two hooks to the project's `.claude/settings.json` at the git root (never the user-wide file). It keeps existing hooks, saves a backup (`settings.json.greenwash-backup`) before it changes the file, and a second identical run changes nothing. Hooks use the `command` + `args` form, so no shell quoting is involved on Windows.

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

## Other coding agents

```
greenwash init --agent codex      # or copilot, cursor, devin, gemini
```

This writes the same two hooks into that agent's own project file, with the same care as for Claude Code: existing hooks kept, a backup before any change, nothing changed on a second run. Each finding sends the agent back once per session. Session records are kept per agent (`sessions/<agent>-<id>.json`). If a stop finds no record, it uses HEAD at that stop as the base and says that earlier commits are not checked. A tool error never sends the agent back.

| Agent | File | Events | How findings reach the agent |
|---|---|---|---|
| Codex | `.codex/hooks.json` | SessionStart, Stop | continuation prompt; trust the hooks in `/hooks` first |
| Gemini CLI | `.gemini/settings.json` | SessionStart, AfterAgent | the turn is retried with the list as the prompt |
| Cursor | `.cursor/hooks.json` | sessionStart, stop | follow-up message; aborted or failed turns are not checked |
| GitHub Copilot (CLI and cloud agent) | `.github/hooks/greenwash.json` | sessionStart, agentStop | another turn; the cloud agent needs greenwash on PATH |
| Devin / Windsurf | `.devin/hooks.v1.json` | SessionStart, Stop | another turn |

Cursor, Copilot and Devin also run the Claude Code hooks in `.claude/settings.json`. If only one of these agents is used in the project, keep only its own hooks. Kiro, Cline, opencode and Aider are not supported: their docs show no command hook that can send the agent back.

## Build and test

```
cargo test --locked
cargo clippy --all-targets --locked -- -D warnings
```

`cargo test` runs the 60 dev fixtures in `fixtures/dev/` and prints catches and false alarms.
