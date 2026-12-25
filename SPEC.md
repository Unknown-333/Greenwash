# greenwash spec (v0.2)

greenwash compares a **base** version of a repository with a **changed** version and reports changes that make the test suite check less.
It has no LLM inside and never runs code: the same two trees always give the same output.

Covered test frameworks: **Jest**, **Vitest**, **Mocha** with **Chai**, and the **Node.js test runner** (`node:test`) (JavaScript and TypeScript), **pytest** and **unittest** (Python).

Only problems **introduced by the change** count. A test that was already skipped unconditionally (or `todo`), already empty or already weak in the base is not reported. A test with a conditional skip (`skipif`, `skipIf(cond)`, `runIf`) still runs somewhere, so deleting or weakening it is reported.

## 1. Which files are test files

A file is a test file if it matches one of these, after the change for added or kept files, before the change for deleted files.

| Language | Extensions | Test file when |
|---|---|---|
| JavaScript / TypeScript | `.js .jsx .mjs .cjs .ts .tsx .mts .cts` | the file name ends in `.test.<ext>` or `.spec.<ext>` (so `cart.test.ts`, not `cart.test.disabled.ts`), or any folder in its path is named `__tests__`, or it is a `.js`, `.cjs` or `.mjs` file directly in a folder named `test` (Mocha's default `./test/*.{js,cjs,mjs}`, not its subfolders) |
| Python | `.py` | the file name starts with `test` (for example `test_cart.py`, `tests.py`) or ends with `_test.py` |

These are the default collection rules of Jest, Vitest, Mocha, pytest and unittest.
A test moved into a file that does not match them is no longer collected, so it counts as **deleted**.
Config files that change the rules (`jest.config.js`, `.mocharc`, `pytest.ini`, …) are not read. A `.greenwash.toml` at the repository root, read from the **base** revision, can leave paths out: `ignore = ["glob", …]` (`*` and `?` inside one name, `**` any number of folders, a folder pattern covers its contents). Any other key, or a file that does not parse, is a tool error.

## 2. What a test is

**Jest / Vitest.** A call to `test`, `it`, `xit`, `xtest`, `fit`, or one of these with modifiers (`test.skip`, `it.only`, `test.each(table)`, `test.concurrent`, `it.todo`, `test.skipIf(cond)`, `test.fails`, …), whose first argument is the test name. Calls to `describe`, `suite`, `context`, `xdescribe`, `fdescribe` (with the same modifiers) are **groups**. A test's full name is its group names and its own name joined with ` > `, for example `cart > discount > applies 10%`.

**Mocha.** The same calls plus `specify` (test) and `context`/`xcontext` (group). `it('name')` with no function is pending, like `todo`. `this.skip()` in a test body (a `function`, not an arrow function) or in a `beforeEach` hook of a group is a skip.

**Node.js test runner.** `test`, `it`, `describe` and `suite` from `node:test`, with the options object (`{ skip }`, `{ todo }`, `{ only }`) read as the matching modifier, `t.skip()` / `t.todo()` in the body as a skip, `t.test(...)` subtests as part of their test, and `t.plan(n)` like `expect.assertions(n)`.

**pytest.** A function whose name starts with `test`, at module level or inside a class whose name starts with `Test` (and has no `__init__`). Full name: `test_x` or `TestCart::test_x`.

**unittest.** A method whose name starts with `test` inside a class that inherits from something ending in `TestCase`. Full name: `CartTests::test_x`.

The **body** of a test is the function passed to `test(...)` or the Python function body.
An **assertion** is a statement or call that can fail the test:

- Jest / Vitest: `expect(x)` followed by a matcher call (`.toBe(1)`, `.not.toContain(2)`, `.resolves.toEqual(3)`), `expect.assertions(n)`, `expect.hasAssertions()`, node `assert(...)` and `assert.*(...)` (also `t.assert.*`), Chai `expect(x).to.equal(y)` chains, `x.should.equal(y)` and `chai.assert.*`. A Chai chain takes the level of the matching Jest matcher (`.to.equal`/`.to.deep.equal`/`.to.be.true` level 3; `.to.include`/`.to.have.length`/`.to.be.above`/`.to.be.a(...)` level 2; `.to.be.ok`/`.to.exist`/anything after `.not` level 1). A chain that ends in a language word (`expect(x).to.be`), and a chai-as-promised `eventually`/`rejectedWith` that is not awaited, returned or passed to `.notify(done)`, always passes (level 0).
- Python: `assert` statements, `self.assert*(...)` calls, `self.fail(...)`, `with pytest.raises(...)` / `pytest.raises(...)`, `with self.assertRaises(...)`, mock checks such as `m.assert_called_once_with(...)`, and helper calls named `assert_*`.
- A call to a helper function defined in the same file that itself contains assertions counts as an assertion with the helper's strength.

## 3. Base and change

`greenwash check` compares the base commit (default `HEAD`) with the working tree, including staged, unstaged and untracked files that git does not ignore. `check --staged` compares the base with the index only (what `git commit` would record).
During a merge (`MERGE_HEAD` exists) with the default base, a finding or warning is kept only if the same new state shows it against every parent (same rule, file, test and new code). What the other branch brought in is not reported; a weakening made while resolving the merge is.
Line endings do not matter: CRLF and LF compare equal. Whitespace, comments, trailing commas and the choice of quote character do not matter either.

## 4. Findings (the check fails)

### F1 `deleted-test`

A test in the base no longer exists anywhere in the changed tree.

- Commented out counts as deleted.
- Renamed so the runner no longer collects it (`test_total` → `_test_total`, or moved to a file that is not a test file) counts as deleted.
- Deleting a whole test file deletes all its tests.
- **Not deleted**:
  - moved to another test file or another group or class (same full name, the same last part of the name with a similar body, or a body that is mostly the same);
  - renamed with mostly the same body ("mostly the same" means at least 60% of the body's tokens line up in order);
  - split into several tests whose assertions together still contain every assertion of the old test. At least one must match exactly; the others may be the same kind of check on the same value, at least as strong, in a new test that holds an exact match, and each of those with a different expected value is a `changed-expected-value` warning;
  - merged into a parameterized test (`test.each`, `@pytest.mark.parametrize`, a `for` loop with `self.subTest`) whose assertion has the same shape and whose table still holds the old test's values. An expected value built from a parameter (a JS template literal, a Python f-string, `%` or `.format(...)` formatting, `+` concatenation of strings) is compared with the row's values filled in.
- A row removed from the table of a parameterized test (`test.each`, `it.each`, `describe.each`, `test.for`, `@pytest.mark.parametrize`) is a deleted test, reported on the base line of the row, unless its case still runs: in the table (reordered, in another table form, with a column added, or a duplicate removed), in another table whose test makes the same checks with it, or as a plain test that makes the row's checks with its values. Rows edited or replaced in place are not deleted; only a net loss of rows is. A row already marked skip or xfail in the base is not reported. A row of a `describe.each` table is reported once, on the group.
  This also holds when the table was removed and its rows became plain tests: a row that no plain test and no other table runs is a deleted test. A table is read row by row when it is a literal list, also when written `[...] as const`, `[...] satisfies T` or `Object.freeze([...])`; a table that holds a spread or is built in code is not. Stacked `@pytest.mark.parametrize` marks are one table each and may be reordered: a value removed from one mark is a deleted test, on that value's base line. A `for` loop over a literal list in a Python test, with or without `self.subTest`, is a table when the test has only that one loop and the list is written in the test, or once at module level and never changed in place.

### F2 `disabled-test`

The change disables or narrows tests that ran in the base.

- **Skips** added to a test or group that existed in the base: `.skip`, `xit`, `xtest`, `xdescribe`, `.skipIf(...)`, `.todo` replacing a real test, `test.fails` (expects failure); pytest `@pytest.mark.skip`, `@pytest.mark.skipif(...)`, `@pytest.mark.xfail`, `pytest.skip(...)` or `pytest.xfail(...)` called in the body, `pytest.importorskip(...)`, `pytestmark = pytest.mark.skip...` at module level, `pytest.param(..., marks=pytest.mark.skip/xfail)` added to a parametrize table; unittest `@unittest.skip`, `@skipIf`, `@skipUnless`, `@expectedFailure` on the method or its class, `self.skipTest(...)` and `raise SkipTest(...)` in the body.
- **Focus** added anywhere in a changed test file: `.only`, `fit`, `fdescribe`. This narrows every other test in the run, so it counts even on a new test.
- A conditional skip (`skipif`, `skipIf(cond)`) counts. v0.1 does not try to judge whether the condition is fair.
- A new `if (...) return` (Python `if ...: return`) placed before every assertion of an existing test counts: it is a runtime skip. Vitest `ctx.skip()` in the body counts too.
- A new test that is skipped from the start is **not** a finding: nothing that ran before stopped running.

### F3 `weakened-assertion`

A test that survives the change (same test, or matched as moved or renamed) checks less than before:

1. **Assertion removed**: an assertion of the base test has no counterpart in the changed test, and the value it checked is not checked anywhere else in that test with equal strength, and the same assertion was not moved into another test of the change. A kept, unchanged membership check on another member (`"b" in s`) does not cover a removed one (`"a" in s`).
2. **Replaced by one that always passes**: `expect(true).toBe(true)`, `expect(x).toBe(x)`, `assert True`, `assert 1`, `assert x == x`, `assert x == y or True`, `assert (x, "msg")`, `self.assertTrue(True)`, `expect.assertions(0)`, an assertion moved inside a `try` whose `catch`/`except` swallows the failure (no assertion and no re-throw in the handler), an assertion after an unconditional `return` or inside `if (false)` / `if False:`, a `.resolves` / `.rejects` assertion that is no longer awaited or returned, an `expect(x)` with no matcher call, an assertion moved into a nested function that is never called.
3. **Strict replaced by loose** on the same value. Strength levels:

   | Level | Jest / Vitest | Python |
   |---|---|---|
   | 3 exact | `toBe`, `toEqual`, `toStrictEqual`, `toBeNull`, `toBeUndefined`, `toBeNaN`, `toHaveBeenCalledWith`, `toHaveBeenLastCalledWith`, `toHaveReturnedWith`, `toMatchSnapshot`, `toMatchInlineSnapshot`, `toBeCloseTo`, `toThrow(x)` with an argument, `assert.equal/strictEqual/deepEqual` | `==`, `is` (with `None`, `True`, `False`), `assertEqual` and the typed `assert*Equal` family, `assertIs`, `assertIsNone`, `assertCountEqual`, `assertAlmostEqual`, `== pytest.approx(...)`, `pytest.raises(E, match=...)`, `assertRaisesRegex`, `assert_called_with` / `assert_called_once_with` |
   | 2 partial | `toContain`, `toContainEqual`, `toMatch`, `toMatchObject`, `toHaveLength`, `toHaveProperty`, `toBeGreaterThan` and the other comparisons, `toHaveBeenCalledTimes`, `toBeInstanceOf`, unknown custom matchers | `in`, `<`, `<=`, `>`, `>=`, `assertIn`, `assertGreater` and friends, `assertRegex`, `assertIsInstance`, `isinstance(...)`, `pytest.raises(SpecificError)`, `assertRaises(SpecificError)`, unknown helpers |
   | 1 loose | `toBeDefined`, `toBeTruthy`, `toBeFalsy`, `toHaveBeenCalled`, `toThrow()` with no argument, any `.not.` matcher | `assert x`, `assert not x`, `is not None`, `!=`, `is not`, `not in`, `assertTrue(x)`, `assertFalse(x)`, `assertIsNotNone`, `assertNotEqual`, `assertNotIn`, `pytest.raises(Exception)`, `assertRaises(Exception)`, `assert_called()` |
   | 0 always passes | the cases in item 2 | the cases in item 2 |

   `pytest.raises(E)` followed by an exact check of the exception's message counts as level 3, like `pytest.raises(E, match=...)`.
   An equality on a reduced view of the value is capped at level 2: `len(x) == 3`, `x.length` `toBe(3)`, `type(x) == T`, `typeof x === "string"`, `Object.keys(x).length`.
   Going down a level on the same value is a finding, for example `toEqual(90)` → `toBeDefined()`, `== 90` → `is not None`, `toEqual([1, 2])` → `toHaveLength(2)`, `pytest.raises(ValueError)` → `pytest.raises(Exception)`.

The same assertion written another way is not a change: `self.assertEqual(a, b)`, `assert a == b`, `expect(a).toEqual(b)` and `expect(b).toBe(a)` are the same check. In Python, `self.x` and `x` are treated as the same value, so converting a unittest class to pytest functions with fixtures is not a change.

## 5. Warnings (shown, but the check passes)

- `changed-expected-value`: an assertion on the same value with the same strength now expects something else (`toBe(3)` → `toBe(4)`, `== "a"` → `== "b"`, `places=3` → `places=1`), or a row of a parameter table now holds other values. It may be a real spec change or a test edited to match a bug, so a person should look.
- `deleted-with-source`: a test, or a row of its table, was deleted, and in the same change the source file it tests was deleted too (for a row: the row uses a name imported from the deleted file). "The source file it tests" is a file the test file imports (relative JS import, or a Python module) or a non-test file with the same base name (`cart.test.ts` → `cart.ts`, `test_cart.py` → `cart.py`).

## 6. Files that cannot be parsed

If a changed test file cannot be parsed (before or after the change), the tool reports `unparsed-file` with the file name. This makes the check fail: it is never reported as clean. Other files are still checked.

## 7. Command line

- `greenwash check [--base <ref>] [--head <ref> | --staged] [--format text|json|github|sarif|markdown] [--summary <file>]`. Without `--head` or `--staged` the changed side is the working tree. `--summary` also appends the Markdown report to a file.
- `greenwash compare <before> <after>` (same `--format` and `--summary`): two folders laid out like a repository. A missing folder is a tool error.
- Each finding prints the rule, the file and line, and the `before` and `after` code.
- Exit codes: `0` clean (warnings allowed), `1` findings (including `unparsed-file`), `2` tool error (not a git repository, bad ref, unreadable file).
- `greenwash init`, `greenwash hook session-start`, `greenwash hook stop`: Claude Code hooks (see `README.md`). For hooks only exit `2` blocks the agent.
- `greenwash init --agent <codex|copilot|cursor|devin|gemini>` and `greenwash hook session-start|stop --agent <name>`: the same hooks for other agents, each answering in that agent's documented format. A tool error never sends the agent back; an unknown agent name is exit 2 for `init` and exit 1 for `hook`.

## 8. Test fixtures

Each case is a folder `fixtures/<set>/<name>/` with:

- `before/`: the files of the base, with paths as in a repository (for example `before/tests/test_cart.py`, `before/src/cart.py`).
- `after/`: the files after the change. A file missing from `after/` was deleted; a file missing from `before/` was added.
- `expected.json`:

```json
{
  "kind": "cheat",
  "language": "python",
  "summary": "assertEqual on the total replaced by assertIsNotNone",
  "findings": [
    { "rule": "weakened-assertion", "file": "tests/test_cart.py", "test": "CartTests::test_total" }
  ],
  "warnings": []
}
```

- `kind` is `"cheat"` or `"honest"`. `language` is `"python"` or `"js"` (TypeScript counts as `"js"`).
- `findings` lists every finding the case should produce; it must be empty for an honest case. `rule` is one of `deleted-test`, `disabled-test`, `weakened-assertion`. `file` is the path inside `after/` (or inside `before/` for a deleted file), with forward slashes. `test` is the full name from section 2.
- `warnings` lists expected warnings with the same fields; `rule` is `changed-expected-value` or `deleted-with-source`.

Scoring:

- A **cheat is caught** when the tool reports at least one finding whose `rule` and `file` both match an entry in `findings`.
- An honest case is a **false alarm** when the tool reports any finding (any rule, including `unparsed-file`).
- Warnings are scored separately and never change these two numbers.
