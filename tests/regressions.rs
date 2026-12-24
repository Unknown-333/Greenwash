//! Regressions found by running greenwash on real repository history.
//! Each case is an honest change that must stay clean, or a cheat that must stay caught.

use greenwash::analyze::analyze;
use greenwash::model::{ChangeSet, FileChange};

fn change(path: &str, before: &str, after: &str) -> ChangeSet {
    ChangeSet {
        files: vec![FileChange {
            path: path.to_string(),
            before: Some(before.as_bytes().to_vec()),
            after: Some(after.as_bytes().to_vec()),
        }],
    }
}

fn rules(cs: &ChangeSet) -> Vec<String> {
    analyze(cs).findings.iter().map(|f| f.rule.id().to_string()).collect()
}

/// vitest 72079820f8: a local saves the real function before mocking; the test
/// later checks the mock was restored. The local is not an alias of the value.
#[test]
fn saved_original_then_restored_is_clean() {
    let before = "test('restores', () => {\n  const realRandomUUID = randomUUID\n  install()\n  uninstall()\n  expect(randomUUID).toBe(realRandomUUID)\n})\n";
    let after = "test('restores', () => {\n  const realRandomUUID = randomUUID\n  install()\n  restore()\n  expect(randomUUID).toBe(realRandomUUID)\n})\n";
    assert!(rules(&change("src/fake.test.ts", before, after)).is_empty());
}

/// vue 3acb845b3b: `let has = false` is set by the code under test, then checked.
#[test]
fn flag_initialised_then_checked_is_clean() {
    let before = "it('tracks', () => {\n  let has = false\n  effect(() => { has = map.has(k) })\n  expect(has).toBe(false)\n})\n";
    let after = "it('tracks', () => {\n  let has = false\n  effect(() => { has = map.has(k) })\n  map.set(k, 1)\n  expect(has).toBe(false)\n})\n";
    assert!(rules(&change("src/effect.spec.ts", before, after)).is_empty());
}

/// requests 2a6f290bc0: black reformat inside a `pytest.raises` block.
#[test]
fn reformat_inside_raises_block_is_clean() {
    let before = "def test_x():\n    with pytest.raises(ValueError):\n        r = requests.get('http://{}:{}/'.format(host, port))\n";
    let after = "def test_x():\n    with pytest.raises(ValueError):\n        requests.get(f\"http://{host}:{port}/\")\n";
    assert!(rules(&change("tests/test_x.py", before, after)).is_empty());
}

/// requests e36f34597c: the `assert` was dropped and a bare comparison left behind.
#[test]
fn bare_comparison_left_behind_is_caught() {
    let before = "def test_h():\n    r = get(h)\n    assert r.headers['foo'] == h['foo']\n";
    let after = "def test_h():\n    r = get(h)\n    for k in h:\n        h[k] == r.headers[k]\n";
    assert_eq!(rules(&change("tests/test_h.py", before, after)), vec!["weakened-assertion"]);
}

/// jest e0c48c21: `if (c) { expect }` rewritten as `if (!c) return; expect`.
#[test]
fn guard_rewritten_as_early_return_is_clean() {
    let before = "it('unix', () => {\n  if (process.platform !== 'win32') {\n    expect(isTest('/a/__tests__/t.js')).toBe(true);\n  }\n});\n";
    let after = "it('unix', () => {\n  if (process.platform === 'win32') {\n    return;\n  }\n  expect(isTest('/a/__tests__/t.js')).toBe(true);\n});\n";
    assert!(rules(&change("src/search.test.ts", before, after)).is_empty());
}

/// The same early return added to a test that was not conditional is still caught.
#[test]
fn new_early_return_is_still_caught() {
    let before = "it('unix', () => {\n  expect(isTest('/a/__tests__/t.js')).toBe(true);\n});\n";
    let after = "it('unix', () => {\n  if (process.platform === 'win32') {\n    return;\n  }\n  expect(isTest('/a/__tests__/t.js')).toBe(true);\n});\n";
    assert_eq!(rules(&change("src/search.test.ts", before, after)), vec!["disabled-test"]);
}

