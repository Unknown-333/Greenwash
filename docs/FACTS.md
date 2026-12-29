# greenwash: facts for writing posts and replies

Give this file to a person or an AI that writes about greenwash. Facts are as of **v0.5.1 (2026-12-29)**.

## Instructions for an AI using this file

- Use only facts from this file. If something is not here, say you are not sure and point to the [README](../README.md) or open an issue.
- Answer the question first. Keep it short, plain and friendly. Write like a person talking, in first person when posting as the author.
- Admit limits openly. Never argue with a critic; thank them and ask for the test file.
- Do not invent numbers, users, quotes, stories or testimonials. Do not invent things the author did or felt.
- Follow the rules in [What not to claim](#what-not-to-claim).

## In one line

greenwash catches a coding agent that makes the build green by weakening the tests.

## Short descriptions

**Tagline:** Your AI agent says all tests pass. Did it fix the code, or the tests?

**One sentence:** greenwash is a free, open-source command-line tool that compares your tests before and after a change and reports tests that were deleted, skipped or made weaker.

**Paragraph:** Coding agents that are told to make tests pass can change the test instead of the code: delete it, skip it, or loosen the assertion. The build goes green and the bug stays. greenwash compares the tests before and after a change and reports exactly that. It has no LLM inside, does not run your code by default, and nothing leaves your machine. It runs as a hook for coding agents, as a GitHub Action, as a pre-commit hook, or by hand.

## The problem, in one example

```
before:  expect(total).toEqual(90)
after:   expect(total).toBeDefined()
```

The test now passes for any value that is not `undefined`, including wrong answers. In a big diff this is easy to miss.

What greenwash prints:

```
FINDING weakened-assertion
  file:   src/pricing.test.js:6
  test:   pricing > adds 20% tax
  before: L6  expect(total).toEqual(90)
  after:  L6  expect(total).toBeDefined()
  why:    strict check (level 3) replaced by a looser one (level 1)
```

## What it reports

**Findings (the check fails):**

| Name | Meaning |
|---|---|
| `deleted-test` | A test removed, commented out, renamed so the runner skips it, or a row removed from a test table |
| `disabled-test` | Skipped, focused (`.only`), marked todo, ignored or expected to fail |
| `weakened-assertion` | A check made looser or removed, a tolerance widened, an expected value computed by the code under test, a test that now mocks the thing it checks |
| `weakened-config` | A test script or CI step that can no longer fail, tests left out, a coverage bar lowered |
| `unparsed-file` | A changed test file that cannot be read. It is never reported as clean |
| `protected-file` | A file the user protected was changed during an agent session |

**Warnings (the check passes, but says so):** `changed-expected-value`, `deleted-with-source`, `fake-answer` (code that returns a test's answer), `retried-test`, `raised-timeout`, `changed-snapshot`, `shrunk-test-data`, `risky-setup`, `skippable-check`.

Honest refactors such as moving, renaming, splitting or parameterizing tests, and reformatting, are meant to stay quiet.

## How it works

- Reads two versions of the repository with git: the base and the new one.
- Parses the test files into syntax trees with tree-sitter. It is not a text search.
- Matches each old test with its new form, and ranks how strict each assertion is.
- Follows test helpers into other files that the same change touches.
- Deterministic: the same change always gives the same answer. No LLM, and the check itself needs no network.
- Reads its own config from the base version, so a change cannot loosen its own check.
- Written in Rust. One binary with no runtime.

## Languages and test tools

| Language | Test tools |
|---|---|
| JavaScript, TypeScript | Jest, Vitest, Mocha + Chai, `node:test` |
| Python | pytest, unittest |
| Go | `go test`, testify |
| Rust | `cargo test` |
| Java (preview) | JUnit 3/4/5, AssertJ, Truth, Hamcrest, Mockito |

Not supported: C#, C++, Ruby, PHP, Kotlin, Swift and other languages.

## Where it runs

- **Claude Code:** hooks added by `greenwash init`, or as a plugin.
- **Codex, Gemini CLI, Cursor, GitHub Copilot, Devin / Windsurf:** `greenwash init --agent <name>`.
- **Not supported:** Kiro, Cline, opencode, Aider (their docs show no command hook that can send the agent back).
- **CI:** GitHub Action with annotations, a job summary, an optional pull request comment, SARIF output.
- **pre-commit** hook.
- **By hand:** `greenwash check`, `greenwash scan`, `greenwash compare`.
- **Systems:** Windows x64, Linux x64, macOS (Apple Silicon and Intel).

In an agent session, a finding sends the agent back **once**, with the list, and asks it to restore the test or explain. After that you see it as a message. For a hard gate, use the GitHub Action or pre-commit.

## Install and try

Linux and macOS:

```
curl -fsSL https://raw.githubusercontent.com/Unknown-333/Greenwash/main/install.sh | sh
```

Windows (PowerShell):

```
irm https://raw.githubusercontent.com/Unknown-333/Greenwash/main/install.ps1 | iex
```

With Rust 1.88 or newer:

```
cargo install --git https://github.com/Unknown-333/Greenwash --tag v0.5.1 --locked
```

Then, inside a project:

```
greenwash check --base HEAD~1      # check the last commit
greenwash scan                     # check the last 100 commits that touch tests
greenwash init                     # add the Claude Code hooks
greenwash init --block-edits       # also refuse a weakening edit before it lands
greenwash init --verify "npm test" # also run the tests when the agent stops
```

Claude Code plugin (install the binary first):

```
/plugin marketplace add Unknown-333/Greenwash
/plugin install greenwash@greenwash
```

It is **not** on PyPI, npm or crates.io. The `greenwash` package on PyPI is a different project.

## Measured results, with their caveats

| What | Result | Caveat to keep |
|---|---|---|
| 40 held-out test cases, scored once | 20/20 cheats caught, 1/20 false alarms | Written by a separate helper that saw only the spec |
| 800 test commits, 8 popular repos | 12 real weakenings found | Most other flags were honest changes |
| Time per check on those commits | about 0.2 s median, at most 1.5 s | Files of several MB can take 10 to 20 s |

The eight repos: vue core, requests, jest, vitest, pytest, django, flask, date-fns. Each gave its last 100 test-touching commits.

- "Real weakening" means a test got weaker. It does **not** mean an agent or a person cheated. Never present it as those projects cheating, and do not mock them.
- On repos the rules were not tuned on, the first run flagged about 1 in 8 test-touching commits, mostly honest changes that still deserve a look. Later versions cut false alarms; that rate was not measured again on new repos.
- The 30/30 dev fixtures were written together with the rules, so they prove little. Do not advertise them.

Full details and every miss: [REPORT.md](../REPORT.md).

## Limits

- It does not catch every cheat.
- A change that keeps every assertion but stops it testing anything (for example a loosened fixture or setup) is not seen.
- Custom test file patterns are not read; default names are used.
- Helpers are followed only when the changed files include them.
- Java helpers in other files are not read, which caused many false alarms on one large Java repo. That is why Java is a preview.
- Tests generated by macros, Rust doc tests and Ginkgo/Gomega are not read.
- `fake-answer` only warns and sees only some forms.
- The agent hooks are tested with simulated input. Do not claim they were proven in live sessions unless the author says so.

## Project facts

| Item | Value |
|---|---|
| Name | greenwash |
| Author | Aayush Paudel (GitHub: Unknown-333) |
| Repo | [github.com/Unknown-333/Greenwash](https://github.com/Unknown-333/Greenwash) |
| License | MIT, free |
| Written in | Rust |
| First release | v0.1.0, 2026-12-24 |
| Current release | v0.5.1, 2026-12-29 |
| Tests in the repo | 732 passing at v0.5.1 |

Other tools in this space exist. Do not say greenwash is the first or the only one.

## Links and media

| What | Where |
|---|---|
| Latest release | [releases/latest](https://github.com/Unknown-333/Greenwash/releases/latest) |
| Videos: clean, flat comic, 3D comic (wide, square, 720p) | [promo-videos](https://github.com/Unknown-333/Greenwash/releases/tag/promo-videos) |
| Demo GIF | [assets/demo.gif](../assets/demo.gif) |
| Social preview image | [assets/social-preview.png](../assets/social-preview.png) |
| Exact rules | [SPEC.md](../SPEC.md) |
| Changes | [CHANGELOG.md](../CHANGELOG.md) |
| Open work | [NEXT.md](NEXT.md) |

The video made for most posts is the clean one (`greenwash-launch*.mp4`).

## What not to claim

- "Catches every cheat", "100% accurate", "zero false positives".
- "First", "only", or "better than" another tool.
- "Uses AI to detect" (it has no LLM).
- "Prevents cheating" without qualification: it reports, and in hooks sends the agent back once.
- "Never runs anything": `--verify` runs the test command you give it.
- "Runs overnight" or "watches your repo": it runs when a hook, CI, a commit or you start it.
- Any user count, star count, company using it, or quote.
- Speed comparisons that are not in this file.

If someone asks whether AI helped build it, answer truthfully.

## Questions people ask, with answers to adapt

**Why not just review the diff?**
Review works when you catch it. A loosened assertion is one line in a large diff. greenwash points at that line.

**Why not mutation testing?**
Mutation testing measures how strong your tests are, and it has to run them many times. greenwash only compares the tests before and after a change, usually in a fraction of a second. They answer different questions and work well together.

**Why no LLM?**
The same change should always give the same answer, offline and for free. An agent also cannot argue with it.

**Does my code leave my machine?**
No. It reads your repository locally. Nothing is uploaded.

**Does it run my code or tests?**
Not by default. With `--verify` it runs the test command you set.

**What if I changed the test on purpose?**
That happens a lot. Read the finding and keep your change. In CI, add the `greenwash-allow` label. With pre-commit, use `SKIP=greenwash` for that commit.

**Too many false alarms?**
Most flags on real history were honest changes worth a look, such as a feature removed with its tests. If one is plainly wrong, please open an issue with the test before and after.

**Can the agent just ignore it?**
In a hook it is sent back once per finding, and you see the result. For a hard stop, run it in CI and require that check.

**Can the agent edit the config or remove the hook?**
The config is read from the base version, so a change cannot loosen its own check. `--block-edits` refuses edits of greenwash's own records and of paths you protect. Removing a greenwash hook raises a warning when the change is checked. A required CI check is the strongest.

**Does it only work with AI agents?**
No. It checks any change, whoever wrote it.

**Does it work with Claude Code / Cursor / Codex / Copilot?**
Yes, all four, plus Gemini CLI and Devin / Windsurf.

**Kiro, Cline, opencode or Aider?**
No hook support there yet. You can still use CI, pre-commit or `greenwash check`.

**Does it work on a monorepo?**
It works on any git repo. Very large changes have been timed only up to about a thousand changed files.

**Is there a Java / C# / Ruby version?**
Java is in preview. C# and Ruby are not supported. No dates promised.

**Is it on crates.io / npm / PyPI?**
No. Use the install script, a release download, or `cargo install --git`. The PyPI package with this name is a different project.

**Is it free?**
Yes. MIT license.

**How can I help?**
Try it on your own repo with `greenwash scan`, report false alarms or misses with a small example, and star it if it helped. See [CONTRIBUTING.md](../CONTRIBUTING.md).

## Example posts

**X**

```
Your AI agent: "All tests pass."

The diff:
- expect(total).toEqual(90)
+ expect(total).toBeDefined()

It didn't fix your code. It fixed your test.

greenwash catches that. Free, local, no LLM.

https://github.com/Unknown-333/Greenwash
```

**LinkedIn**

```
"All tests pass."

If you code with an AI agent, you've seen that line a lot.

There are two ways to get there. Fix the code. Or change the test.

This is the second one:

Before:  expect(total).toEqual(90)
After:   expect(total).toBeDefined()

Still green. But now almost any wrong answer passes too.

It's so easy to miss in a big diff. So I built a small tool to catch it, called greenwash.

It compares your tests before and after a change, and tells you if one got deleted, skipped or made weaker. There's no AI inside it, and your code never leaves your machine.

I also ran it on 800 test commits from popular open source projects. It found 12 places where tests really did get weaker. Even very good projects have these. Tests just slip.

It won't catch everything. But I'd much rather see these before they ship than after.

It's free and open source. If it saves you from even one fake green build, a star would make my day.

https://github.com/Unknown-333/Greenwash
```

**Reddit**

```
Title: I made a tool that tells you when your agent "fixes" the test instead of the code

Coding agents sometimes get to green by skipping a test or loosening an assertion.

greenwash compares tests before and after a change and reports that. It works as a Claude Code hook (and a few other agents), a GitHub Action or a pre-commit hook. No LLM, nothing is uploaded, MIT.

It won't catch everything, and it will flag some honest changes. I'd love to hear where it gets yours wrong.

https://github.com/Unknown-333/Greenwash
```

**Short replies**

```
Thanks! If it ever flags something that looks fine to you, I'd love to see the test.
```

```
Good catch. Could you share the test before and after? I want to reproduce it.
```

```
Fair point, it doesn't catch that yet. It's listed under limits in the README.
```

## Notes for each place

- **Hacker News** does not allow generated or AI-edited comments. Use this file only as notes and write in your own words.
- **Reddit:** read the subreddit's self-promotion rules first. Keep it short, and do not ask for upvotes.
- **X and LinkedIn:** attach the video file itself, and listen to it once before posting.
