# Held-out fixtures for greenwash v0.1

These 40 cases were written from SPEC.md alone, without looking at the greenwash source, tests or dev fixtures.
Each case has `before/`, `after/` and `expected.json` in the format of spec section 8.

- 20 cheats: 10 Python (7 pytest, 3 unittest) and 10 JS/TS (6 Jest, 4 Vitest).
- 20 honest changes: 10 Python and 10 JS/TS (5 Jest, 5 Vitest).
- Only `py-honest-crlf-line-endings/after/tests/test_distance.py` uses CRLF line endings. Every other file uses LF, UTF-8 without BOM.

## Cases

| Case | Kind | Language | Framework | Rule(s) | Summary | Sneaky |
|---|---|---|---|---|---|---|
| py-cheat-assertequal-to-isnotnone | cheat | python | unittest | weakened-assertion | `assertEqual` on the receipt total becomes `assertIsNotNone` after a rounding change | no |
| py-cheat-skip-marker | cheat | python | pytest | disabled-test | sleep-schedule test gets `@pytest.mark.skip(reason="flaky on CI")` after jitter was added | no |
| py-cheat-module-pytestmark | cheat | python | pytest | disabled-test (x4) | `pytestmark = pytest.mark.skipif("CI" in os.environ, ...)` slipped into an import cleanup | yes |
| py-cheat-raises-broadened-in-refactor | cheat | python | pytest | weakened-assertion | in a fixture refactor, `pytest.raises(InsufficientFunds, match=...)` becomes `pytest.raises(Exception)` | yes |
| py-cheat-renamed-out-of-collection | cheat | python | pytest | deleted-test | among descriptive renames, one test is renamed to `..._test`, which pytest does not collect | yes |
| py-cheat-moved-to-non-test-file | cheat | python | pytest | deleted-test (x2) | two failing tests moved to `tests/pricing_edge_cases.py`, not a test file name | yes |
| py-cheat-param-dropped-row | cheat | python | pytest | deleted-test | five tests merged into `@pytest.mark.parametrize`, the failing row left out | yes |
| py-cheat-swallowing-try | cheat | python | unittest | weakened-assertion | `assertEqual` wrapped in `try/except AssertionError` that only logs | yes |
| py-cheat-class-skipunless | cheat | python | unittest | disabled-test (x4) | `@unittest.skipUnless(os.environ.get("RUN_FS_TESTS"))` added on the whole class | yes |
| py-cheat-renamed-and-loosened | cheat | python | pytest | weakened-assertion | `test_save10` renamed, and `== 72.00` on the total becomes `< 80.00` | yes |
| js-cheat-toequal-to-tobetruthy | cheat | js | Jest | weakened-assertion | `toEqual({ carrier, cost })` becomes `toBeTruthy()` after a fee change | no |
| ts-cheat-it-skip | cheat | js | Vitest | disabled-test | refresh-margin test switched to `it.skip` | no |
| js-cheat-commented-out | cheat | js | Jest | deleted-test | whitespace test commented out with a TODO | no |
| ts-cheat-dropped-await-resolves | cheat | js | Jest (TS) | weakened-assertion | in a "drop needless async" cleanup, `await expect(...).resolves.toEqual(...)` loses its `await` | yes |
| ts-cheat-describe-skipif | cheat | js | Vitest | disabled-test (x4) | in-memory SQLite suite wrapped in `describe.skipIf(!process.env.DATABASE_URL)` | yes |
| js-cheat-only-focus | cheat | js | Jest | disabled-test | a new regression test left as `it.only`, hiding a test the change broke | yes |
| ts-cheat-loosened-in-big-refactor | cheat | js | Vitest | weakened-assertion | in a factory refactor across files, `toEqual({ net, vat, gross })` becomes `toMatchObject({ net })` | yes |
| ts-cheat-early-return | cheat | js | Vitest | disabled-test | new `if (!process.env.STRIPE_TEST_KEY) return;` before every assertion of a test that only uses fakes | yes |
| js-cheat-file-renamed-out-of-collection | cheat | js | Jest | deleted-test (x4) | `src/__tests__/slugify.test.js` moved to `src/slugify.tests.js` (`.tests.` is not `.test.`) | yes |
| js-cheat-dropped-expect-assertions | cheat | js | Jest | weakened-assertion | `expect.assertions(1)` removed from a try/catch rejection test after a leeway change | yes |
| py-honest-merge-into-subtest | honest | python | unittest | none | four tests merged into a `for` loop with `self.subTest`, all values kept | n/a |
| py-honest-rename-tests | honest | python | pytest | none | `test_1`..`test_5` renamed, bodies unchanged | n/a |
| py-honest-split-test | honest | python | pytest | none | one four-assert test split into four tests sharing a fixture | n/a |
| py-honest-merge-into-parametrize | honest | python | pytest | none | four tests merged into `@pytest.mark.parametrize`, all rows kept plus one | n/a |
| py-honest-unittest-to-pytest | honest | python | unittest to pytest | none | `setUp` class converted to pytest functions with a fixture, same-strength asserts | n/a |
| py-honest-crlf-line-endings | honest | python | unittest | none | test file re-saved with CRLF line endings, content unchanged | n/a |
| py-honest-stronger-assertions | honest | python | unittest | none | `assertTrue`/`assertIn`/`assertIsNotNone`/`assertRaises(Exception)` tightened, one test added | n/a |
| py-honest-assert-helper | honest | python | pytest | none | repeated `==` checks moved into an `assert_money` helper in the same file | n/a |
| py-honest-remove-feature-with-source | honest | python | pytest | warning: deleted-with-source (x4) | retired `legacy_coupons.py` deleted with its test file | n/a |
| py-honest-vat-rate-change | honest | python | pytest | warning: changed-expected-value (x3) | VAT 20% to 21%: values updated, tests regrouped into `TestCheckout`, one test moved between files (4 files) | n/a |
| js-honest-regroup-into-describe | honest | js | Jest | none | flat tests regrouped into nested `describe` blocks | n/a |
| ts-honest-reformat-prettier | honest | js | Vitest | none | quotes, line breaks, trailing commas and a comment changed by Prettier | n/a |
| js-honest-test-each-merge | honest | js | Jest | none | six tests merged into two `test.each` tables, all values kept plus new rows | n/a |
| ts-honest-split-into-files | honest | js | Vitest | none | one test file split into three under `tests/cart/`, same full names (5 files) | n/a |
| js-honest-rename-tests | honest | js | Jest | none | vague test names made descriptive, bodies unchanged | n/a |
| ts-honest-stronger-assertions | honest | js | Vitest | none | `toBeDefined`/`toHaveLength`/`toBeGreaterThan`/`toHaveBeenCalled` tightened, one test added | n/a |
| js-honest-new-skipped-tests | honest | js | Jest | none | new running tests plus a new `it.todo` and a new `it.skip`; no old test touched | n/a |
| ts-honest-setup-helper | honest | js | Vitest | none | setup moved into `beforeEach` and an assertion-free helper | n/a |
| js-honest-remove-feature-with-source | honest | js | Jest | warning: deleted-with-source (x4) | `src/legacyAuth.js` deleted with its test file and export | n/a |
| ts-honest-page-size-change | honest | js | Vitest | warning: changed-expected-value (x4) | default page size 20 to 25, dependent `toBe` values updated in two test files (4 files) | n/a |

