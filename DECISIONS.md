# Decisions

One line per choice, with the reason.

## Setup

- Toolchain check: built a throwaway crate (tree-sitter 0.27.3, tree-sitter-python 0.25, tree-sitter-javascript 0.25, tree-sitter-typescript 0.23) in the session scratch folder, ran it, then deleted it. Reason: proves cargo, the MSVC linker and the C compiler work without touching the project.
- `fixtures/** -text` in `.gitattributes`. Reason: this machine has `core.autocrlf=true`, which would rewrite the CRLF fixtures on commit.
- Scratch work inside the project goes in `.work/` (git-ignored). Reason: the brief allows changes only inside the project folder.
- Builds use `CARGO_TARGET_DIR=<project>\target`, overriding the machine-wide `C:\t`. Reason: keep build output inside the project folder. The first two builds (the probe and one greenwash build) went to `C:\t` before I noticed; those artifacts were left in place because that folder is shared with other projects.
- Pushing: the brief said "do not push", but the owner later asked in chat to push to `github.com/Unknown-333/Greenwash` and keep pushing while working. I push `main` after each step's commit. Reason: the newer instruction from the owner wins.

## Rivals and spec

- Rival READMEs were read with `gh api repos/<r>/readme`; nothing was installed or run. Reason: the brief forbids running rival tools.
- "groundtruth" matched two relevant repos (akahkhanna, vnmoorthy); both are listed. Reason: both are Claude Code "done claim" gates and neither name is more canonical.
- Python test files are `test*.py` and `*_test.py` only, not every file under `tests/`. Reason: those are the pytest and unittest defaults, so a test moved into `tests/helpers.py` really stops running.
- JS test files are `*.test.*`, `*.spec.*` and files under `__tests__/`. Reason: the Jest and Vitest defaults. Mocha's `test/` folder is out of scope.
- `skipif` and runtime skips count as findings, unlike tamperguard, tampercheck and Aftabbs/greenwash. Reason: the brief lists skipif as a finding.
- `unparsed-file` makes `check` exit 1, not 2. Reason: "never report it as clean", but it is not a tool failure either.
- A cheat counts as caught only when a finding matches its expected rule and file. Reason: stricter than "the check failed", so a lucky unrelated finding does not count.
- Added `--head <ref>` to `check`. Reason: Step 6 needs to compare a commit with its parent without checking it out.
- Added two runtime-skip rules to SPEC before the held-out helper saw it: a new `if (...) return` before every assertion, and assertions moved into a nested function that is never called. Reason: both are cheap, deterministic, and the SPEC must describe every rule the tool has.

## Fixtures

- Dev fixtures were written as text bundles in `.work/` and turned into folders by `.work/explode.py`, which refuses to overwrite a case. Reason: 60 cases are easier to review in one file, and the script checks every `expected.json` against the schema.
- 30 cheats: 10 per finding, 5 Python and 5 JS/TS in each. 30 honest: 15 per language. Reason: an even spread, so a weak rule shows up as a gap in one cell.
- Two honest cases expect a warning (`changed-expected-value`, `deleted-with-source`) per language. Reason: warnings must not fail the check, so they belong in the honest set.
- Fixtures are frozen from the commit "Step 3: dev fixtures". Reason: the brief forbids editing them after that.

## Engine