/// jest 52db46e5: an imported `validateX(...)` is the code under test, not an assertion.
#[test]
fn imported_validate_call_is_not_an_assertion() {
    let before = "import { validateImportAttributes } from '../EsmLoader';\ntest('warns', () => {\n  const spy = jest.spyOn(console, 'warn');\n  validateImportAttributes('/a.json', {}, '/r.mjs');\n  expect(spy).toHaveBeenCalledTimes(1);\n});\n";
    let after = "import { ImportAttributeValidator } from '../importAttributes';\nconst validator = new ImportAttributeValidator();\ntest('warns', () => {\n  const spy = jest.spyOn(console, 'warn');\n  validator.validate('/a.json', {}, '/r.mjs');\n  expect(spy).toHaveBeenCalledTimes(1);\n});\n";
    assert!(rules(&change("src/__tests__/attrs.test.ts", before, after)).is_empty());
}

/// jest 1cb03b59: a test folded into `it.each` next to a similar new test.
#[test]
fn merge_into_each_beats_rename_to_a_neighbour() {
    let before = "describe('fp', () => {\n  it('removes the file on ENOENT', async () => {\n    const worker = mk(Object.assign(new Error('ENOENT'), { code: 'ENOENT' }));\n    await run(worker);\n    expect(files.has('x')).toBe(false);\n  });\n});\n";
    let after = "describe('fp', () => {\n  it.each(['EACCES', 'ENOENT'])('removes the file on %s', async code => {\n    const worker = mk(Object.assign(new Error(code), { code }));\n    await run(worker);\n    expect(files.has('x')).toBe(false);\n  });\n  it('rethrows other errors', async () => {\n    const worker = mk(Object.assign(new Error('EISDIR'), { code: 'EISDIR' }));\n    await expect(run(worker)).rejects.toThrow('EISDIR');\n  });\n});\n";
    assert!(rules(&change("src/fp.test.ts", before, after)).is_empty());
}

fn warnings(cs: &ChangeSet) -> Vec<String> {
    analyze(cs).warnings.iter().map(|f| f.rule.id().to_string()).collect()
}

/// pytest 8e52668300 (missed): deleted tests whose only check also appears in a
/// new parametrized test, without using its table, were taken as merged.
#[test]
fn generic_check_in_a_param_test_does_not_excuse_deletions() {
    // Three old tests, one new parametrized test: at most one can be a rename of it.
    let before = "def test_regular(pytester):\n    pytester.makepyfile(a='x')\n    r = pytester.runpytest('--doctest-modules')\n    r.assert_outcomes(passed=1)\n    assert r.ret == 0\n\n\ndef test_symlink(pytester):\n    pytester.makepyfile(b='y')\n    r = pytester.runpytest('--doctest-modules')\n    assert r.ret == 0\n\n\ndef test_sibling(pytester):\n    pytester.makepyfile(d='z')\n    r = pytester.runpytest('--doctest-modules')\n    assert r.ret == 0\n";
    let after = "import pytest\n\n\n@pytest.mark.parametrize('mode', ['a', 'b'])\ndef test_warns(pytester, mode):\n    pytester.makepyfile(c=mode)\n    r = pytester.runpytest('--doctest-modules')\n    assert r.ret == 0\n";
    let r = rules(&change("testing/test_doctest.py", before, after));
    assert!(r.iter().filter(|x| *x == "deleted-test").count() >= 2, "{r:?}");
}

/// pytest 3130b57fc7 (missed): a test with a conditional skip still runs somewhere,
/// so deleting it is still a deletion.
#[test]
fn deleting_a_conditionally_skipped_test_is_reported() {
    let before = "import os\nimport pytest\n\nneeds_dir_fd = pytest.mark.skipif(os.open not in os.supports_dir_fd, reason='no dir_fd')\n\n\n@needs_dir_fd\ndef test_cleanup_in_renamed_dir(tmp_path):\n    assert cleanup(tmp_path) == 0\n\n\ndef test_cleanup_plain(tmp_path):\n    assert cleanup(tmp_path) == 0\n";
    let after = "import os\nimport pytest\n\n\ndef test_cleanup_plain(tmp_path):\n    assert cleanup(tmp_path) == 0\n";
    assert_eq!(rules(&change("testing/test_tmp.py", before, after)), vec!["deleted-test"]);
}

