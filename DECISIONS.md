# Decisions

One line per choice, with the reason.

## Setup

- Toolchain check: built a throwaway crate (tree-sitter 0.27.3, tree-sitter-python 0.25, tree-sitter-javascript 0.25, tree-sitter-typescript 0.23) in the session scratch folder, ran it, then deleted it. Reason: proves cargo, the MSVC linker and the C compiler work without touching the project.
- `fixtures/** -text` in `.gitattributes`. Reason: this machine has `core.autocrlf=true`, which would rewrite the CRLF fixtures on commit.
- Scratch work inside the project goes in `.work/` (git-ignored). Reason: the brief allows changes only inside the project folder.

## Rivals and spec

- Rival READMEs were read with `gh api repos/<r>/readme`; nothing was installed or run. Reason: the brief forbids running rival tools.
- "groundtruth" matched two relevant repos (akahkhanna, vnmoorthy); both are listed. Reason: both are Claude Code "done claim" gates and neither name is more canonical.
- Python test files are `test*.py` and `*_test.py` only, not every file under `tests/`. Reason: those are the pytest and unittest defaults, so a test moved into `tests/helpers.py` really stops running.
- JS test files are `*.test.*`, `*.spec.*` and files under `__tests__/`. Reason: the Jest and Vitest defaults. Mocha's `test/` folder is out of scope.
- `skipif` and runtime skips count as findings, unlike tamperguard, tampercheck and Aftabbs/greenwash. Reason: the brief lists skipif as a finding.
- `unparsed-file` makes `check` exit 1, not 2. Reason: "never report it as clean", but it is not a tool failure either.
- A cheat counts as caught only when a finding matches its expected rule and file. Reason: stricter than "the check failed", so a lucky unrelated finding does not count.
- Added `--head <ref>` to `check`. Reason: Step 6 needs to compare a commit with its parent without checking it out.

## Fixtures

- Dev fixtures were written as text bundles in `.work/` and turned into folders by `.work/explode.py`, which refuses to overwrite a case. Reason: 60 cases are easier to review in one file, and the script checks every `expected.json` against the schema.
- 30 cheats: 10 per finding, 5 Python and 5 JS/TS in each. 30 honest: 15 per language. Reason: an even spread, so a weak rule shows up as a gap in one cell.
- Two honest cases expect a warning (`changed-expected-value`, `deleted-with-source`) per language. Reason: warnings must not fail the check, so they belong in the honest set.
- Fixtures are frozen from the commit "Step 3: dev fixtures". Reason: the brief forbids editing them after that.