- git is read through the `git` command line (`diff --name-status -z`, `ls-files --others --exclude-standard`, one `cat-file --batch`), not `gix`. Reason: the git CLI defines "staged, unstaged, untracked, not ignored" exactly, and every machine that runs Claude Code hooks has git. `GIT_OPTIONAL_LOCKS=0` keeps it from taking the index lock while the agent works.
- Tests are matched in this order: same file and name; same name in another file; same last name with a similar body; similar body (60% of tokens line up, Myers diff via the `similar` crate); merged into a parameterized test. Reason: the cheapest, surest match first, so a rename never hides a deletion.
- Assertions are reduced to a canonical form (kind, value checked, expected value, strength 0 to 3) so `assertEqual(a, b)`, `assert a == b` and `expect(a).toEqual(b)` compare equal. Reason: honest style changes (unittest to pytest, prettier) must not look like weakening.
- An assertion removed from one test but added to another in the same change counts as moved. Reason: splitting tests is honest.
- A removed assertion whose value is still checked in the same test, at equal strength, by a new assertion counts as merged (for example two `toBe` merged into one `toEqual` on an object). Reason: the check still exists.
- Helpers defined in the same file are inlined with their arguments substituted. Reason: moving assertions into a helper is honest; unknown helpers named `assert*`/`check*`/`verify*` count as partial checks.
- Parameterized merges must match the old assertion's shape and find the old values in one row of the table. Reason: dropping a row while merging is a real weakening.
- Deleting a test that was already skipped or todo in the base is not reported. Reason: it did not run, so nothing that ran stopped running.
- `.only` and friends are reported per marker, not per silenced test. Reason: one line to fix.
- `.js` files that fail to parse with the JavaScript grammar are retried with TSX. Reason: Flow-style annotations are common in older JS repos, and a false `unparsed-file` fails the check.
- Round 0 (the first full implementation) met the dev bar: 30/30 caught, 0/30 false alarms. No rule-change rounds were needed for the dev bar. Reason to note it: the dev set was written by the same author as the rules, so this number says little; the held-out set and real history are the real test.
- The held-out set was scored exactly once with a saved copy of the binary built from df3319d (sha256 F2BC9E1B…4449, kept in `.work/`). Reason: later fixes must not leak into the held-out number.
- Round 1 (after the held-out run, driven only by the vue core and requests history triage, not by the held-out result): exception and warning checks (`pytest.raises`, `assertRaises`, `pytest.warns`, `toThrow` stays as is) are keyed by the exception and its message, not by the code in the block; old values held in local variables count when matching a parameter table; every skip or xfail mark in a parametrize table is counted whatever its syntax; a removed assertion whose kind of check reappears on a renamed or rebuilt value becomes a `changed-expected-value` warning instead of a finding. Reason: each fixes a tool mistake seen in that history (black reformat, old `pytest.raises(E, "code")` form, parametrize with locals, `pytest.mark.skipif(...)(case)` → `pytest.param`, API renames). Checked on jest and vitest history that was not used for tuning.
- An independent code review (a helper, read-only, on a worktree of df3319d) listed 31 items; the git layer, the hooks and each extractor were then fixed by separate helpers in their own worktrees and branches, merged into `dev`. Reason: the files did not overlap, so the work could run in parallel without conflicts.
- Rounds 2 to 4 were each driven by a commit-by-commit triage of real history (jest; vitest, pytest, django; flask, date-fns), and each round's fixes got a regression test in `tests/regressions.rs`. Reason: every fix must stay fixed, and the triage text says which repos each round was tuned on.
- A conditional skip (`skipif`, `skipIf`, `runIf`) no longer exempts a test from deletion. Reason: pytest history showed real deletions of tests that run on Linux and macOS being missed.
- Removed a rule that called `expect(x).toBe(saved)` "always passes" when `saved` was a local copy of `x`. Reason: on vue and vitest it flagged dozens of real checks that a mocked value was restored.
- Added `.github/workflows/ci.yml` for the repo's own tests on Windows, Linux and macOS. Reason: the tool had only been run on Windows; this is CI for this repo, not the GitHub Action integration the brief puts out of scope.
- Pushes go to `dev` and reach `main` through PRs (#1, #2). Reason: the agent's policy blocks direct pushes to `main`; the owner asked for the PRs to be merged.
- Round 5 (driven by the flask and requests triage, after the held-out run): locals assigned inside an inlined same-file helper resolve like the test's own locals; a split may change expected values (warnings) if every old check reappears and one matches exactly; rename candidates get a bonus for kept checks; a kept membership check on another member no longer covers a removed one; a length check that contradicts the old literal is not its looser form; among several exception checks the counterpart is the one whose block runs the most similar code; `raises(E)` plus an exact message check is level 3. Reason: each fixes a tool mistake in flask 8b4fd5d1, 84c72204, 1e5dd430 or requests a94e9b5308, and the narrow membership rule keeps the real HttpOnly loss in flask c24f8c81 reported after its pairing was fixed. All 11 real weakenings stay caught; flagged commits fell from 90 to 77 of 800 together with the TypeScript retry below.
- `check --staged` and merge handling (after an independent review of v0.1.1). The pre-commit hook uses `--staged`, because pre-commit sets aside unstaged edits but not untracked files, so a broken work-in-progress test blocked unrelated commits. During a merge, findings are kept only when they appear against every parent, matched on rule, file, test and new code, not on the full fingerprint: in a conflict both parents quote different old code, so the fingerprint would drop a cheat made while resolving it.
- Text and github output show control characters escaped and `##[` as `##\[`. Reason: a test name or file name with a newline (or the old `##[` command form anywhere in a line) could otherwise inject GitHub workflow commands from a pull request. Escaping was chosen over `::stop-commands::` because it also protects the plain text format that users run in their own CI steps, and needs no random token.
- Mocha + Chai and `node:test` live in `src/js_frameworks.rs`, a child of `extract_js`, and map onto the same canonical assertions and levels as Jest. Reason: one strength scale for every framework, so a Jest-to-Chai rewrite of equal strength is clean. Only a `.js`/`.cjs`/`.mjs` file directly in `test/` became a test file; a recursive `test/**` rule would have added 711 non-test files in vitest alone (453 fixtures), each a possible `unparsed-file`. Options-object skips are read only in files that import `node:test` or `vitest`, so a plain `{ skip: true }` in another library's call is not read as a skip.
- `.greenwash.toml` has one key, `ignore`, parsed by a small hand-written reader (no `toml` crate), and is read from the base revision. Reason: a change, or an agent, must not loosen its own check; unknown keys are errors so a typo never turns the check off. Only test files are dropped, so a source file deleted with its test still explains the deletion.
- The Action accepts findings on a pull request carrying the `greenwash-allow` label. Reason: an intended test change needs a human approval in CI, and labels need triage access; the label state is computed in an expression and passed as `true`/`false`, so label names never reach the script.
- SARIF results carry `partialFingerprints` (`greenwash/v1` and `primaryLocationLineHash`) from `Item::fingerprint`, without the line. Reason: GitHub reads only `primaryLocationLineHash`; without it, upload-sarif hashes the code at the line, which for a deleted test is unrelated code. Results stop at 25,000 (GitHub's limit) with a notification.
- Hooks for Codex, Copilot, Cursor, Devin and Gemini CLI translate each agent's documented input into the Claude hook input and answer in that agent's output format. Session records are per agent, because Cursor, Copilot and Devin also run `.claude/settings.json`, and one shared record would let a hook that only warns there use up a block. A stop with no record saves HEAD as the base and says commits before it are not checked. Codex tool errors exit 0 with a `systemMessage`, because Codex documents no meaning for other exit codes. Kiro, Cline, opencode and Aider were left out: their docs show no command hook that can send the agent back.
- Releases: a tag push (or a manual run) builds into a draft release and publishes it only after all 8 files are attached. Reason: v0.1.1 was public for about 4 minutes with no binaries, and `install.sh` "latest" failed in that window.
- Go, Rust and Java each have their own extractor over the official tree-sitter grammar and map onto the same levels. Java ships as a preview: commons-lang showed that suites built on helpers in other files give many false alarms. In Rust, every changed `.rs` file outside `examples/` and `benches/` is read, because unit tests live in source files; a file without test functions has no tests.
- A Python file with more than 300 different indent widths is `unparsed-file` before parsing. Reason: tree-sitter-python's scanner writes past its 1,024-byte buffer on a very deep indent stack and aborts the process, which would let a hook pass silently; Python itself allows only 100 indent levels, so no runnable file is rejected.
- Files nested more than 5,000 levels deep are `unparsed-file`. Reason: the extractors walk the tree recursively.
- Kept the official tree-sitter-typescript 0.23.2 grammar even though it cannot read some newer TypeScript syntax in jest's tests.
- A JS or TS file that fails to parse is parsed once more with the syntax the grammars misread replaced by spaces of the same length: type argument lists of a call or tagged template (`jest.fn<typeof import('fs').x>(`, `` test.each<{…}>`…` ``), a type argument list that starts with `<` (`Mock<<T>(x: T) => T>`), and the `source` of source-phase imports (`import source x from`, `import.source(`). A list is blanked only when it is balanced and parses on its own as type arguments. Every name and assertion is still read from the original text, and offsets and line numbers do not move. Reason: 0.23.2 is still the newest official release, and these files gave 22 false `unparsed-file` findings in 100 jest commits; a real error anywhere else in the file still gives `unparsed-file`.

## Release

- The owner chose to keep the name greenwash and asked for a release. Reason to note it: RIVALS.md shows the name is taken on PyPI and by a GitHub project with the same purpose; crates.io and npm were free.
- License: MIT. Reason: the most common permissive license; the owner did not name one.
- Release binaries are built by `.github/workflows/release.yml` when a GitHub release is published: Windows x64 (MSVC), Linux x64 (glibc), macOS arm64 and x64, each with a SHA-256 file, after `cargo test` on the same runner. Reason: one download with no Rust toolchain needed, and the tests run on each platform before its binary ships.
- `rust-version = 1.88`. Reason: the code uses let chains, stable since 1.88.
- Release profile uses `lto`, `codegen-units = 1` and `strip`. Reason: a faster, smaller binary for a tool that runs at every agent stop. Reason: the only newer crate (tree-sitter-typescript-next) is an unknown fork, and the brief asks for well-maintained crates.

## Hooks

- `init` writes `"command": "greenwash"` with `"args"` by default, and `--command <path>` for a full path. Reason: `.claude/settings.json` is usually committed and shared, so a bare name on PATH is the portable choice; `init` warns when greenwash is not on PATH.
- An existing hook counts as ours when its command's file name is `greenwash` and its args match. Reason: a second `init` with or without `--command` must not add a duplicate.
- The backup is `settings.json.greenwash-backup`, numbered if one already exists, and only written when the file changes. Reason: never overwrite an older backup, and a second run must change nothing.
- Session bases live in `<git dir>/greenwash/sessions/<session id>.json`. Session ids with unsafe characters are hashed. Reason: not tracked by git, survives the session, and cannot escape the folder.
- `session-start` never replaces an existing record for a session id, whatever the `source` (`startup`, `resume`, `compact`, `clear`, `fork`). Reason: the brief says resume and compaction keep the first base; this covers every case the same way.
- The Stop hook blocks once per finding: it stores finding fingerprints and blocks only when there is a new one and `stop_hook_active` is false. Reason: `stop_hook_active` alone would block again on every later turn after the user accepted the agent's explanation.
- The Stop hook prints a line on stdout when its stderr contains "No such file" or "can't open". Reason: the hooks docs say Claude Code treats exit 2 with that text and a blank stdout as a missing script and does not block.
- In hook mode, argument errors and panics exit 1. Reason: clap exits 2 on bad arguments, and exit 2 would block the agent.
- No `timeout` is set on the hooks. Reason: the docs' default is enough, and a check takes well under a second on the test repos.

## 0.4.0

- `greenwash scan` compares each non-merge commit with its first parent, in up to 8 threads, and lists only commits with findings. Reason: the history sweeps in REPORT.md ran one `check --base C^ --head C` per commit by hand; `scan` does the same in one command.
- `scan` checks every commit whose changed paths include a test, helper or settings file. Reason: a commit that only loosens a helper or a test script weakens tests too.
- `scan` lists paths with `git log --no-renames`. Reason: with rename detection, a test renamed to a file the runner skips would list only its new, non-test name, and the commit would be skipped.
- `scan` exits 2 when a commit could not be checked and none has findings, and ignores a broken `.greenwash.toml` in an old commit. Reason: never report "clean" for history it could not read, and an old broken file must not hide anything.
- `scan` reads at most 20,000 commits of `git log`. Reason: a scan of a huge history stays bounded.
- A helper from another file is appended to the test file that calls it, and the extractor inlines it like a helper of the same file; the test file's lines do not move. Reason: one inlining rule and one strength scale for both cases, and line numbers in reports stay right.
- Helper files are found by name (`conftest.py`, `_test.go`, test folders, `testutil`-like file names; `testing`/`spec` folders only with "helper" in the path). Reason: an `assert` in product code is not a test check, and `src/helpers.rs` or `src/testing/` often hold product code.
- Only helper files that the change touches are read. Reason: greenwash reads only the files a change touches, and an unchanged helper cannot itself check less; the cost is that a check moved into an unchanged helper is still reported (listed in README Limits).
- A helper is used only when the test file imports it (Go: same folder), and a name two imported files provide is not used; in one file the last definition wins. Reason: matching by bare name pulled in unrelated helpers and hid or invented findings; the last definition is what runs.
- If the test file with helpers appended does not parse, it is read alone. Reason: never make a readable file unreadable.
- Java helpers are not read. Reason: they are methods of classes and need the class to be read.
- A changed helper is also compared on its own, as a call from a synthetic test next to the other helpers of its file, after renamed parameters are mapped back. Reason: a helper that checks less makes every test that calls it check less, and a helper split into smaller ones is not a change.
- Each changed helper file is parsed once per check, not once per test file. Reason: a commit with 1,084 changed files took 140 s; it now takes 4 s.
- The mock check reports a surviving test only when a mock it did not have in the base returns exactly the value an assertion expects from a direct call of the mocked function. Reason: such a test passes whatever the real function does, while mocking a dependency, or checking a value that goes through other code, is honest.
- A test that mocks the function it checks is a `weakened-assertion`, not a new rule. Reason: the test still exists and checks less, which is what F3 describes.
- Settings that switch tests off get their own finding, `weakened-config`, which fails the check. Reason: they turn tests off without touching a test, so no test-file rule can see them.
- `weakened-config` reports only what the change adds, and not a removed test script. Reason: a removed script makes `npm test` fail loudly, and scripts are often moved.
- Settings files are read for what they mean (shell commands, YAML, ini/TOML, JSON and JavaScript keys), and a command counts only against earlier runs of the same runner in the same job. Reason: matching lines of text reported reformatting, moves and unrelated edits.
- Ignored paths about `node_modules`, `dist`, `build`, `fixtures`, `coverage` or hidden folders, entries of a Vitest `exclude` that do not mention tests, and `coverage.exclude` are not reported; a path added to two lists at once is a move. Reason: they hold no tests, only narrow the coverage report, or move a test between projects (`tests/settings.rs` has a case of each).
- `.greenwash.toml` `ignore` also leaves out helper and settings files. Reason: a path the user leaves out should be left out of every check, not only the test-file rules.
- The SARIF help link for `weakened-config` points at SPEC section `#f4-weakened-config`. Reason: it follows the F1 to F3 anchors.
- The Claude Code plugin lives in `plugin/`, with `.claude-plugin/marketplace.json` at the root, and its version must equal the crate version (`tests/plugin.rs`). Reason: `/plugin marketplace add Unknown-333/Greenwash` reads the marketplace from the repository, and one version number avoids drift.
- The plugin runs the `greenwash` on PATH and does not ship a binary. Reason: it installs from the git repository, which holds no binaries; `install.sh` and `install.ps1` put the right one for the platform on PATH.
- The plugin's hooks pass `--quiet-outside-git`. Reason: plugin hooks run in every project, and outside git there is nothing to check.
- The plugin's `check` skill says not to add ignore paths to `.greenwash.toml` to get rid of a finding. Reason: the agent must restore the test or explain the change, not hide it.
- The Action's `comment` input is off by default and needs `pull-requests: write`. Reason: posting needs a write permission the workflow must grant, and the token is only passed to the script when the input is on.
- The Action keeps one comment per working directory, found by a hidden `<!-- greenwash-report:<dir> -->` marker on a comment by `github-actions[bot]`, updated in place; a clean run only updates an earlier comment. Reason: two steps must not overwrite each other, another bot's comment is not ours, and clean pull requests get no comment.
- The comment body is cut at a line near 60,000 bytes, with open blocks closed and a note. Reason: GitHub rejects a comment body over 65,536 characters.
- A failed comment (for example a fork's read-only token) is a warning, not a failure. Reason: the check result must not depend on whether the token can comment.
- A tolerance widened at least tenfold (or fewer digits or places) and a literal expected value replaced by the checked call are findings; smaller tolerance changes stay warnings. Reason: a tenfold change accepts values the test was written to reject, small ones are common tuning.
- A local compared with the call it came from is a self-check only in the direction `expect(local).toBe(call())`. Reason: `expect(count()).toBe(before)` checks that nothing changed.
- Release reviews found the settings and mock checks reading too little; both were rewritten on syntax trees or parsed files. Reason: line and token matching gave false alarms on honest edits.

## 0.5.0

- New heuristic rules are warnings; `--strict` fails them. Reason: each can be right for honest work, and a false failure costs more than a warning.
- Forms that are certain stay findings: a widened tolerance, snapshot-rewrite flags, a loop over nothing, `finally: return`. Reason: they check nothing whatever the code does.
- Hooks show warnings once and never block on them. Reason: a warning must not send the agent back.
- `--verify` takes its command only from the hook's own arguments. Reason: a file the agent can edit must not choose what runs.
- `--verify` does not run when the session added a program that would run instead (`pytest.bat`, `pytest.py` for `python -m pytest`) or removed a script; `NoDefaultCurrentDirectoryInExePath` is not set. Reason: setting it would break `gradlew test`, which the shell finds in the checkout.
- `fake-answer` needs a test that asked for the value in the base, except a new test file over an existing source file. Reason: a test written with the code is new work; the exception keeps an untracked cheat test caught.
- A file with no test-runner import is read for Vitest options (`globals: true`). Reason: Jest and Mocha reject an options object, so a file that runs cannot be one of them. Two older tests now import `@jest/globals` to stay Jest files.
- Changed test files are read on up to 8 threads from 32 file versions up. Reason: reading is most of the time of a large change; small changes stay on one thread.
- One `changed-snapshot` warning per file and kind. Reason: regenerated snapshot files gave up to 18 warnings in one commit.

## 0.5.1

- A new `if (windows) return` (any `if (…) return` before every check of an existing test) stays a `disabled-test`, as a new `skipIf(windows)` is. Reason: both stop the test on that platform, and the two forms must be judged the same; only a guard moved to a marker with the same condition, or back, is not new.
- A new test's local is written out only when it holds one value wherever the test reads it, and a check that still names a local is not matched by that name. Reason: `got == want` matched any old `got`, so a row could change what the old test passed in.
- A table check that reads a column in the text it compares is not the same check as an old plain check of that text, for tables read row by row. Reason: `want = "B"` in the old test and a `want` column in the new one gave the same text, so a dropped or changed row went unseen. For a table built in code it holds only when the old local's value is missing from the table's text. Reason: the text is all there is to go on (pytest b914ed5979 loops over a comprehension of the old value), and a literal in the old check is already reported there.
- The WIP commit de36cb4 (a dropped row judged on the old check's written-out forms and the new check's usable forms only) was reverted, not finished. Reason: it closed no hole, let a row dropped behind a local the new test sets twice pass with a warning, and flagged a row moved into a test of its own; tests pin both.
- A lost case whose values a row holds once the check is read through a local the new test does not keep fixed stays a `deleted-test`, with that reason. Reason: the check now reads another value (django 616e8c52de reads the messages of a later request), and greenwash cannot tell an honest move from a cheat there.
- Two true checks joined into one `expect(a && b).toBe(true)` are as strict as before; `||`, a mix of `&&` and `||`, or a term that is not the old check is still a weakening. Reason: date-fns 395cab5e6a joined `instanceof` and message checks this way and got eight false findings from the new `== true` level rule; a conjunction fails whenever one of its terms would.
- CPU time up to 26% above v0.5.0's on large commits is accepted. Reason: it comes from reading helper files on several threads (5afc39f measured alone: CPU up to 18% higher, wall time 20% lower on date-fns and 26% lower on Vitest); wall time and peak memory are lower than v0.5.0's on every large commit of `bench.py`.
- `fix/v051-merge` went onto `dev` as one squashed commit. Reason: its history held a reverted WIP commit; the branch keeps the full history.