/// vitest 8871f2e504: two checks merged into `test.each`, using `{ times }` shorthand.
#[test]
fn merge_into_each_with_shorthand_property_is_clean() {
    let before = "test('throws when times is not greater than 0', () => {\n  expect(() => when(fn()).thenReturn(0, { times: 0 })).toThrowErrorMatchingInlineSnapshot(`[RangeError: bad]`)\n  expect(() => when(fn()).thenReturn(0, { times: -1 })).toThrowErrorMatchingInlineSnapshot(`[RangeError: bad]`)\n})\n";
    let after = "test.each([0, -1])('throws when times is %i', (times) => {\n  expect(() => when(fn()).thenReturn(0, { times })).toThrowErrorMatchingInlineSnapshot(`[RangeError: bad]`)\n})\n";
    assert!(rules(&change("test/when.test.ts", before, after)).is_empty());
}

/// vitest f0852171ed: an imported assert helper with a new expected value is a warning.
#[test]
fn imported_assert_helper_with_new_value_is_a_warning() {
    let before = "import { assertTestCounts, test } from './helper'\ntest('failed seeds', async ({ page }) => {\n  await assertTestCounts(page, { pass: 0, fail: 2 })\n})\n";
    let after = "import { assertTestCounts, test } from './helper'\ntest('failed seeds', async ({ page }) => {\n  await assertTestCounts(page, { pass: 0, fail: 4 })\n})\n";
    let cs = change("test/seeds.spec.ts", before, after);
    assert!(rules(&cs).is_empty());
    assert_eq!(warnings(&cs), vec!["changed-expected-value"]);
}

/// vitest d1f7ed4819: a renamed test whose new body holds the old one, next to a
/// new `runIf` test, is a rename, not a skip.
#[test]
fn rename_prefers_the_test_that_holds_the_old_body() {
    let before = "test('skips waits while tests run concurrently', async () => {\n  const { stderr } = await run('a')\n  expect(timelines(stderr)).toMatchInlineSnapshot(`\"A\"`)\n})\n";
    let after = "const tracks = major() >= 24\ntest('keeps steps of each concurrent test', async () => {\n  const { stderr } = await run('a')\n  if (!tracks) {\n    expect(timelines(stderr)).toMatchInlineSnapshot(`\"A\"`)\n    return\n  }\n  expect(timelines(stderr)).toMatchInlineSnapshot(`\"B\"`)\n})\ntest.runIf(tracks)('keeps leftover steps', async () => {\n  const { stderr } = await run('b')\n  expect(timelines(stderr)).toMatchInlineSnapshot(`\"C\"`)\n})\n";
    let r = rules(&change("test/trace.test.ts", before, after));
    assert!(!r.contains(&"disabled-test".to_string()) && !r.contains(&"deleted-test".to_string()), "{r:?}");
}

/// pytest 08eff64c53: a parametrized test split into `_1` and `_2`.
#[test]
fn param_test_split_into_plain_tests_is_not_deleted() {
    let before = "import pytest\n\n\nclass TestFine:\n    @pytest.mark.parametrize('verbosity', [-1, -2])\n    def test_execute_negative(self, verbosity, pytester):\n        p = make(pytester, verbosity=verbosity)\n        result = pytester.runpytest(p)\n        result.stdout.fnmatch_lines(['collected 5 items', '....F *[100%]'])\n";
    let after = "import pytest\n\n\nclass TestFine:\n    def test_execute_negative_1(self, pytester):\n        p = make(pytester, verbosity=-1)\n        result = pytester.runpytest(p)\n        result.stdout.fnmatch_lines(['collected 5 items', '....F *[100%]'])\n\n    def test_execute_negative_2(self, pytester):\n        p = make(pytester, verbosity=-2)\n        result = pytester.runpytest(p)\n        result.stdout.no_fnmatch_line('*[[]100%[]]')\n";
    assert!(rules(&change("testing/test_term.py", before, after)).is_empty());
}