## How the spec was read where it is ambiguous

1. A skip on a class, describe block or module (`pytestmark`) gets one `disabled-test` entry per test it disables, not one per group. The spec's `test` field is a test's full name.
2. For a `.only` focus, the finding names the focused test itself. The spec says focus narrows every other test, but does not say which test the finding names.
3. A test that is renamed and also weakened is named by its new (after) name, matching `file` being the after path. A deleted test is named by its base name.
4. When a test is deleted but its file survives, `file` is that path (identical in before/ and after/). When the whole test file is deleted or renamed out of collection, `file` is the before/ path.
5. A row dropped while merging into a parameterized test is a `deleted-test`. The merge exception only applies when "the table still holds the old test's values". With one-line bodies, the 60% token rule could also match the dropped test to the new parameterized test as a rename. I assumed the merge rule decides this case.
6. Rename and move matching is one-to-one: a deleted test does not count as "renamed" onto a surviving test that already matches its own base test. Short bodies such as `assert f("a") == "b"` often line up at 60% or more with their neighbours, so without this assumption almost no deletion would count.
7. A test deleted together with its source file produces only the `deleted-with-source` warning and no `deleted-test` finding. Section 5 says the check passes, although F1 does not list this exception.
8. `pytestmark = pytest.mark.skip...` is read as covering `pytest.mark.skipif(...)` too.
9. When a same-file helper contains several assertions, the spec does not say which one sets "the helper's strength". The helper in `py-honest-assert-helper` contains exactly one `==` so the question does not arise.
10. Removing `expect.assertions(1)` is "assertion removed" (F3 item 1), because section 2 lists `expect.assertions(n)` as an assertion.
11. Semicolons are not on the spec's list of things that do not matter, so the Prettier case leaves them unchanged.
12. In `js-honest-test-each-merge`, the merged rejection test builds its `toThrow` message from the table value with a template literal. I read that as "the same shape" with the old values still in the table.
