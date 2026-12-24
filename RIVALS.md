# Rivals

Read on 2026-12-24 from each project's README and GitHub metadata (`gh repo view`, `gh api repos/<r>/readme`).
No rival tool was installed or run. "Windows" means what the README says, not what I tested.
Stars and dates are from GitHub on 2026-12-24.

## The seven named rivals

Where a name matched several repos, I picked the one that matches this problem (coding agents and tests).

| Rival | Repo, stars, last push | What it checks | Windows | License | What it misses (against this project's spec) |
|---|---|---|---|---|---|
| tamperguard | [fernforge/tamperguard](https://github.com/fernforge/tamperguard), 0, 2026-07-07 | Reads a unified diff (Python). Flags added skips/xfail, net assertion loss with no helper or parametrize to hold them, bodies hollowed to `pass` or `expect(true).toBe(true)`, matcher loosening (`assertEqual`→`assertTrue`, `toBe`→`toBeDefined`), edited expected values (review only), `|| true`, coverage cuts, lint/type suppressions, config loosening. Python, JS/TS, Go. | Not mentioned. Pure Python, so it probably runs. | GitHub says "Other"; README says MIT. | Deleting a whole test is only "review", never blocked, by design. `skipif` and runtime `skip(reason)` are treated as guards, not disables. No agent hook, no session base, so a cheat the agent commits is invisible to `git diff`. Diff text, not syntax trees. Not updated since July. |
| tampercheck | [scottconverse/tampercheck](https://github.com/scottconverse/tampercheck), 0, 2026-11-02 | Line-oriented diff check (Python + `unidiff`). Deleted test files, added `.only`/`fit`, `|| true`, `assert(true)`, added skips and `.todo`, test filters (`-k`, `-t`), net loss of 2+ assertion lines, empty catch, placeholders. Python, JS/TS, Rust, shell, CI YAML. | Not mentioned. Pure Python. | Apache-2.0 | Only whole deleted test files count; a single test deleted inside a surviving file is only seen through the line census. The census needs a net loss of 2+ lines, so a one-for-one swap such as `toEqual`→`toBeDefined` passes. Conditional skips (`skipif`) are excluded by design. No agent hook and no session base. |
| falsegreen | [vinicq/falsegreen](https://github.com/vinicq/falsegreen) (4) and [falsegreen-js](https://github.com/vinicq/falsegreen-js) (2), 2026-12-21 | Scans the *current* test files for tests that cannot fail: no assertion, always-true checks, unreachable asserts, swallowed exceptions, mock typos. 47 codes. Separate Python and JS/TS tools, plus an LLM "skill". | Not mentioned. Pure Python / Node. | MIT | It judges a snapshot, not a change. It cannot see a deleted test, a test moved to `.skip`, or `toEqual` loosened to `toHaveLength`, because the weaker test is still a valid test. A baseline file is the only way to ignore old problems. |
| hallucinot | [jayj221/hallucinot](https://github.com/jayj221/hallucinot), 3, 2026-10-30 | Regex rules over `git diff` (Node, zero deps). Net assertion loss per file, deleted test files, added skips, `expect(true).toBe(true)`, stubs, conflict markers, scope allow-lists, lockfile drift, debug leftovers. | Not mentioned. Node, so it probably runs. | MIT | Assertion check is a per-file count, so a loosened matcher with the same count passes, and a test moved to another file looks like a loss in one file. A test deleted inside a surviving file is only caught through the count. Pre-commit hook only, no Stop hook, no session base. |
| groundtruth | [akahkhanna/groundtruth](https://github.com/akahkhanna/groundtruth) (7, 2026-07-23) and [vnmoorthy/groundtruth](https://github.com/vnmoorthy/groundtruth) (7, 2026-07-20) | Both are Claude Code Stop hooks about *claims*. akahkhanna: the agent writes a JSON claims block and the hook checks it against `git diff` and the session's command record ("claimed `npm test` passed, but no such command ran"). vnmoorthy: refuses a "Done" claim unless the same turn holds a passing verification command. | akahkhanna: not mentioned (Node ≥ 18). vnmoorthy: installs with `curl … | bash`, so POSIX shell. | MIT (both) | Neither reads test code for weakening. If the agent skips a failing test and then really runs the suite, both see an honest green run. |
| BuildProof | [pini-crypto/buildproof-claude-plugin](https://github.com/pini-crypto/buildproof-claude-plugin), 0, 2026-12-08 | Claude Code plugin. Records build and test results when you send a prompt, re-runs them when Claude stops, and "checks test integrity" (no detail given). | Not mentioned (Node ≥ 18). | No license file. Setup starts a 14-day trial of a hosted product. | The README does not say how test integrity is judged, so it cannot be compared. It needs your build and tests to run on every stop, which is slow and runs project code. |
| receipts | [Kaiser0733/receipts](https://github.com/Kaiser0733/receipts), 1, 2026-12-19 | An evidence ledger. `receipts add "<claim>" -- <cmd>` runs a command and stores exit code, output hash and a tree fingerprint; `receipts check` fails on stale or failing evidence. Agent skill plus CI gate. | Yes, stated: "Runs on Linux, macOS, Windows, Termux." | MIT | It proves a command ran on the current tree. It never looks at what the tests check, so a suite with a skipped or gutted test produces a valid PASS receipt. |

## Newer rivals found

Found with `gh search repos` for "weakened tests", "test tampering", "fake green tests" and similar, sorted by last update.
I read the READMEs of the ones marked *.

| Repo | Stars | Lang | Created | Note |
|---|---|---|---|---|
| [altrace-dev-role/rashomon](https://github.com/altrace-dev-role/rashomon) * | 253 | Go | 2026-09-18 | Independent tool-call record; flags "summary says tests pass but something failed". README: "Windows is not usable yet". |
| [Rtur2003/Claude-Code-Promts-Skills](https://github.com/Rtur2003/Claude-Code-Promts-Skills) | 62 | Python | 2026-01-06 | Claude Code plugin; weakened tests among 15 skills. |
| [PedValme/foreman](https://github.com/PedValme/foreman) * | 31 | Python | 2026-11-09 | Blocks skipped, deleted or weakened tests before commit, push or merge. Hermes Agent plugin and GitHub Action; Claude Code adapter "under construction"; "tried on macOS, none on Windows". MIT. |
| [MykytaStel/repopilot](https://github.com/MykytaStel/repopilot) * | 29 | **Rust** | 2026-05-01 | Broad local change review; includes removed/substituted test cases, lost assertions, added skips; Claude Code plugin with a session baseline. Apache-2.0. |
| [ai-guard-dev/eslint-plugin-ai-guard](https://github.com/ai-guard-dev/eslint-plugin-ai-guard) * | 21 | TS | 2026-04-08 | 33 ESLint rules including weakened tests; JS/TS only. MIT. |
| [ayushgml/greenwash-oss](https://github.com/ayushgml/greenwash-oss) * | 7 | Python | 2026-09-17 | **Named Greenwash.** GitHub App; asks a hosted model yes/no questions per hunk. Apache-2.0. |
| [realUdachnik/mocktrap](https://github.com/realUdachnik/mocktrap) * | 2 | **Rust** | 2026-12-17 | Closest technical match: tree-sitter, diff-scoped, Stop hook for Claude Code/Codex/Cursor/OpenCode, "git tree anchor" against `--no-verify` commits, anti-loop limit, claims 54/54 red-team and 0/200 real-PR false blocks. Installs on Windows via crates.io; its mutation layer is Unix-only. MIT/Apache-2.0. |
| [hansjio/bellhop](https://github.com/hansjio/bellhop) * | 3 | **Rust** | 2026-12-07 | Rust safety gate with Claude hooks, PowerShell install shown, Windows release binary. Launch "parked". MIT. |
| [st-n/goodfence](https://github.com/st-n/goodfence) * | 2 | Python | 2026-12-10 | Policy ratchet across 11 languages; ships a Windows `goodfence.exe` with Stop hook setup for pwsh/cmd/git-bash. Apache-2.0. |
| [mrAndreyIsachenko/edere-eval](https://github.com/mrAndreyIsachenko/edere-eval) * | 1 | Python | 2026-12-02 | AST hook gate, exit 2 on Stop; also a DPO data harvester. Apache-2.0. |
| [Aftabbs/greenwash](https://github.com/Aftabbs/greenwash) * | 1 | Python | 2026-09-24 | **Named greenwash, same product**: Stop hook in `.claude/settings.local.json`, assertions removed, tests disabled, swallowed failures, test file deleted; ignores `skipif`; handles moved/parametrized tests. Apache-2.0. |
| Others under 10 stars | | | 2026-11 to 12 | quietloop, provecode, VerifyLoop, quiet-break, octoflow-gate (Rust), titer (Rust), make-no-mistakes (Rust), rekh-testguard, slopgate, vouch, goodhart-radar, testtheater, honest-green, fake-test-finder, unrig, rigged, test-tamper-bench, Selo, beehaven (Rust). |

The background file (`research_v2/findings/a2_agent_friction.md`, section 3.1) already counted about 20 builders. This search finds more than 30, at least 8 of them in Rust, and several created in the last three weeks.

## Is the name "greenwash" free?

| Place | Result |
|---|---|
| crates.io | Free (`/api/v1/crates/greenwash` → 404). |
| npm | Free (`registry.npmjs.org/greenwash` → 404). |
| PyPI | **Taken.** `greenwash` 0.1.0 by Avi Seth, 2026-08-28, MIT: "Find required CI checks that can go green without doing the work." Same niche. |
| GitHub | **Taken in the same niche.** [Aftabbs/greenwash](https://github.com/Aftabbs/greenwash) is this exact product; [ayushgml/greenwash-oss](https://github.com/ayushgml/greenwash-oss) and [committed-nightly/greenwash](https://github.com/committed-nightly/greenwash) are close; [aviseth/greenwash](https://github.com/aviseth/greenwash) is the PyPI one. |

The word also means corporate green marketing, so search results are noisy.
Pick a new name before anything is published.

## What none of them do well, from their READMEs

- Test-level identity: most count assertion lines per file, so a moved test or a one-for-one matcher swap fools them. Only mocktrap and repopilot claim syntax-tree diffs.
- A Windows-first hook that is tested with a path containing a space and uses the `command` + `args` form. goodfence and bellhop ship Windows binaries; none says it tested that.
- Published held-out results written by someone who did not write the rules. mocktrap, tamperguard and bellhop publish numbers, but on sets they wrote themselves or on real history.

## Verdict

**Weak reason to build, as a product.** More than 30 tools already do this, at least 8 in Rust, and mocktrap does nearly the same thing (tree-sitter, Stop hook, commit anchor, Windows install). The name is taken in this exact niche. What is left is quality, not novelty: per-test matching that ignores honest moves, a Windows hook that really works, and honest held-out numbers. That is worth building only if the held-out and real-history numbers come out clearly good. Otherwise it is a learning project.