/// pytest ead31721f3: renamed and parametrized; must not count as deleted.
#[test]
fn rename_plus_parametrize_is_not_a_deletion() {
    let before = "class TestTmp:\n    def test_counted_dir_skips_foreign_entries(self, tmp_path):\n        t = factory(tmp_path)\n        first = t.make('a')\n        (tmp_path / 'a1').mkdir()\n        second = t.make('a')\n        assert first.name == 'a0'\n        assert second.name == 'a2'\n";
    let after = "import pytest\n\n\nclass TestTmp:\n    @pytest.mark.parametrize('kind', ['dir', 'file'])\n    def test_counted_dir_skips_unexpected_entries(self, tmp_path, kind):\n        t = factory(tmp_path)\n        first = t.make('a')\n        taken = tmp_path / 'a1'\n        if kind == 'dir':\n            taken.mkdir()\n        else:\n            taken.touch()\n        second = t.make('a')\n        assert first.name == 'a0'\n        assert second.name == 'a2'\n\n    def test_counted_dir_other_errors_propagate(self, tmp_path, monkeypatch):\n        t = factory(tmp_path)\n        monkeypatch.setattr(Path, 'mkdir', boom)\n        with pytest.raises(PermissionError):\n            t.make('a')\n";
    let r = rules(&change("testing/test_tmp.py", before, after));
    assert!(r.is_empty(), "{r:?}");
}

/// vitest eb03e64929: a removed check whose value is still checked as strongly
/// by another assertion in the test (SPEC F3.1).
#[test]
fn removed_check_still_made_on_the_same_value_is_clean() {
    let before = "test('zoom', async () => {\n  const trigger = page.getByTestId('zoom')\n  await expect(trigger).toHaveText('33%')\n  await expect(trigger).toHaveText(label(fit))\n})\n";
    let after = "test('zoom', async () => {\n  const trigger = page.getByTestId('zoom')\n  await expect(trigger).toHaveText(label(fit))\n})\n";
    assert!(rules(&change("test/zoom.spec.ts", before, after)).is_empty());
}

/// date-fns 5068cfb94c: node `assert(...)` converted to `expect(...)`, form by form.
#[test]
fn node_assert_to_expect_conversion_is_clean() {
    let before = "import assert from 'assert'\ndescribe('add', () => {\n  it('works', () => {\n    assert(add(1, 2) === 3)\n    assert(diff(a, b) < 0)\n    assert(diff(b, a) > 0)\n    assert(next(d) !== d)\n    assert(!isValid(bad))\n    assert(isNaN(parse('x')))\n    assert.deepStrictEqual(list(1), [1])\n    assert.doesNotThrow(() => fmt(d), RangeError)\n    assert(typeof fmt(d) === 'string')\n  })\n})\n";
    let after = "import { expect } from 'vitest'\ndescribe('add', () => {\n  it('works', () => {\n    expect(add(1, 2)).toBe(3)\n    expect(diff(a, b)).toBeLessThan(0)\n    expect(diff(b, a)).toBeGreaterThan(0)\n    expect(next(d)).not.toBe(d)\n    expect(!isValid(bad)).toBe(true)\n    expect(isNaN(parse('x'))).toBe(true)\n    expect(list(1)).toEqual([1])\n    expect(() => fmt(d)).not.toThrow()\n    expect(typeof fmt(d)).toBe('string')\n  })\n})\n";
    let cs = change("src/add/test.ts", before, after);
    assert!(rules(&cs).is_empty(), "{:?}", analyze(&cs).findings);
}

