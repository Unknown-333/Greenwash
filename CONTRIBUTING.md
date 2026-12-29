# Contributing to greenwash

Thanks for helping. Bug reports, small test cases and pull requests are all welcome.

## Set up and check

You need Rust 1.88 or newer and Git.

```
cargo build --locked
cargo test --locked
cargo clippy --all-targets --locked -- -D warnings
cargo run --locked -- fixtures fixtures/dev
```

The last command scores the dev fixtures: how many cheats are caught and how many honest changes are wrongly flagged. CI runs the tests and Clippy on Windows, Linux and macOS.

## How the code is laid out

| Path in `src/` | What it does |
|---|---|
| `main.rs`, `lib.rs` | Command line and library entry points |
| `git.rs`, `lang.rs`, `config.rs` | Read the two trees, parse files, read `.greenwash.toml` |
| `extract_*.rs`, `js_frameworks.rs`, `suite.rs` | Find tests and assertions in each language |
| `analyze.rs`, `helpers.rs`, `locals.rs`, `presence.rs` | Compare the tests before and after |
| `mocks.rs`, `fakes.rs`, `flaky.rs`, `settings.rs`, `snapshots.rs` | Other ways a test suite can be made to check less |
| `report.rs`, `model.rs` | Results and output formats |
| `hooks.rs`, `agents.rs`, `verify.rs` | Hooks for coding agents |
| `scan.rs`, `fixture.rs` | The `scan` and `fixtures` commands |

[SPEC.md](SPEC.md) describes every rule.

## Report a false alarm or a missed cheat

Open an issue with the smallest test file that shows it, **before** and **after** the change, plus:

- what greenwash said and what you expected;
- the output of `greenwash --version`.

Include the source file too if it matters. Please remove anything private first.

## Pull requests

- Branch from `main`.
- Add a test for every change.
- Never weaken, skip or delete tests or fixtures to make a change pass.
- `fixtures/dev` is frozen: do not edit its cases. Put new test cases under `tests/`.
- Do not read or tune rules against `fixtures/heldout`. It is kept to measure the tool on cases it was not built for.
- A new rule that could be noisy must only warn.
- No LLM calls in the tool. The same change must always give the same result.
- Keep [SPEC.md](SPEC.md) and [CHANGELOG.md](CHANGELOG.md) in step with the behaviour.
- Run the four commands above before you open the pull request.
