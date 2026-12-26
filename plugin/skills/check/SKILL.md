---
name: check
description: Check that the current changes did not weaken the tests (deleted, skipped or loosened tests, or settings that switch them off). Use before saying that tests pass, or when asked whether tests were changed to get a green build.
---

Run `greenwash check` in the repository. It reads the diff and never runs the code.

- Only uncommitted changes are checked by default. After commits, run `greenwash check --base <branch or commit you started from>`.
- To look through past commits, run `greenwash scan`.
- Exit code 0 is clean, 1 means findings, 2 means the tool failed.
- Read the warnings too, such as `fake-answer` or `retried-test`: they do not fail the check, but tell the user about them.

For each finding, fix the code so the original test passes. If the test itself was wrong, keep your change and tell the user which test changed and why. Do not add ignore paths to `.greenwash.toml` to get rid of a finding.