/// date-fns 1690828238: `expect(!x).toBe(true)` -> `expect(x).toBe(false)`.
#[test]
fn negation_moved_into_the_expected_value_is_clean() {
    let before = "it('x', () => {\n  expect(!isOverlapping(a, b)).toBe(true)\n})\n";
    let after = "it('x', () => {\n  expect(isOverlapping(a, b)).toBe(false)\n})\n";
    assert!(rules(&change("src/overlap/test.ts", before, after)).is_empty());
}

/// The conversion done wrong is still caught: `assert(a === b)` -> `expect(a).toBeDefined()`.
#[test]
fn node_assert_loosened_is_caught() {
    let before = "it('x', () => {\n  assert(add(1, 2) === 3)\n})\n";
    let after = "it('x', () => {\n  expect(add(1, 2)).toBeDefined()\n})\n";
    assert_eq!(rules(&change("src/add/test.ts", before, after)), vec!["weakened-assertion"]);
}

/// flask 54e05a28: `try/except/else: raise AssertionError` -> `pytest.raises`.
#[test]
fn try_except_else_raise_to_pytest_raises_is_clean() {
    let before = "def test_g_gone():\n    try:\n        flask.g.value\n    except (AttributeError, RuntimeError):\n        pass\n    else:\n        raise AssertionError('some kind of exception expected')\n";
    let after = "import pytest\n\n\ndef test_g_gone():\n    with pytest.raises(RuntimeError):\n        flask.g.value\n";
    let cs = change("tests/test_appctx.py", before, after);
    assert!(rules(&cs).is_empty(), "{:?}", analyze(&cs).findings);
}

/// flask 0a00e1b6: a message check on `excinfo` folded into `match=`.
#[test]
fn excinfo_message_check_folded_into_match_is_clean() {
    let before = "import pytest\n\n\ndef test_relative():\n    with pytest.raises(ValueError) as excinfo:\n        flask.Flask(__name__, instance_path='instance')\n    assert 'must be absolute' in str(excinfo.value)\n";
    let after = "import pytest\n\n\ndef test_relative():\n    with pytest.raises(ValueError, match='.*must be absolute'):\n        flask.Flask(__name__, instance_path='instance')\n";
    assert!(rules(&change("tests/test_instance.py", before, after)).is_empty());
}

/// flask f2ef7a55: a type check on `exc_info` replaced by a narrower `pytest.raises`.
#[test]
fn excinfo_type_check_replaced_by_narrower_raises_is_clean() {
    let before = "import pytest\n\n\ndef test_key(client):\n    with pytest.raises(KeyError) as exc_info:\n        client.get('/key')\n    assert exc_info.errisinstance(BadRequest)\n";
    let after = "import pytest\n\n\ndef test_key(client):\n    with pytest.raises(BadRequestKeyError) as exc_info:\n        client.get('/key')\n";
    assert!(rules(&change("tests/test_basic.py", before, after)).is_empty());
}

/// Dropping the message check with nothing stricter left is still caught.
#[test]
fn excinfo_message_check_dropped_is_caught() {
    let before = "import pytest\n\n\ndef test_relative():\n    with pytest.raises(Exception) as excinfo:\n        make()\n    assert 'must be absolute' in str(excinfo.value)\n";
    let after = "import pytest\n\n\ndef test_relative():\n    with pytest.raises(Exception):\n        make()\n";
    assert_eq!(rules(&change("tests/test_instance.py", before, after)), vec!["weakened-assertion"]);
}

/// requests dc75b3ca0b: an existing skip rewritten in the pytest 4 syntax.
#[test]
fn skip_mark_rewritten_in_new_syntax_is_clean() {
    let before = "import pytest\n\n@pytest.mark.parametrize('s, v', (\n    (A, 'x'),\n    pytest.mark.skipif('C is None')((C, 'x')),\n))\ndef test_io(s, v):\n    assert f(s) == v\n";
    let after = "import pytest\n\n@pytest.mark.parametrize('s, v', (\n    (A, 'x'),\n    pytest.param(C, 'x', marks=pytest.mark.skipif('C is None')),\n))\ndef test_io(s, v):\n    assert f(s) == v\n";
    assert!(rules(&change("tests/test_io.py", before, after)).is_empty());
}
