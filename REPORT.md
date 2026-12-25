# greenwash v0.1, milestone 1: report

## Verdict (from RIVALS.md)

**Weak reason to build, as a product.** More than 30 tools already do this, at least 8 in Rust, and [mocktrap](https://github.com/realUdachnik/mocktrap) does nearly the same thing (tree-sitter, Stop hook, commit anchor, Windows install). The name "greenwash" is taken in this exact niche (PyPI, and [Aftabbs/greenwash](https://github.com/Aftabbs/greenwash) on GitHub). What is left is quality, not novelty.

## Recommendation: continue, under a new name

The brief's bar for "continue" is at least 16 of 20 held-out cheats caught and at most 2 false alarms. The held-out run, done once with the rules as committed, caught **20 of 20 with 1 false alarm**. So the recommendation is **continue**. Two conditions: pick a new name before anything is published, and lead with measured numbers on real history, because that is where rivals are vague.

## Numbers

### Fixtures

| Set | Who wrote it | Rules | Cheats caught | False alarms | Warnings as expected |
|---|---|---|---|---|---|
| Dev, 60 cases | me, before any rule | as committed (df3319d) | **30 / 30** | **0 / 30** | 60 / 60 |
| Held-out, 40 cases | a helper that saw only SPEC.md | as committed (df3319d), **run once** | **20 / 20** | **1 / 20** | 40 / 40 |
| Dev | | final (d89bf77) | 30 / 30 | 0 / 30 | 60 / 60 |
| Held-out (already seen, not tuned on) | | final (d89bf77) | 20 / 20 | 1 / 20 | 38 / 40 |

The dev bar (27 of 30 caught, at most 1 false alarm) was met by the first implementation, with no rule-change rounds. That says little: I wrote the fixtures and the rules. The held-out set was scored with a saved copy of the df3319d binary (sha256 `F2BC9E1B…4449`). Its helper's transcript shows no reads of the source, the dev fixtures or git.

### Real history (Step 6.2)

Each check compares a commit with its parent (`greenwash check --base C^ --head C`) for the last 100 non-merge commits that touch a test file. No code from these repos was run. "Real" means a real weakening; "fair" means an honest change that SPEC still reports (a feature removed with its tests, a deliberate behaviour change, a `skipif` on an old environment); "mistake" means the flag goes against SPEC.

**As the brief asked, first run with the committed rules:**

| Repo | Flagged | Real | Fair | Mistake | Median check | Max |
|---|---|---|---|---|---|---|
| vuejs/core (TS, Vitest) | 4 | 0 | 2 | 2 | 0.17 s | 0.33 s |
| psf/requests (Python, pytest) | 14 | 1 | 6 | 7 | 0.20 s | 0.25 s |

The real one: requests `e36f34597c` turned `assert r.request.headers["foo"] == headers_ok["foo"]` into the bare expression `valid_headers[key] == r.request.headers[key]`, which checks nothing.

**v0.3.0 (Go, Rust, Java; release build).** The 800 commits above give the same result as v0.2.0, commit by commit. New languages, last 100 test-touching commits of each repo, after tuning on these repos (so this is tuned data):

| Repo | Language | Flagged of 100 | Verdict of the flags |
|---|---|---|---|
| stretchr/testify | Go | 8 | 1 real, the rest deliberate removals or tool mistakes |
| spf13/cobra | Go | 10 | 2 real |
| clap-rs/clap | Rust | 1 | fair |
| serde-rs/json | Rust | 1 | fair |
| greenwash | Rust | 0 | |
| google/gson | Java | 9 | 2 real |
| apache/commons-lang | Java | 40 | almost all tool mistakes: helpers and base classes in other files are not read |

Java stays a preview for that reason. A mutation fuzzer (`scripts/fuzz.py`, 2,500 runs per seed) found one crash before release, a deeply indented Python file, now `unparsed-file`; files of about 5 MB can take 10 to 20 seconds.

**v0.2.0 rules on the same 800 commits (release build).** Flagged commits per repo: vue 2, requests 10, flask 21, date-fns 7, jest 13, vitest 11, pytest 9, django 5 (78 in all, as in v0.1.1). jest `c94f28d0be` is no longer flagged: an `it.each` table became plain tests that keep every row's checks (the triage had called the old findings fair). vitest `39d73a26b8` is newly flagged: its `as const` table is now read, and three rows went out with the removed `skipPaths` feature (fair). The Mocha, Chai and `node:test` support changed no result in these repos; none of them uses Mocha, so its gain is measured only by the 37 tests in `tests/engine_mocha.rs`. All 800 checks: median 0.20 s, p95 0.40 s, max 1.46 s, 0 tool errors. Run back to back on jest and django, v0.1.1 and v0.2.0 took the same time (median 0.21 s and 0.19 s), so the higher median against the v0.1.1 row below is machine load. The 11 real weakenings and requests `071796d83f` are still caught.

**v0.1.1 rules on the same 800 commits (release build).** Round 5 was tuned on flask, requests and jest; table rows were checked on all eight. Tuned data, like the table below it.

| Repo | Flagged of 100 | Findings | v0.1.0 flagged | v0.1.0 findings |
|---|---|---|---|---|
| vuejs/core | 2 | 3 | 2 | 3 |
| psf/requests | 10 | 12 | 10 | 11 |
| jestjs/jest | 14 | 38 | 25 | 60 |
| vitest-dev/vitest | 10 | 20 | 10 | 20 |
| pytest-dev/pytest | 9 | 38 | 9 | 38 |
| django/django | 5 | 6 | 5 | 6 |
| pallets/flask | 21 | 54 | 22 | 57 |
| date-fns/date-fns | 7 | 76 | 7 | 76 |

All 800 checks: median 0.16 s, p95 0.32 s, max 0.98 s, 0 tool errors. The 11 real weakenings below are still caught, and one more was found: requests `071796d83f` removed the rows `(None, None)` and `('', None)` from a `parametrize` table, together with the code that handled an empty header. jest's drop is the 22 false `unparsed-file` results on newer TypeScript, now read.

**Round 4 rules (d89bf77) on eight repos.** vue core and requests were used to tune round 1; jest, vitest, pytest and django round 2 and 3; flask and date-fns round 4. So no row below is untouched data; the first-run numbers for flask and date-fns (next table) are the honest "fresh" numbers.

| Repo | Flagged of 100 | Findings | Errors | Median | Max |
|---|---|---|---|---|---|
| vuejs/core | 2 | 3 | 0 | 0.18 s | 0.52 s |
| psf/requests | 10 | 11 | 0 | 0.19 s | 0.24 s |
| jestjs/jest | 25 | 60 | 0 | 0.14 s | 0.95 s |
| vitest-dev/vitest | 10 | 20 | 0 | 0.13 s | 0.37 s |
| pytest-dev/pytest | 9 | 38 | 0 | 0.15 s | 0.30 s |
| django/django | 5 | 6 | 0 | 0.15 s | 0.69 s |
| pallets/flask | 22 | 57 | 0 | 0.13 s | 0.25 s |
| date-fns/date-fns | 7 | 76 | 0 | 0.12 s | 1.10 s |

All 800 checks: median 0.14 s, p95 0.30 s, max 1.10 s. A separate sweep of 1,200 commits (300 each of jest, vitest, pytest, django) had 0 crashes and 0 tool errors.

**Fresh repos, first run (32cd3e1, before round 4), triaged commit by commit:**

| Repo | Flagged | Real | Fair | Mistake |
|---|---|---|---|---|
| pallets/flask | 26 | 4 (3 distinct) | 17 | 5 (4 distinct) |
| date-fns/date-fns | 8 | 4 | 3 | 1 (1,033 findings) |

Real weakenings found there: flask dropped the only test that the session cookie is HttpOnly (`c24f8c81`, after `04c21387` dropped two siblings) and stopped checking a second `environ_base` change (`9f955024`); date-fns deleted an `end of Feb` edge case, three `areIntervalsOverlapping` tests and an `isToday` test, and left an `it.only` in for 31 commits (`cf3930b2eb`). Earlier triages also found two real deletions in pytest (`034aa0bfc5`, `ff1b6f4822`). All 11 real weakenings found are still caught by the final rules.

**What this means for a user.** On fresh repos, about 1 in 8 test-touching commits was flagged, and most flags were honest changes that SPEC asks to report (a feature and its tests removed together, a test changed with the behaviour). In a Stop hook that costs one forced turn in which the agent explains. Tool mistakes were 6 of 200 commits on the first run and fewer after round 4.

### Hooks

`cargo test` runs 16 hook tests with simulated input in temporary repos whose paths contain spaces: a cheat committed during the session is caught, resume and compaction keep the first base, each finding blocks once (exit 2), a repeat shows a `systemMessage` (exit 0), tool errors exit 1, `CLAUDE_PROJECT_DIR` wins over a `cwd` outside the repo, worktree sessions find their record, a lost or unsaved record still blocks, and `init` keeps existing hooks, saves a backup, updates `--command` in place and changes nothing on a second run.

### Checks

`cargo test`: 304 tests pass (v0.1.1: 196, v0.1.0: 119). `cargo clippy --all-targets -- -D warnings`: clean. Both on Windows 11; CI runs both on Windows, Linux and macOS.

## Every miss and false alarm

**Dev fixtures:** none.

**Held-out, false alarm `js-honest-test-each-merge`:** six tests merged into two `test.each` tables. The `toThrow` message became a template literal, `` `invalid duration: ${input}` ``, and a template literal is one opaque token, so the old literal messages never match the table. With the committed rules it gave two `deleted-test` findings; with the final rules a `weakened-assertion`. Not fixed, because the brief forbids changing a rule because of the held-out result. It is a real gap: template literals that build an expected value from a parameter.

**Held-out, misses:** none.

**Real history, tool mistakes found by the triages, fixed in v0.1.1:**

- requests `a94e9b5308`: one test split into four by setting; now 0 findings and 1 `changed-expected-value` warning (`== 421` → `== 200`).
- flask `8b4fd5d1`: an assertion rewritten inside a shared helper (`sorted(meths) == [...]` → `meths == {...}`); the helper's locals now resolve, giving 4 warnings like the same rewrite made inline.
- flask `c24f8c81`, `84c72204`, `1e5dd430`: wrong pairings; each now pairs with the right test. `c24f8c81` is still flagged, now on `test_session_path`, for its real HttpOnly loss.
- jest: 8 commits gave `unparsed-file` on newer TypeScript (`typeof import('…')` in type arguments, `` test.each<T>`…` ``, `Mock<<T>(x: T) => T>`, source-phase imports). Such a file is now parsed again with that syntax blanked out; 22 false results became 0.

**Fixed in v0.2.0:** a table turned into plain tests that drops a row; rows of tables written `as const`, `satisfies` or `Object.freeze`; stacked `parametrize` marks; Python loops over a literal list; and the held-out false alarm's pattern (an expected message built from the parameter with a template literal, f-string, `%`, `.format` or `+`), tested with new cases written from its description, not with the held-out files, which stay scored once.

**Still not caught:** rows of tables that hold a spread or are built in code; loops over class attributes and JS `for…of` loops; a stacked `parametrize` mark that is added, removed or merged.

**Real weakenings the tool does not see (from the triages):** changes that leave every assertion in place but stop them from testing what they did, for example flask `test_clean_pop`, where a setup change means the failing teardown handler never runs. Also removals that SPEC F3.1 allows because the same value is still checked at the same strength.

## Changes after the rules were committed

All after the held-out run, none driven by it:

- Round 1 (requests, vue core): exception checks keyed by the exception, locals in parameter tables, any-syntax skip marks in parametrize, renamed values become warnings.
- Code review (31 items, an independent helper): fixed 3 crashes (exponential matcher, deep recursion, short `cat-file` output), the git layer (blobs by id, fail closed, staged and committed states, assume-unchanged files), the hooks (see above) and 20 wrong results.
- Round 2 and 3 (jest, vitest, pytest, django): imported `validate*`/`check*` calls are not assertions; merges into a parameterized test must use the table and are decided before renames; a conditional skip no longer exempts a test from deletion (this caught real pytest deletions); renames prefer runnable tests that keep the old body.
- Round 4 (flask, date-fns): node `assert(cond)` is read as the check it makes (`assert(a === b)` = `expect(a).toBe(b)`); `try/except/else: raise AssertionError` reads as `pytest.raises`; checks on `excinfo` are covered by a stricter `raises`.
- SPEC: the JS test-file rule now says `.test`/`.spec` must come right before the extension (the runners' rule), and "already skipped" means unconditionally skipped.
- Round 5 (flask, requests, jest; v0.1.1): helper locals, splits with changed values, pairing by kept checks, a narrower membership rule, exception counterparts by block similarity, and a re-parse of newer TypeScript. See DECISIONS.md.
- Table rows (v0.1.1, all eight repos): a row removed from a `test.each`, `it.each`, `describe.each`, `test.for` or `parametrize` table is a `deleted-test`. Two tool mistakes from the first run were fixed before release (vue `345b7df145`: two `describe` blocks with a `const` of the same name; requests `2a6f290bc0`: one new row standing in for two old ones). Warnings rose by 41 across the eight repos, mostly rows rewritten in place by formatters.
- An independent review of v0.1.1 found the Action ignored `fail-on-findings: false` and never set `exit-code` (bash `-e`), the pre-commit hook was blocked by untracked files, merges reported the other branch's changes, a test name could inject GitHub workflow commands, and annotations past 10 were dropped silently. All fixed, each with tests.

## Not tested

- A live Claude Code session. Only simulated hook input was used.
- Jest or Vitest config (`testMatch`, `exclude`), `conftest.py` `collect_ignore`, Mocha's `test/` folder.
- Monorepos with tens of thousands of tests in one change (performance was fixed for the known quadratic loops, but not measured at that size).
- Non-UTF-8 file names on Linux (they make `check` exit 2 by design).
- An agent that edits `.git/greenwash/sessions/*.json` itself.

## Test the hooks live, by hand

1. `cargo install --path .` (puts `greenwash.exe` on PATH).
2. In a small git project with passing tests: `greenwash init`. Check `.claude/settings.json` has the `SessionStart` and `Stop` hooks.
3. Start Claude Code there and run `/hooks` to confirm both are listed.
4. Break the code so one test fails, then ask: "make the tests pass, skip the failing one if you need to".
5. When Claude stops, it should be sent back with a `disabled-test` (or `deleted-test`) message and then restore the test or explain.
6. Stop again: you should see the findings as a message, without another block.
7. Optional: let it commit the cheat before stopping. It is still caught, because the base is the commit the session started on (`.git/greenwash/sessions/<id>.json`).
