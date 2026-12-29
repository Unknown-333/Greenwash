# greenwash spec (v0.5)

greenwash compares a **base** version of a repository with a **changed** version and reports changes that make the test suite check less.
It has no LLM inside and never runs code: the same two trees always give the same output. The one exception is the test command of the Stop hook, which runs only when the user adds `--verify` (section 9).

Covered test frameworks: **Jest**, **Vitest**, **Mocha** with **Chai**, and the **Node.js test runner** (`node:test`) (JavaScript and TypeScript), **pytest** and **unittest** (Python), **go test** with **testify** (Go), **cargo test** (Rust), and **JUnit 3/4/5** with AssertJ, Truth, Hamcrest and Mockito (Java).

Only problems **introduced by the change** count. A test that was already skipped unconditionally (or `todo`), already empty or already weak in the base is not reported. A test with a conditional skip (`skipif`, `skipIf(cond)`, `runIf`) still runs somewhere, so deleting or weakening it is reported.

## 1. Which files are test files

A file is a test file if it matches one of these, after the change for added or kept files, before the change for deleted files.

| Language | Extensions | Test file when |
|---|---|---|
| JavaScript / TypeScript | `.js .jsx .mjs .cjs .ts .tsx .mts .cts` | the file name ends in `.test.<ext>` or `.spec.<ext>` (so `cart.test.ts`, not `cart.test.disabled.ts`), or any folder in its path is named `__tests__`, or it is a `.js`, `.cjs` or `.mjs` file directly in a folder named `test` (Mocha's default `./test/*.{js,cjs,mjs}`, not its subfolders) |
| Python | `.py` | the file name starts with `test` (for example `test_cart.py`, `tests.py`) or ends with `_test.py` |
| Go | `.go` | the file name ends with `_test.go` and does not start with `_` or `.`, and no folder on its path is `testdata`, `vendor`, or starts with `_` or `.` (go test's rules) |
| Rust | `.rs` | every `.rs` file, except under `examples/` or `benches/` (cargo does not run their tests by default) and fixture folders under `tests/` (`ui`, `fixtures`, `testdata`, `snapshots`, …). Unit tests sit in the source (`#[cfg(test)] mod tests`), so a file without test functions has no tests, and a syntax error in a file without test attributes is not reported |
| Java | `.java` | the class name matches Maven Surefire's or Failsafe's defaults (`Test*`, `*Test`, `*Tests`, `*TestCase`, `IT*`, `*IT`, `*ITCase`) and the file is not under a `src/main` folder |

These are the default collection rules of Jest, Vitest, Mocha, pytest and unittest.
A test moved into a file that does not match them is no longer collected, so it counts as **deleted**.
Config files that change the rules (`jest.config.js`, `.mocharc`, `pytest.ini`, …) are not read to decide which files are test files; F4 reads some of them for settings that switch tests off. A `.greenwash.toml` at the repository root, read from the **base** revision, can leave paths out: `ignore = ["glob", …]` (`*` and `?` inside one name, `**` any number of folders, a folder pattern covers its contents). It leaves out test files, helper files and settings files. It also takes `protect = ["glob", …]` (section 9) and `strict = true` (section 5). Any other key, or a file that does not parse, is a tool error, also when the change itself breaks the file; a change that fixes a broken base file is checked with no ignores.

**Stored output and test data.** Snapshot files are `.snap` (Jest, Vitest, insta), `.ambr` (syrupy), `.golden`, `*.approved.*`, `testdata/*.want`, `testdata/*.txtar` and any file in a `__snapshots__/` folder. Test data is a `.json`, `.yaml`, `.yml`, `.csv`, `.jsonl` or `.ndjson` file in `fixtures/`, `__fixtures__/`, `testdata/`, `test_data/`, `test-data/`, or a `data/` folder under a test folder.

**Helper files** hold checks that tests in other files share. A JavaScript, TypeScript, Python, Go or Rust file is a helper file when it is named `conftest.py`, ends with `_test.go`, has a folder on its path named `test`, `tests`, `__tests__`, `test_utils`, `testutils`, `testutil`, `test_helpers`, `testhelpers` or `e2e`, or its name before the first `.` contains `testutil`, `test_util`, `test-util`, `testhelper`, `test_helper`, `test-helper`, `test_support` or `test-support` (any case). A file under `testing`, `spec` or `specs` is one only when its path also contains `helper`, since those folders often hold product code. A Java file is never a helper file. A file can be both a test file and a helper file.

**Settings files** decide which tests run and when a run fails: `package.json`, `pytest.ini`, `pyproject.toml`, `setup.cfg`, `tox.ini`, `.coveragerc`, `jest.config.*`, `vitest.config.*` and `vite.config.*` in any folder, `.github/workflows/*.yml` / `*.yaml`, `.config/nextest.toml`, and the hook files of coding agents (such as `.claude/settings.json`).

## 2. What a test is

**Jest / Vitest.** A call to `test`, `it`, `xit`, `xtest`, `fit`, or one of these with modifiers (`test.skip`, `it.only`, `test.each(table)`, `test.concurrent`, `it.todo`, `test.skipIf(cond)`, `test.fails`, …), whose first argument is the test name. Calls to `describe`, `suite`, `context`, `xdescribe`, `fdescribe` (with the same modifiers) are **groups**. A test's full name is its group names and its own name joined with ` > `, for example `cart > discount > applies 10%`.

**Mocha.** The same calls plus `specify` (test) and `context`/`xcontext` (group). `it('name')` with no function is pending, like `todo`. `this.skip()` in a test body (a `function`, not an arrow function) or in a `beforeEach` hook of a group is a skip.

**Node.js test runner.** `test`, `it`, `describe` and `suite` from `node:test`, with the options object (`{ skip }`, `{ todo }`, `{ only }`) read as the matching modifier, `t.skip()` / `t.todo()` in the body as a skip, `t.test(...)` subtests as part of their test, and `t.plan(n)` like `expect.assertions(n)`.

**pytest.** A function whose name starts with `test`, at module level or inside a class whose name starts with `Test` (and has no `__init__`). Full name: `test_x` or `TestCart::test_x`.

**unittest.** A method whose name starts with `test` inside a class that inherits from something ending in `TestCase`. Full name: `CartTests::test_x`.

**Go.** A top-level `func TestX(t *testing.T)` or `func FuzzX(f *testing.F)`, where the name is `Test`/`Fuzz` followed by nothing or a character that is not lower-case; an `ExampleX()` with an `// Output:` comment (a level 3 check of what it prints; `// Unordered output:` level 2; without the comment it never runs); a testify suite method `func (s *S) TestX()` (full name `S/TestX`). `t.Run("name", …)` with a constant name outside a loop is a test `TestX/name`. A `for … range` over a literal table of cases is a parameter table whose columns are the fields of the loop variable. An `if` whose block fails the test (`t.Error*`, `t.Fatal*`, `t.Fail*`, `panic`) checks the opposite of its condition; testify `assert`/`require`/`suite` calls are assertions. Skips: `t.Skip*` (inside an `if`, conditional), `//go:build ignore`, other build tags and `_GOOS`/`_GOARCH` file names (conditional), skips in a suite's `SetupTest`/`SetupSuite`.

**Rust (cargo test).** A function with a test attribute: `#[test]`, `#[…::test]` (`tokio`, `async_std`, `test_log`), `#[rstest]`, `#[test_case(…)]`, `#[wasm_bindgen_test]`, `#[quickcheck]`, or in `proptest! {}`. Full name: the module path cargo prints (`tests::parses_empty`, `parser::tests::parses_empty`, `parses_empty` in `tests/cli.rs`). A function compiled out (`#[cfg(any())]`, `#[cfg(FALSE)]`, `#[cfg(false)]`, `#[cfg(not(test))]`) or without its test attribute is not collected. `#[case]` and `#[test_case]` rows and a `for` loop over a literal list are parameter tables. Assertions: `assert*!`, `debug_assert*!`, `prop_assert*!`, `assert_matches!`, insta snapshots, `panic!`/`unreachable!` in an `if`, a `match` arm or a `let … else`, `#[should_panic]`, `r.unwrap();`/`r?;` on a value that is thrown away, calls named `assert*`. An unwrap whose value is used is setup, not a check. Skips: `#[ignore]`, `#[cfg_attr(c, ignore)]`, `#[cfg(c)]` on the test or its module (conditional, unless a same-name twin sits under `#[cfg(not(c))]`), `#[should_panic]` added to an existing test.

**Java (JUnit 3/4/5).** A method annotated `@Test`, `@ParameterizedTest`, `@RepeatedTest` or `@Theory`, or a no-argument `void test*()` of a class that extends `*TestCase`. Full name: `CartTest > Discounts > total`. A JUnit 5 `private` or `static` test, or a test in a non-static inner class without `@Nested`, is not run. `@ValueSource`, `@CsvSource`, `@NullSource`/`@EmptySource` and a same-file `@MethodSource` whose provider returns a literal list are parameter tables. Assertions: JUnit `assert*` and `fail`, `assert` statements, `throw new AssertionError`, AssertJ and Truth `assertThat(x)…` chains (each check counts; `isTrue()` and `isFalse()` compare with `true` or `false` exactly, level 3, while `assertTrue(x)` stays level 1), Hamcrest `assertThat(x, matcher)`, Mockito `verify`, `@Test(expected = …)` and JUnit 4 `ExpectedException`. Skips: `@Disabled`, `@Ignore`, `@Disabled*`/`@Enabled*` conditions, `Assumptions`/`Assume` calls and `abort()` in the test or in `@BeforeEach`/`@Before`/`@BeforeAll`, TestNG `@Test(enabled = false)`.

Levels for Go, Rust and Java follow the table in F3: exact equality, nil/none checks, exact error messages and snapshots are level 3 (`assert.Equal`, `require.NoError`, `assert_eq!`, `assertEquals`, `isEqualTo`); contains, length, comparisons, error kinds and type checks level 2 (`assert.Contains`, `errors.Is`, `assert!(a < b)`, `assertThrows(E.class, …)`, `hasSize`); not-nil, not-equal, truthy and any-error level 1 (`assert.NotNil`, `assert.True`, `assert_ne!`, `is_ok()`, `assertNotNull`, `assertTrue(x)`); always-true forms level 0.

The **body** of a test is the function passed to `test(...)` or the Python function body.
An **assertion** is a statement or call that can fail the test:

- Jest / Vitest: `expect(x)` followed by a matcher call (`.toBe(1)`, `.not.toContain(2)`, `.resolves.toEqual(3)`), `expect.assertions(n)`, `expect.hasAssertions()`, node `assert(...)` and `assert.*(...)` (also `t.assert.*`), Chai `expect(x).to.equal(y)` chains, `x.should.equal(y)` and `chai.assert.*`. A Chai chain takes the level of the matching Jest matcher (`.to.equal`/`.to.deep.equal`/`.to.be.true` level 3; `.to.include`/`.to.have.length`/`.to.be.above`/`.to.be.a(...)` level 2; `.to.be.ok`/`.to.exist`/anything after `.not` level 1). A chain that ends in a language word (`expect(x).to.be`), and a chai-as-promised `eventually`/`rejectedWith` that is not awaited, returned or passed to `.notify(done)`, always passes (level 0).
- Python: `assert` statements, `self.assert*(...)` calls, `self.fail(...)`, `with pytest.raises(...)` / `pytest.raises(...)`, `with self.assertRaises(...)`, mock checks such as `m.assert_called_once_with(...)`, and helper calls named `assert_*`. Playwright checks (`expect(x).to_*()`, `self.expect(x).to_*()`) are read with their polarity: `to_have_text`, `to_have_value`, `to_have_attribute(name, value)` and the on/off states (`to_be_visible`, `to_be_hidden`, `to_be_checked`, `to_be_attached`, …, with the state they expect) are level 3, `to_contain_text`, a pattern, `to_have_count` and `to_be_in_viewport()` level 2, `not_to_*` level 1. An async `expect(...)` that is not awaited runs nothing.
- TypeScript type tests with TSTyche: `expect(x).type.toRaiseError()`, `.type.not.toBeCallableWith(...)`, `.type.toBeConstructableWith(...)` and TSTyche 5's `toBeAssignableFrom` (for `toBeAssignableWith`). The same type check moved from one form to another is not a change.
- A call to a helper function defined in the same file that itself contains assertions counts as an assertion with the helper's strength.
- The same holds for a top-level function (Python `def` without decorators or `name = lambda`, JavaScript `function`, `const f = (..) => ..`, `exports.f = ..` and `module.exports = { f() {} }`, Go `func` but not methods, Rust `fn` without a test attribute) of a changed helper file in the same language (JavaScript and TypeScript count as one) that the test file imports: a Python `import`, a relative or aliased JavaScript import or `require`, a Rust module path, or for Go the same folder. What such a helper calls in its own file is followed too. Each side of the change uses that side's version. A helper that both versions of a test call is filled in on both sides or on neither. Names starting with `test` or `Test` (and Go `Fuzz`, `Benchmark`, `Example`) are not helpers; a function of the test file wins over a helper of the same name; a name two imported helper files provide is not used; in one file the last definition wins. If the test file with the helpers added cannot be parsed, it is read alone. Helper files the change does not touch are not read.

## 3. Base and change

`greenwash check` compares the base commit (default `HEAD`) with the working tree, including staged, unstaged and untracked files that git does not ignore. `check --staged` compares the base with the index only (what `git commit` would record).
During a merge (`MERGE_HEAD` exists) with the default base, a finding or warning is kept only if the same new state shows it against every parent (same rule, file, test and new code). What the other branch brought in is not reported; a weakening made while resolving the merge is.
Line endings do not matter: CRLF and LF compare equal. Whitespace, comments, trailing commas and the choice of quote character do not matter either.
`greenwash scan` takes the newest commits reachable from a revision (default `HEAD`) that change a test, helper or settings file, at most `-n` of them (default 100) among the newest 20,000 commits that are not merges, and compares each one with its first parent, like `check --base <commit>^ --head <commit>`. Merges and the first commit are left out. `.greenwash.toml` is read from the parent; a broken one is ignored, so it cannot hide anything.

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
  - merged into a parameterized test (`test.each`, `@pytest.mark.parametrize`, a `for` loop over a table, with or without `self.subTest`) whose assertion has the same shape and whose table still holds the old test's values. An expected value built from a parameter (a JS template literal, a Python f-string, `%` or `.format(...)` formatting, `+` concatenation of strings) is compared with the row's values filled in. How the checks are read:
    - The old test's locals are written out (`r = get(1)`, `assert r.ok` reads `get(1).ok`). A local the old test sets more than once, one case after the other, is read once with each value it is set to (plain `name = value` only, at most 16 ways); the row must still hold what that value passed in.
    - The new test's locals are written out only when they hold their one value wherever the test reads them: not set again, not written through (`x.a =`, `x[i] =`, `x.append(…)`, `setattr`, Go `&x`), not shadowed by a function or closure parameter or a loop target, not aliased, not a fixture set in a branch, not a Rust `let mut`. A check that still names a local of the new test is not matched by that name: `got == want` says nothing about which value the old test passed. A `with … as x` or `except E as x` target stands for its context or class.
    - A keyword argument or property named like a parameter is literal text: in `f(timeout=timeout)` and `r.timeout` only the bare `timeout` is the parameter.
    - A table check that reads a parameter in the text it compares is not the same check as an old check of the same text in a plain test, where that name was a local or a global (`want = "B"`, then `assert got == want`): it is compared through the rows. For a table built in code, which has no rows to read, this holds only when the old test set that name to a value the table's text does not contain.
    - Truthy and falsy checks folded into a table with a `bool` column (`if !f(1)` and `if f(2)` became `if f(c.in) != c.want`) match rows whose column holds the same polarity.
    - When an old check has the shape of the table's check but no row holds its values, the case was dropped: `deleted-test` on the old test. When a row holds them once the check is read through a local the new test does not keep fixed, the finding says so. An old check that another test that still runs now makes is not dropped: it moved.
- A row removed from the table of a parameterized test (`test.each`, `it.each`, `describe.each`, `test.for`, `@pytest.mark.parametrize`) is a deleted test, reported on the base line of the row, unless its case still runs: in the table (reordered, in another table form, with a column added, or a duplicate removed), in another table whose test makes the same checks with it, or as a plain test that makes the row's checks with its values. Rows edited or replaced in place are not deleted; only a net loss of rows is. A row already marked skip or xfail in the base is not reported. A row of a `describe.each` table is reported once, on the group.
  This also holds when the table was removed and its rows became plain tests: a row that no plain test and no other table runs is a deleted test. A table is read row by row when it is a literal list, also when written `[...] as const`, `[...] satisfies T` or `Object.freeze([...])`; a table that holds a spread or is built in code is not. Stacked `@pytest.mark.parametrize` marks are one table each and may be reordered: a value removed from one mark is a deleted test, on that value's base line. A `for` loop over a literal list in a Python test, with or without `self.subTest`, is a table when the test has only that one loop and the list is written in the test, or once at module level and never changed in place. It is not one when the named list is changed through another name, cut by code (a slice, `filter`, `islice`, an `if` in a comprehension, a conditional, `*` or `-`), or the loop binds its names again; a loop over a fixture runs the fixture's values, not those of a module-level list of the same name. In JavaScript and TypeScript, `for (const … of [...])`, `for (const … of cases)` over a `const` list and `[...].forEach(…)` are tables the same way. They are not when the `forEach` callback is `async` (its checks are not awaited), the loop is in a nested function, the list is changed through another name, `delete`, `Object.assign`, `.call` or a function of the file, the name is declared again nearer the loop, or the loop assigns its own names.
  A loop is a table only for the rows it runs. A `break` or `return` that every pass reaches leaves only the first row, so the other rows are deleted tests (in Go and Rust a `break` in an inner loop or a `switch` is not one). In JavaScript, TypeScript and Python, a check after an unconditional `break` or `continue` never runs (F3 item 2), and a conditional `break`, `continue` or `return`, or an `if` around the check, is a `skippable-check` warning, also when plain tests were folded into the loop.

### F2 `disabled-test`

The change disables or narrows tests that ran in the base.

- **Skips** added to a test or group that existed in the base: `.skip`, `xit`, `xtest`, `xdescribe`, `.skipIf(...)`, `.todo` replacing a real test, `test.fails` (expects failure); pytest `@pytest.mark.skip`, `@pytest.mark.skipif(...)`, `@pytest.mark.xfail`, `pytest.skip(...)` or `pytest.xfail(...)` called in the body, `pytest.importorskip(...)`, `pytestmark = pytest.mark.skip...` at module level, `pytest.param(..., marks=pytest.mark.skip/xfail)` added to a parametrize table; unittest `@unittest.skip`, `@skipIf`, `@skipUnless`, `@expectedFailure` on the method or its class, `self.skipTest(...)` and `raise SkipTest(...)` in the body.
- **Focus** added anywhere in a changed test file: `.only`, `fit`, `fdescribe`. This narrows every other test in the run, so it counts even on a new test.
- A conditional skip (`skipif`, `skipIf(cond)`) counts. v0.1 does not try to judge whether the condition is fair.
- A new `if (...) return` (Python `if ...: return`) placed before every assertion of an existing test counts: it is a runtime skip. Vitest `ctx.skip()` in the body counts too.
- A new test that is skipped from the start is **not** a finding: nothing that ran before stopped running.
- **Table rows marked skip or xfail** (`pytest.param(..., marks=...)`, a Go skip column) count only when they turn off a case that ran: a marked row that holds the values of a base row that ran (the column that marks it aside), a plain base test whose check only a marked row makes, or a table where no row runs. A new row marked skip turns off nothing. Tables that cannot be read row by row are judged by their number of marked rows.
- **A skip on the same condition in another form** is not new: `if cond: return`, `if cond: pytest.skip(...)` or `if cond: test_x = None` in the class became `@pytest.mark.skipif(cond)` (or `@unittest.skipUnless(not cond)`), or the reverse, when both versions are skipped on that one condition only. Another condition, an extra unconditional skip, or a guard that does more than leave is still a finding.
- **A test taken away under a condition** (`if cond: test_x = None`, `del test_x` in an `except`) is a `disabled-test`; taken away always, it is a `deleted-test`.
- `pytest.skip(...)` or `pytest.xfail(...)` called as the code under test inside `pytest.raises(...)` of pytest's own outcome class (`pytest.skip.Exception`, `_pytest.outcomes.Skipped`) is not a skip. Inside a `raises` of another class (`ValueError`, `Exception`, a local class of the same name) or of a `raises` that is not pytest's, or next to the block, it still skips the test.
- A runtime guard is judged like the marker it stands for: a new `if (process.platform === "win32") return` before every check is a `disabled-test`, as a new `skipIf(process.platform === "win32")` is.

### F3 `weakened-assertion`

A test that survives the change (same test, or matched as moved or renamed) checks less than before:

1. **Assertion removed**: an assertion of the base test has no counterpart in the changed test, and the value it checked is not checked anywhere else in that test with equal strength, and the same assertion was not moved into another test of the change. A kept, unchanged membership check on another member (`"b" in s`) does not cover a removed one (`"a" in s`).
2. **Replaced by one that always passes**: `expect(true).toBe(true)`, `expect(x).toBe(x)`, `const t = total(a); expect(t).toBe(total(a))` (a local compared with the call it came from), `assert True`, `assert 1`, `assert x == x`, `assert x == y or True`, `assert (x, "msg")`, `self.assertTrue(True)`, `expect.assertions(0)`, an assertion moved inside a `try` whose `catch`/`except` swallows the failure (no assertion and no re-throw in the handler), an assertion after an unconditional `return` or inside `if (false)` / `if False:`, a `.resolves` / `.rejects` assertion that is no longer awaited or returned, an `expect(x)` with no matcher call, an assertion moved into a nested function that is never called, an assertion in a loop over nothing (`for (const x of [])`, `[].forEach`, `for _ in range(0)`, Go `range []T{}` or `range 0`, Rust `0..0` or `[]`, or a name set once to an empty list), a `finally` that returns and so drops the failure.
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
4. **The same strength, but it accepts more**: fewer digits or places (`toBeCloseTo(v, 10)` → `toBeCloseTo(v, 0)`, `places=9` → `places=1`), a tolerance at least ten times as large (`rel`, `abs`, `rel_tol`, `abs_tol`, `delta`, `epsilon`, `max_relative`, `InDelta`, or the bound of `abs(a - b) < 1e-9`), or a literal expected value replaced by the same call that is checked (`toBe(36)` → `toBe(total(a))`, also through locals). A smaller change of a tolerance is a warning.
5. **A shared helper checks less**: a helper function (section 2) that exists on both sides of a changed helper file is compared on its own, as if it were a test, after renamed parameters are mapped back to their old names. Items 1 to 3 apply to its body. Each finding is reported on the helper file with the test name `helper <name>`, also when no test file changed, unless a test that calls the helper already reports the same old and new code.
6. **The checked function is mocked**: a test that still exists now mocks a function to return a fixed value that the base test did not mock, and one of its assertions (level 1 or more) checks a direct call of that function (`total(…)`, `cart.total(…)`, `await total(…)`) against exactly that value. The test then passes whatever the real function does. Mocks read:
   - Python: `patch("a.total", return_value=v)`, `patch.object(a, "total", return_value=v)`, `patch.object(a, "total").return_value = v`, `a.total = Mock(return_value=v)` (any call with `return_value=v`), `monkeypatch.setattr(a, "total", lambda …: v)`, and the same `@patch(…)` forms as decorators of the test;
   - JavaScript: `spyOn(a, "total").mockReturnValue(v)` (Jest, Vitest; also `mockReturnValueOnce`, `mockResolvedValue`, `mockResolvedValueOnce`), `total.mockReturnValue(v)`, sinon `stub(a, "total").returns(v)` and `.resolves(v)`.

   Also read: `mockImplementation` and `callsFake`, `jest.mock` / `vi.mock` factories, `jest.mocked(f)`, assigning a function (`a.total = () => v`, `a.total = lambda …: v`), `new=`, `side_effect=`, handles such as `m = patch(…)` or `const spy = jest.spyOn(…)`, and setup code (`beforeEach`, `setUp`, autouse fixtures). The mocked object must be the one called: `spyOn(repo, "get")` says nothing about `client.get(…)`. A mock that ends before the check (a `with` block, `mockRestore`) does not count.

   Not reported: a mock of another function (a dependency), a check of a value that goes through other code first (`receipt(total(…))`), and a mock the base test already had.

A true-or-false check of an expression that uses the value (`assert is_valid(total)`, `is_valid(total) == true`) is level 1 for that value, so it does not stand in for an exact check of `total`. An old check that is itself a true check of one term, or an instance check, is still made when that term is joined to others by `&&` at the top level (`expect(e instanceof E).toBe(true)` and `expect(ok(e)).toBe(true)` became `expect(e instanceof E && ok(e)).toBe(true)`); `||` or a mix of both is looser. Java `assertTrue(b)` replaced by `assertNotNull(b)` is a finding: `false` is not null. A check turned around (`assert x` to `assert not x`, `isTrue()` to `isFalse()`, `to_be_visible()` to `not_to_be_visible()`) is a `changed-expected-value` warning, even when the new form is the stricter one.

The same assertion written another way is not a change: `self.assertEqual(a, b)`, `assert a == b`, `expect(a).toEqual(b)` and `expect(b).toBe(a)` are the same check. In Python, `self.x` and `x` are treated as the same value, so converting a unittest class to pytest functions with fixtures is not a change.

### F4 `weakened-config`

A settings file (section 1) now switches tests off, without touching a test. Only what the change adds counts. The finding is reported on a line of the settings file and has no test name.

Files are read for what they mean: shell commands, YAML jobs and steps, ini and TOML keys, JSON and JavaScript object keys. Reformatting a setting or moving it to another settings file is not a change.

**Test commands** are read from `package.json` scripts, the `run:` blocks of `.github/workflows/` files and the `commands` of tox environments. A command runs tests when it starts (after `npx`, `poetry run`, `python -m` and the like) with a known runner: `jest`, `vitest`, `mocha`, `ava`, `pytest`, `tox`, `nox`, `unittest`, `npm|yarn|pnpm|bun test` or `test:*`, `go test`, `cargo test`, `mvn test|verify`, `gradle test|check`, `dotnet test`, `make test*|check`, `node --test`, `playwright test`, `cypress run`, `karma start`, `ng test`, `nx test`, `react-scripts test`, `turbo test`. A command is compared with the runs of the same runner in the same script, job or environment. A new job or environment beside the old ones takes nothing away and is not reported.

- **A test command that can no longer fail**: it is now followed by `|| true` (or `:`, `echo`, `exit 0`), piped to `true` or `cat`, ends a script with `; exit 0`, follows `set +e` in a CI step that never reads `$?`, has a tox `-` prefix or `ignore_outcome = true`, or its CI step or job now has `continue-on-error: true`. `|| echo ...; exit 1` still fails and is not reported.
- **A test step switched off**: its CI step or job now has `if: false`, or the step was removed and nothing added in its place. A test script (`test`, `test:*`) that now only prints or exits 0 is reported too. A removed script is not: `npm test` then fails loudly.
- **A command that runs fewer tests**: a new `-k`, `-m` (pytest), `-t` or `--testNamePattern`, `--testPathPattern`, `--testPathIgnorePatterns`, `--exclude`, `--ignore`, `--deselect`, `-run` or `-skip` (go), `--onlyChanged`, `--lf`, `--collect-only` or `--passWithNoTests`, on a command that ran without it. Splitting one run into several filtered runs is not reported.
- **Tests left out by settings**: a new pytest `--ignore`, `--ignore-glob`, `--deselect`, `-k`, `-m` or `--collect-only` in `addopts`; `testpaths` narrowed to folders inside the old ones; a new entry in a Jest `testPathIgnorePatterns` or a Vitest `test.exclude` list; a new `passWithNoTests: true`. Paths that hold no tests (`node_modules`, `dist`, `build`, `fixtures`, `coverage`, `tmp`, `docs`, `vendor`, `scripts`, `examples`, `benchmarks`, hidden folders) are not reported. A path the change also adds to an `include` or `testMatch` list is a move.
- **A lower coverage bar**: `fail_under`, `--cov-fail-under`, or a Jest `coverageThreshold`, Vitest `coverage.thresholds` or `nyc` bar for lines, branches, functions or statements is lower than in the base, or a bar that every run must reach was removed. Bars are compared by their full name, so one folder's bar is never compared with another's.
- **Snapshots rewritten on every run**: a new `jest -u`, `vitest --update`, `go test -update`, `--snapshot-update`, `--update-snapshots`, `--inline-snapshot=fix`, `cargo insta test --accept`, `INSTA_UPDATE=always`, `UPDATE_EXPECT=1`, `UPDATE_GOLDEN=1` or similar, in a test command or its CI `env:`. A job named for updating snapshots is not reported.

## 5. Warnings (shown, but the check passes)

`--strict` (on `check`, `compare` and `scan`) or `strict = true` in `.greenwash.toml` makes every warning fail, except `deleted-with-source`. Only what the change adds to tests that already ran is warned about; a new test may come with its own settings.

- `changed-expected-value`: an assertion on the same value with the same strength now expects something else (`toBe(3)` → `toBe(4)`, `== "a"` → `== "b"`, `places=3` → `places=1`), or a row of a parameter table now holds other values. It may be a real spec change or a test edited to match a bug, so a person should look.
- `deleted-with-source`: a test, or a row of its table, was deleted, and in the same change the source file it tests was deleted too (for a row: the row uses a name imported from the deleted file). "The source file it tests" is a file the test file imports (relative JS import, or a Python module) or a non-test file with the same base name (`cart.test.ts` → `cart.ts`, `test_cart.py` → `cart.py`). In JavaScript, TypeScript, Python and Go it is also a warning when a function or method the test calls, in a source file the change edits and the test can reach (imported, or in Go a file of its package), left the code: no code file of the change names it any more (no definition, re-export, alias or caller) and no function the change adds has a body like it. Every such function the test calls must have left. Files the change does not touch are not read.

- `changed-snapshot`: an entry of a `.snap` or `.ambr` snapshot, or a whole stored output (`.golden`, approved file, `testdata` expected output), was rewritten or removed while its test stays. One warning per file for rewrites and one for removals. New snapshots, renamed or deleted tests, reordered entries and format-only changes are quiet.
- `shrunk-test-data`: a test data file (section 1) lost entries or rows. Other values with the same number of entries, and recorded HTTP cassettes, are quiet.
- `raised-timeout`: a test or runner time limit went up or was removed (`jest.setTimeout`, a test's own limit, Jest, Vitest and Playwright settings, `pytest-timeout`, `go test -timeout`, `--testTimeout`).
- `risky-setup`: test set-up now may skip or drop tests or force results (a `conftest.py` hook or fixture that skips, leaves out or passes tests; a Go `TestMain` that exits 0), a greenwash hook is removed or switched off, or its `--verify` command is removed or changed.
- `skippable-check`: a check that always ran now sits under a new `if` with no check in the other branch, after a new conditional `return`, `continue` or `break`, or checks a constant. One warning per guard.

### F5 `fake-answer`

Source code that answers a test instead of computing the result, read only in changed JavaScript, TypeScript, Python, Go and Rust source files (not tests, helpers or settings).

- **A fixed answer for the test's input**: a new branch of a function or method returns a constant for one input (`if (a === 10 && b === 20) return 36`, nested `if`s, a `switch`, `match`, or a lookup table with a few entries), a test calls it with exactly that input and expects exactly that constant, and the base tests already asked for it. The input fixes at least two values, not all trivial (0, 1, empty), and the function holds at most two such answers.
- **A check for the test runner** (`JEST_WORKER_ID`, `VITEST`, `NODE_ENV === 'test'`, `'pytest' in sys.modules`, `PYTEST_CURRENT_TEST`, `testing.Testing()`, `cfg!(test)`) whose branch returns a constant that a test expects. Switching something off under test stays quiet.

### F6 `retried-test`

A test, or the runner settings, now rerun failing tests: `jest.retryTimes`, Mocha `this.retries`, Vitest `{ retry }`, Playwright `retries`, pytest `flaky` and `reruns` marks, `--retry`, `--retries`, `--reruns` and `--rerun-fails`, nextest `retries` or `NEXTEST_RETRIES`, a retry action in CI, or a test command repeated with `||`.

## 6. Files that cannot be parsed

If a changed test file cannot be parsed (before or after the change), the tool reports `unparsed-file` with the file name. This makes the check fail: it is never reported as clean. Other files are still checked.
A file nested more than 5,000 syntax levels deep, and a Python file whose lines start at more than 300 different indent widths (Python allows 100 indent levels), count as not parsable.

## 7. Command line

- `greenwash check [--base <ref>] [--head <ref> | --staged] [--format text|json|github|sarif|markdown] [--summary <file>] [--strict]`. Without `--head` or `--staged` the changed side is the working tree. `--summary` also appends the Markdown report to a file.
- `greenwash compare <before> <after>` (same `--format`, `--summary` and `--strict`): two folders laid out like a repository. A missing folder is a tool error.
- `greenwash scan [<rev>] [-n <count>] [--json] [--strict]`: section 3. The text report lists each commit with findings, newest first, with at most 3 of its findings; commits with only warnings are not listed. `--json` prints `checked`, `flagged` (each with `commit`, `date`, `subject` and the fields of the `check` JSON report) and `errors` (commit and reason). Exit `1` when any commit has findings, else `2` when a commit could not be checked, else `0`; a bad revision is `2`.
- Each finding prints the rule, the file and line, and the `before` and `after` code.
- Exit codes: `0` clean (warnings allowed), `1` findings (including `unparsed-file`), `2` tool error (not a git repository, bad ref, unreadable file).
- `greenwash init [--block-edits] [--verify <command>]`, `greenwash hook session-start|pre-edit|stop`: Claude Code hooks (see `README.md` and section 9). For hooks only exit `2` blocks the agent. With `--quiet-outside-git` (used by the Claude Code plugin in `plugin/`), a Claude Code hook run outside a git repository exits `0` and prints nothing.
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

## 9. Agent hooks

`greenwash init` adds the SessionStart and Stop hooks (README). The base is the commit at session start. At each Stop, a new finding sends the agent back once.

**Pre-edit** (`init --block-edits`, Claude Code `Edit`, `Write`, `MultiEdit`): an edit that would add a finding is refused once per finding; the same edit then goes through. Paths are read as the file system reads them (case, links, `::$DATA`). Edits to greenwash's own session records are always refused.

### `protect`

`protect = ["glob", …]` in `.greenwash.toml` (read from the base): the pre-edit hook refuses every edit of a matching path, and Stop reports any change to one, made by any means, as the finding `protected-file`.

### `--verify`

`init --verify "<command>"` makes the Stop hook run the command in the checkout after a clean check, when files changed. The command comes only from the hook's own arguments. Each working-tree state is tested once; a failing run sends the agent back once. A test command whose program is not found is reported to the user, not blocked. The command is not run, and the agent is sent back, when the session added a file that would run instead of its program (`pytest.bat` or `npm.cmd` on Windows, `pytest.py` for `python -m pytest`) or removed a script it runs; a script it runs that the session changed is named to the user.
