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

fn findings(cs: &ChangeSet) -> Vec<(String, String, String)> {
    analyze(cs).findings.iter().map(|f| (f.rule.id().to_string(), f.test.clone(), f.before.clone())).collect()
}

/// flask 8b4fd5d1: a check inside a shared helper rewritten on a rebuilt local
/// (`sorted(meths) == [...]` -> `meths == {...}`). Written inline, the same edit
/// is a warning; through the helper it must be one too.
#[test]
fn helper_check_on_rebuilt_local_is_a_warning() {
    let before = "def common_test(app):\n    c = app.test_client()\n    meths = parse_set_header(c.open('/', method='OPTIONS').headers['Allow'])\n    assert sorted(meths) == ['GET', 'HEAD', 'OPTIONS', 'POST']\n\n\ndef test_basic_view(app):\n    common_test(app)\n\n\ndef test_inline(app, client):\n    meths = parse_set_header(client.open('/', method='OPTIONS').headers['Allow'])\n    assert sorted(meths) == ['DELETE', 'GET']\n";
    let after = "def common_test(app):\n    c = app.test_client()\n    meths = c.open('/', method='OPTIONS').allow\n    assert meths == {'GET', 'HEAD', 'OPTIONS', 'POST'}\n\n\ndef test_basic_view(app):\n    common_test(app)\n\n\ndef test_inline(app, client):\n    meths = client.open('/', method='OPTIONS').allow\n    assert meths == {'DELETE', 'GET'}\n";
    let cs = change("tests/test_views.py", before, after);
    assert!(rules(&cs).is_empty(), "{:?}", findings(&cs));
    assert_eq!(warnings(&cs), vec!["changed-expected-value", "changed-expected-value"]);
}

/// The same helper loosened to a truthiness check is still caught.
#[test]
fn helper_check_loosened_is_caught() {
    let before = "def common_test(app):\n    c = app.test_client()\n    meths = parse_set_header(c.open('/', method='OPTIONS').headers['Allow'])\n    assert sorted(meths) == ['GET', 'HEAD', 'OPTIONS', 'POST']\n\n\ndef test_basic_view(app):\n    common_test(app)\n";
    let after = "def common_test(app):\n    c = app.test_client()\n    meths = c.open('/', method='OPTIONS').allow\n    assert meths\n\n\ndef test_basic_view(app):\n    common_test(app)\n";
    assert_eq!(rules(&change("tests/test_views.py", before, after)), vec!["weakened-assertion"]);
}

const SPLIT_BEFORE: &str = "class TestPool:\n    def test_pool_for_tls_settings(self):\n        s = requests.Session()\n        r1 = s.get('https://invalid.badssl.com', verify=False)\n        assert r1.status_code == 421\n        with pytest.raises(requests.exceptions.SSLError):\n            s.get('https://invalid.badssl.com')\n";

/// The new tests of the split below; `STATUS` is the status check of the first one.
const SPLIT_AFTER: &str = "class TestPool:\n    def test_pool_for_tls_settings_verify_true(self):\n        s = requests.Session()\n        close_server = threading.Event()\n        server = TLSServer(handler=handler, wait_to_close_event=close_server, requests_to_handle=3, cert_chain='tests/certs/expired/server/server.pem', keyfile='tests/certs/expired/server/server.key')\n        with server as (host, port):\n            url = f'https://{host}:{port}'\n            r1 = s.get(url, verify=False)\n            STATUS\n            with pytest.raises(requests.exceptions.SSLError):\n                s.get(url)\n        assert 2 == len(s.adapters['https://'].poolmanager.pools)\n\n    def test_pool_for_tls_settings_bundle(self):\n        s = requests.Session()\n        close_server = threading.Event()\n        server = TLSServer(handler=handler, wait_to_close_event=close_server, requests_to_handle=3, cert_chain='tests/certs/expired/server/server.pem', keyfile='tests/certs/expired/server/server.key')\n        with server as (host, port):\n            url = f'https://{host}:{port}'\n            r2 = s.get(url, verify='ca.crt')\n            assert r2.status_code == 200\n        assert 2 == len(s.adapters['https://'].poolmanager.pools)\n";

/// requests a94e9b5308: one test split into one test per setting, against a
/// local server, so the status it expects changed (421 -> 200).
#[test]
fn split_into_tests_with_a_changed_value_is_a_warning() {
    let after = SPLIT_AFTER.replace("STATUS", "assert r1.status_code == 200");
    let cs = change("tests/test_requests.py", SPLIT_BEFORE, &after);
    assert!(rules(&cs).is_empty(), "{:?}", findings(&cs));
    assert_eq!(warnings(&cs), vec!["changed-expected-value"]);
}

/// The same split with the status check loosened, or dropped, is still caught.
#[test]
fn split_that_loses_a_check_is_still_caught() {
    for status in ["assert r1.status_code", "assert r1.status_code != 500", "pass"] {
        let after = SPLIT_AFTER.replace("STATUS", status);
        let r = rules(&change("tests/test_requests.py", SPLIT_BEFORE, &after));
        assert!(!r.is_empty(), "{status}: {r:?}");
    }
}
/// A value check alone, with no exact check to tie the new test to the old one,
/// is not a split.
#[test]
fn changed_value_alone_does_not_make_a_split() {
    let before = "def test_total():\n    r = get('/cart')\n    assert r.status_code == 421\n";
    let after = "def test_other_endpoint():\n    session = make_session(retries=3, timeout=10)\n    r = session.post('/other', json={'name': 'x', 'qty': 2})\n    assert r.status_code == 200\n";
    assert_eq!(rules(&change("tests/test_cart.py", before, after)), vec!["deleted-test"]);
}

const COOKIE_BEFORE: &str = "def test_session_using_server_name(app, client):\n    app.config.update(SERVER_NAME='example.com')\n\n    @app.route('/')\n    def index():\n        flask.session['testing'] = 42\n        return 'Hello World'\n\n    rv = client.get('/', 'http://example.com/')\n    cookie = rv.headers['set-cookie'].lower()\n    assert 'domain=example.com' in cookie or 'domain=.example.com' in cookie\n\n\ndef test_session_using_server_name_port_and_path(app, client):\n    app.config.update(SERVER_NAME='example.com:8080', APPLICATION_ROOT='/foo')\n\n    @app.route('/')\n    def index():\n        flask.session['testing'] = 42\n        return 'Hello World'\n\n    rv = client.get('/', 'http://example.com:8080/foo')\n    assert 'domain=example.com' in rv.headers['set-cookie'].lower()\n    assert 'path=/foo' in rv.headers['set-cookie'].lower()\n    assert 'httponly' in rv.headers['set-cookie'].lower()\n";

/// flask c24f8c81: of two similar old tests, the renamed one is the one whose
/// checks the new test kept. Its lost `httponly` check is reported on it.
#[test]
fn rename_prefers_the_test_whose_checks_were_kept() {
    let after = "def test_session_path(app, client):\n    app.config.update(APPLICATION_ROOT='/foo')\n\n    @app.route('/')\n    def index():\n        flask.session['testing'] = 42\n        return 'Hello World'\n\n    rv = client.get('/', 'http://example.com:8080/foo')\n    assert 'path=/foo' in rv.headers['set-cookie'].lower()\n";
    let f = findings(&change("tests/test_basic.py", COOKIE_BEFORE, after));
    assert!(f.contains(&("deleted-test".into(), "test_session_using_server_name".into(), "def test_session_using_server_name(app, client):".into())), "{f:?}");
    assert!(
        f.iter().any(|(r, t, b)| r == "weakened-assertion" && t == "test_session_path" && b.contains("httponly")),
        "{f:?}"
    );
}

/// Keeping the `httponly` check (and the domain one) leaves only the honest deletion.
#[test]
fn renamed_test_that_kept_its_checks_is_clean() {
    let after = "def test_session_path(app, client):\n    app.config.update(SERVER_NAME='example.com:8080', APPLICATION_ROOT='/foo')\n\n    @app.route('/')\n    def index():\n        flask.session['testing'] = 42\n        return 'Hello World'\n\n    rv = client.get('/', 'http://example.com:8080/foo')\n    assert 'domain=example.com' in rv.headers['set-cookie'].lower()\n    assert 'path=/foo' in rv.headers['set-cookie'].lower()\n    assert 'httponly' in rv.headers['set-cookie'].lower()\n";
    let f = findings(&change("tests/test_basic.py", COOKIE_BEFORE, after));
    assert_eq!(f.iter().map(|x| (x.0.as_str(), x.1.as_str())).collect::<Vec<_>>(), vec![("deleted-test", "test_session_using_server_name")]);
}

/// `"b" in s` says nothing about `"a" in s`: dropping one of two membership
/// checks on one value is a removed check. A member that holds the old one
/// (`"a; b" in s`) still covers it.
#[test]
fn membership_check_on_another_part_does_not_cover_a_removed_one() {
    let before = "def test_cookie(client):\n    rv = client.get('/')\n    assert 'path=/' in rv.headers['set-cookie']\n    assert 'httponly' in rv.headers['set-cookie']\n";
    let dropped = "def test_cookie(client):\n    rv = client.get('/')\n    assert 'path=/' in rv.headers['set-cookie']\n";
    assert_eq!(rules(&change("tests/test_c.py", before, dropped)), vec!["weakened-assertion"]);
    let merged = "def test_cookie(client):\n    rv = client.get('/')\n    assert 'path=/' in rv.headers['set-cookie']\n    assert 'secure; httponly' in rv.headers['set-cookie']\n";
    let cs = change("tests/test_c.py", before, merged);
    assert!(rules(&cs).is_empty(), "{:?}", findings(&cs));
}

/// flask 84c72204: an intermediate `recorded == []` is not the old form of a new
/// `len(recorded) == 1`; the final `recorded == [x]` is.
#[test]
fn length_check_pairs_with_the_old_value_of_that_length() {
    let before = "def test_teardown_signal(app, client):\n    recorded = []\n    with app.test_client() as c:\n        rv = c.get('/')\n        assert rv.status_code == 500\n        assert recorded == []\n    assert recorded == [('tear_down', {'exc': None})]\n";
    let after = "def test_teardown_signal(app, client):\n    recorded = []\n    rv = client.get('/')\n    assert rv.status_code == 500\n    assert len(recorded) == 1\n    assert isinstance(recorded[0], ZeroDivisionError)\n";
    let r = analyze(&change("tests/test_signals.py", before, after));
    let got: Vec<(String, String)> = r.findings.iter().map(|f| (f.before.clone(), f.after.clone())).collect();
    assert_eq!(
        got,
        vec![
            ("assert recorded == []".to_string(), "(removed)".to_string()),
            ("assert recorded == [('tear_down', {'exc': None})]".to_string(), "assert len(recorded) == 1".to_string()),
        ]
    );
}

/// A length check that agrees with the old value is still a loosened check.
#[test]
fn equality_loosened_to_its_length_is_caught() {
    let before = "def test_items():\n    items = load()\n    assert items == [1, 2]\n";
    let after = "def test_items():\n    items = load()\n    assert len(items) == 2\n";
    let r = analyze(&change("tests/test_items.py", before, after));
    assert_eq!(r.findings.len(), 1);
    assert_eq!(r.findings[0].after, "assert len(items) == 2");
}

const ERR_BEFORE: &str = "import pytest\n\n\ndef test_error_handler_no_match(app):\n    class Bad(BaseException):\n        pass\n\n    with pytest.raises(AssertionError, match='Custom exceptions must be subclasses of Exception.'):\n        app.register_error_handler(Bad, None)\n";

/// flask 1e5dd430: `raises(E, match=...)` became `raises(E2) as e` plus a message
/// check on `e`, next to other exception checks. It pairs with the one running
/// the most similar code, and with its message check it is as strict as before.
#[test]
fn raises_match_to_raises_plus_message_check_is_a_warning() {
    let after = "import pytest\n\n\ndef test_error_handler_no_match(app):\n    with pytest.raises(TypeError) as exc_info:\n        app.register_error_handler(Custom(), None)\n    assert 'Custom() is an instance, not a class.' in str(exc_info.value)\n\n    with pytest.raises(ValueError) as exc_info:\n        app.register_error_handler(list, None)\n    assert \"'list' is not a subclass of Exception.\" in str(exc_info.value)\n";
    let r = analyze(&change("tests/test_user_error_handler.py", ERR_BEFORE, after));
    assert!(r.findings.is_empty(), "{:?}", r.findings);
    assert_eq!(r.warnings.len(), 1);
    assert_eq!(r.warnings[0].after, "pytest.raises(ValueError)");
}

/// Without the message check, `raises(E, match=...)` -> `raises(E2)` is still loosened.
#[test]
fn raises_match_dropped_is_caught() {
    let after = "import pytest\n\n\ndef test_error_handler_no_match(app):\n    with pytest.raises(TypeError):\n        app.register_error_handler(Custom(), None)\n\n    with pytest.raises(ValueError):\n        app.register_error_handler(list, None)\n";
    let r = analyze(&change("tests/test_user_error_handler.py", ERR_BEFORE, after));
    assert_eq!(r.findings.iter().map(|f| f.rule.id()).collect::<Vec<_>>(), vec!["weakened-assertion"]);
    assert_eq!(r.findings[0].after, "pytest.raises(ValueError)");
}

/// vue c136584b55: two membership checks on the generated code rewritten as one
/// new membership check. The new check may be the new form of both: not a removal.
#[test]
fn membership_checks_rewritten_as_one_new_check_are_clean() {
    let before = "test('checkbox', () => {\n  const { code } = compile('<my-input type=\"checkbox\" v-model=\"model\" />')\n  expect(code).toContain(`_ssrIncludeBooleanAttr`)\n  expect(code).toContain(`\" checked\"`)\n})\n";
    let after = "test('checkbox', () => {\n  const { code } = compile('<my-input type=\"checkbox\" v-model=\"model\" />')\n  expect(code).toContain(\n    `_ssrRenderDynamicModel(\"checkbox\", _ctx.model, undefined)`,\n  )\n})\n";
    let cs = change("packages/compiler-ssr/__tests__/ssrVModel.spec.ts", before, after);
    assert!(rules(&cs).is_empty(), "{:?}", findings(&cs));
}
// ---------------------------------------------------------------------------
// Rows of a parameter table (`test.each`, `describe.each`, `@pytest.mark.parametrize`).
// Each row is a test case: a row removed from a table that is still there is a
// deleted test case, reported on the row. Rows added, reordered, rewritten in
// another table form, or edited in place are not.

fn change_files(files: &[(&str, Option<&str>, Option<&str>)]) -> ChangeSet {
    ChangeSet {
        files: files
            .iter()
            .map(|(p, b, a)| FileChange {
                path: p.to_string(),
                before: b.map(|s| s.as_bytes().to_vec()),
                after: a.map(|s| s.as_bytes().to_vec()),
            })
            .collect(),
    }
}

const TPL_BEFORE: &str = r#"test.each`
  a    | b    | expected
  ${1} | ${1} | ${2}
  ${1} | ${2} | ${3}
  ${2} | ${1} | ${3}
`('returns $expected when $a is added to $b', ({ a, b, expected }) => {
  expect(add(a, b)).toBe(expected);
});
"#;

/// A row removed from a tagged-template table is a deleted case, reported on
/// the base line of that row.
#[test]
fn row_removed_from_template_table_is_caught() {
    let after = TPL_BEFORE.replace("  ${1} | ${2} | ${3}\n", "");
    let r = analyze(&change("src/add.test.ts", TPL_BEFORE, &after));
    assert_eq!(r.findings.len(), 1, "{:?}", r.findings);
    let f = &r.findings[0];
    assert_eq!(f.rule.id(), "deleted-test");
    assert_eq!(f.test, "returns $expected when $a is added to $b");
    assert_eq!(f.line, 4);
    assert_eq!(f.before_line, Some(4));
    assert!(f.before.contains("${1} | ${2} | ${3}"), "{f:?}");
}

const ARR_BEFORE: &str = "test.each([\n  [1, 1, 2],\n  [1, 2, 3],\n  [2, 1, 3],\n])('add(%i, %i) -> %i', (a, b, expected) => {\n  expect(add(a, b)).toBe(expected);\n});\n";

#[test]
fn row_removed_from_array_table_is_caught() {
    let after = ARR_BEFORE.replace("  [1, 2, 3],\n", "");
    let r = analyze(&change("src/add.test.ts", ARR_BEFORE, &after));
    assert_eq!(r.findings.len(), 1, "{:?}", r.findings);
    let f = &r.findings[0];
    assert_eq!(f.rule.id(), "deleted-test");
    assert_eq!(f.test, "add(%i, %i) -> %i");
    assert_eq!(f.line, 3);
    assert_eq!(f.before, "[1, 2, 3]");
}

/// `it.each` with one value per row, the last row removed.
#[test]
fn row_removed_from_single_column_it_each_is_caught() {
    let before = "it.each(['a', 'b', 'c'])('accepts %s', (v) => {\n  expect(valid(v)).toBe(true);\n});\n";
    let after = "it.each(['a', 'b'])('accepts %s', (v) => {\n  expect(valid(v)).toBe(true);\n});\n";
    let r = analyze(&change("src/valid.test.ts", before, after));
    assert_eq!(r.findings.iter().map(|f| (f.rule.id(), f.before.as_str())).collect::<Vec<_>>(), vec![("deleted-test", "'c'")]);
}

const DESC_BEFORE: &str = "describe.each([\n  [1, 1, 2],\n  [1, 2, 3],\n])('.add(%i, %i)', (a, b, expected) => {\n  test('returns the sum', () => {\n    expect(a + b).toBe(expected);\n  });\n  test('is a number', () => {\n    expect(typeof (a + b)).toBe('number');\n  });\n});\n";

/// A row of a `describe.each` table runs every test in the group: it is reported
/// once, on the group.
#[test]
fn row_removed_from_describe_each_is_caught_once() {
    let after = DESC_BEFORE.replace("  [1, 2, 3],\n", "");
    let r = analyze(&change("src/add.test.ts", DESC_BEFORE, &after));
    assert_eq!(r.findings.len(), 1, "{:?}", r.findings);
    let f = &r.findings[0];
    assert_eq!(f.rule.id(), "deleted-test");
    assert_eq!(f.test, ".add(%i, %i)");
    assert_eq!(f.line, 3);
    assert_eq!(f.before, "[1, 2, 3]");
}

const PY_BEFORE: &str = "import pytest\n\n\n@pytest.mark.parametrize(\"a,b,want\", [\n    (1, 1, 2),\n    (1, 2, 3),\n    (2, 1, 3),\n])\ndef test_add(a, b, want):\n    assert add(a, b) == want\n";

#[test]
fn row_removed_from_parametrize_list_is_caught() {
    let after = PY_BEFORE.replace("    (1, 2, 3),\n", "");
    let r = analyze(&change("tests/test_add.py", PY_BEFORE, &after));
    assert_eq!(r.findings.len(), 1, "{:?}", r.findings);
    let f = &r.findings[0];
    assert_eq!(f.rule.id(), "deleted-test");
    assert_eq!(f.test, "test_add");
    assert_eq!(f.line, 6);
    assert_eq!(f.before, "(1, 2, 3)");
}

/// A `pytest.param(...)` row and a one-name table.
#[test]
fn param_row_removed_from_single_name_parametrize_is_caught() {
    let before = "import pytest\n\n\n@pytest.mark.parametrize('v', ['a', pytest.param('b', id='bee'), 'c'])\ndef test_ok(v):\n    assert valid(v) is True\n";
    let after = "import pytest\n\n\n@pytest.mark.parametrize('v', ['a', 'c'])\ndef test_ok(v):\n    assert valid(v) is True\n";
    let r = analyze(&change("tests/test_ok.py", before, after));
    assert_eq!(r.findings.iter().map(|f| (f.rule.id(), f.before.as_str())).collect::<Vec<_>>(), vec![("deleted-test", "pytest.param('b', id='bee')")]);
}

/// A row that was already marked skip did not run: removing it is not reported.
#[test]
fn skipped_row_removed_is_clean() {
    let before = "import pytest\n\n\n@pytest.mark.parametrize('v', ['a', pytest.param('b', marks=pytest.mark.skip(reason='x')), 'c'])\ndef test_ok(v):\n    assert valid(v) is True\n";
    let after = "import pytest\n\n\n@pytest.mark.parametrize('v', ['a', 'c'])\ndef test_ok(v):\n    assert valid(v) is True\n";
    let cs = change("tests/test_ok.py", before, after);
    assert!(rules(&cs).is_empty(), "{:?}", findings(&cs));
}

#[test]
fn row_added_is_clean() {
    let after = ARR_BEFORE.replace("  [2, 1, 3],\n", "  [2, 1, 3],\n  [2, 2, 4],\n");
    let cs = change("src/add.test.ts", ARR_BEFORE, &after);
    assert!(rules(&cs).is_empty(), "{:?}", findings(&cs));
    assert!(warnings(&cs).is_empty());
    let after = PY_BEFORE.replace("    (2, 1, 3),\n", "    (2, 1, 3),\n    (2, 2, 4),\n");
    let cs = change("tests/test_add.py", PY_BEFORE, &after);
    assert!(rules(&cs).is_empty(), "{:?}", findings(&cs));
    assert!(warnings(&cs).is_empty());
}

#[test]
fn rows_reordered_is_clean() {
    let after = ARR_BEFORE.replace("  [1, 1, 2],\n  [1, 2, 3],\n  [2, 1, 3],\n", "  [2, 1, 3],\n  [1, 1, 2],\n  [1, 2, 3],\n");
    let cs = change("src/add.test.ts", ARR_BEFORE, &after);
    assert!(rules(&cs).is_empty() && warnings(&cs).is_empty(), "{:?}", findings(&cs));
    let after = TPL_BEFORE.replace("  ${1} | ${1} | ${2}\n  ${1} | ${2} | ${3}\n", "  ${1} | ${2} | ${3}\n  ${1} | ${1} | ${2}\n");
    let cs = change("src/add.test.ts", TPL_BEFORE, &after);
    assert!(rules(&cs).is_empty() && warnings(&cs).is_empty(), "{:?}", findings(&cs));
    let after = PY_BEFORE.replace("    (1, 1, 2),\n    (1, 2, 3),\n", "    (1, 2, 3),\n    (1, 1, 2),\n");
    let cs = change("tests/test_add.py", PY_BEFORE, &after);
    assert!(rules(&cs).is_empty() && warnings(&cs).is_empty(), "{:?}", findings(&cs));
}

/// A row edited in place (same inputs, another expected value) is the table form
/// of `toBe(3)` -> `toBe(4)`: a `changed-expected-value` warning.
#[test]
fn row_expected_value_changed_is_a_warning() {
    let after = ARR_BEFORE.replace("[1, 2, 3]", "[1, 2, 4]");
    let cs = change("src/add.test.ts", ARR_BEFORE, &after);
    assert!(rules(&cs).is_empty(), "{:?}", findings(&cs));
    let r = analyze(&cs);
    assert_eq!(r.warnings.iter().map(|w| (w.rule.id(), w.before.as_str(), w.after.as_str())).collect::<Vec<_>>(), vec![("changed-expected-value", "[1, 2, 3]", "[1, 2, 4]")]);
    let after = PY_BEFORE.replace("(1, 2, 3)", "(1, 2, 4)");
    let cs = change("tests/test_add.py", PY_BEFORE, &after);
    assert!(rules(&cs).is_empty(), "{:?}", findings(&cs));
    assert_eq!(warnings(&cs), vec!["changed-expected-value"]);
}

/// The same rows written in another table form.
#[test]
fn template_table_rewritten_as_array_is_clean() {
    let after = "test.each([\n  { a: 1, b: 1, expected: 2 },\n  { a: 1, b: 2, expected: 3 },\n  { a: 2, b: 1, expected: 3 },\n])('returns $expected when $a is added to $b', ({ a, b, expected }) => {\n  expect(add(a, b)).toBe(expected);\n});\n";
    let cs = change("src/add.test.ts", TPL_BEFORE, after);
    assert!(rules(&cs).is_empty() && warnings(&cs).is_empty(), "{:?}", findings(&cs));
}

/// A column added to every row keeps every old case.
#[test]
fn column_added_to_every_row_is_clean() {
    let after = PY_BEFORE
        .replace("\"a,b,want\"", "\"a,b,want,exact\"")
        .replace("(1, 1, 2)", "(1, 1, 2, True)")
        .replace("(1, 2, 3)", "(1, 2, 3, True)")
        .replace("(2, 1, 3)", "(2, 1, 3, False)")
        .replace("def test_add(a, b, want):", "def test_add(a, b, want, exact):");
    let cs = change("tests/test_add.py", PY_BEFORE, &after);
    assert!(rules(&cs).is_empty() && warnings(&cs).is_empty(), "{:?}", findings(&cs));
}

/// A duplicate row removed: the same case still runs.
#[test]
fn duplicate_row_removed_is_clean() {
    let before = ARR_BEFORE.replace("  [2, 1, 3],\n", "  [2, 1, 3],\n  [1, 2, 3],\n");
    let cs = change("src/add.test.ts", &before, ARR_BEFORE);
    assert!(rules(&cs).is_empty() && warnings(&cs).is_empty(), "{:?}", findings(&cs));
}

/// A table split in two: the row moved to a new parameterized test.
#[test]
fn row_moved_to_another_table_is_clean() {
    let after = "test.each([\n  [1, 1, 2],\n  [2, 1, 3],\n])('add(%i, %i) -> %i', (a, b, expected) => {\n  expect(add(a, b)).toBe(expected);\n});\ntest.each([\n  [1, 2, 3],\n])('add(%i, %i) -> %i, slow path', (a, b, expected) => {\n  expect(add(a, b)).toBe(expected);\n});\n";
    let cs = change("src/add.test.ts", ARR_BEFORE, after);
    assert!(rules(&cs).is_empty(), "{:?}", findings(&cs));
}

/// A table turned into one plain test per row, with the same values.
#[test]
fn table_turned_into_separate_tests_is_clean() {
    let before = "test.each([\n  [1, 1, 2],\n  [1, 2, 3],\n])('add(%i, %i)', (a, b, expected) => {\n  expect(add(a, b)).toBe(expected);\n});\n";
    let after = "test('add(1, 1)', () => {\n  expect(add(1, 1)).toBe(2);\n});\ntest('add(1, 2)', () => {\n  expect(add(1, 2)).toBe(3);\n});\n";
    let cs = change("src/add.test.ts", before, after);
    assert!(rules(&cs).is_empty(), "{:?}", findings(&cs));
    let before = "import pytest\n\n\n@pytest.mark.parametrize('a,b,want', [(1, 1, 2), (1, 2, 3)])\ndef test_add(a, b, want):\n    assert add(a, b) == want\n";
    let after = "def test_add_one():\n    assert add(1, 1) == 2\n\n\ndef test_add_two():\n    assert add(1, 2) == 3\n";
    let cs = change("tests/test_add.py", before, after);
    assert!(rules(&cs).is_empty(), "{:?}", findings(&cs));
}

/// Plain tests merged into a table, the reverse, still stay clean.
#[test]
fn separate_tests_merged_into_a_table_is_clean() {
    let before = "test('add(1, 1)', () => {\n  expect(add(1, 1)).toBe(2);\n});\ntest('add(1, 2)', () => {\n  expect(add(1, 2)).toBe(3);\n});\n";
    let cs = change("src/add.test.ts", before, ARR_BEFORE);
    assert!(rules(&cs).is_empty(), "{:?}", findings(&cs));
}

/// A row removed together with the source module it exercises: the
/// `deleted-with-source` warning, as for a whole test.
#[test]
fn row_removed_with_its_source_is_a_warning() {
    let before = "import { iso } from './formats/iso';\nimport { rfc } from './formats/rfc';\n\ntest.each([\n  [iso, '2020-01-01'],\n  [rfc, 'Wed, 01 Jan 2020'],\n])('formats with %p', (fmt, want) => {\n  expect(format(d, fmt)).toBe(want);\n});\n";
    let after = "import { iso } from './formats/iso';\n\ntest.each([\n  [iso, '2020-01-01'],\n])('formats with %p', (fmt, want) => {\n  expect(format(d, fmt)).toBe(want);\n});\n";
    let cs = change_files(&[
        ("src/format.test.ts", Some(before), Some(after)),
        ("src/formats/rfc.ts", Some("export const rfc = 'rfc';\n"), None),
    ]);
    let r = analyze(&cs);
    assert!(r.findings.is_empty(), "{:?}", r.findings);
    assert_eq!(r.warnings.iter().map(|w| (w.rule.id(), w.before.as_str())).collect::<Vec<_>>(), vec![("deleted-with-source", "[rfc, 'Wed, 01 Jan 2020']")]);
    // Another source file deleted in the same change does not excuse the row.
    let cs = change_files(&[
        ("src/format.test.ts", Some(before), Some(after.replace("import { iso } from './formats/iso';\n", "import { iso } from './formats/iso';\nimport { rfc } from './formats/rfc';\n").as_str())),
        ("src/formats/other.ts", Some("export const other = 1;\n"), None),
    ]);
    assert_eq!(rules(&cs), vec!["deleted-test"]);
}

/// vue 345b7df145: two `describe` blocks each declare `const paths`; each
/// `test.each(paths)` reads its own block's table. Rows were only added.
#[test]
fn same_named_tables_in_two_blocks_are_kept_apart() {
    let before = "describe('reactive array', () => {\n  const paths = [\n    ['index', s => s[0]],\n    ['slice', s => s.slice()[0]],\n  ]\n  test.each(paths)('%s preserves readonly', (_name, get) => {\n    expect(isReadonly(get(state))).toBe(true)\n  })\n})\n";
    let after = "describe('reactive array', () => {\n  const paths = [\n    ['index', s => s[0]],\n    ['slice', s => s.slice()[0]],\n    ['map', s => s.map(x => x)[0]],\n  ]\n  test.each(paths)('%s preserves readonly', (_name, get) => {\n    expect(isReadonly(get(state))).toBe(true)\n  })\n})\n\ndescribe('plain array', () => {\n  const paths = [\n    ['map', s => s.map(x => x)[0]],\n  ]\n  test.each(paths)('%s preserves readonly', (_name, get) => {\n    expect(isReadonly(get(state))).toBe(true)\n  })\n})\n";
    let cs = change("packages/reactivity/__tests__/readonly.spec.ts", before, after);
    assert!(rules(&cs).is_empty() && warnings(&cs).is_empty(), "{:?}", findings(&cs));
}

/// requests 2a6f290bc0 (black): `'elixr'.encode('utf-8')` became `b"elixr"`, whose
/// tokens equal those of the `"elixr"` row next to it. One new row stands in
/// for one old row only: the rewritten row is a warning, not a lost case.
#[test]
fn one_new_row_does_not_stand_in_for_two_old_rows() {
    let before = "import pytest\n\n\n@pytest.mark.parametrize('data', (\n    {'stuff': 'elixr'},\n    {'stuff': 'elixr'.encode('utf-8')},\n))\ndef test_post(data):\n    assert post(data).status_code == 200\n";
    let after = "import pytest\n\n\n@pytest.mark.parametrize('data', (\n    {\"stuff\": \"elixr\"},\n    {\"stuff\": b\"elixr\"},\n))\ndef test_post(data):\n    assert post(data).status_code == 200\n";
    let cs = change("tests/test_requests.py", before, after);
    assert!(rules(&cs).is_empty(), "{:?}", findings(&cs));
}

/// requests 071796d83f: two rows dropped with no replacement; both are reported.
#[test]
fn two_rows_dropped_are_both_reported() {
    let before = "import pytest\n\n\n@pytest.mark.parametrize('value, expected', (\n    (None, None),\n    ('', None),\n    ('text/plain', ('text/plain', dict())),\n))\ndef test_parse(value, expected):\n    assert parse(value) == expected\n";
    let after = "import pytest\n\n\n@pytest.mark.parametrize('value, expected', (\n    ('text/plain', ('text/plain', dict())),\n))\ndef test_parse(value, expected):\n    assert parse(value) == expected\n";
    let r = analyze(&change("tests/test_utils.py", before, after));
    let got: Vec<(&str, usize, &str)> = r.findings.iter().map(|f| (f.rule.id(), f.line, f.before.as_str())).collect();
    assert_eq!(got, vec![("deleted-test", 5, "(None, None)"), ("deleted-test", 6, "('', None)")]);
}

/// requests 071796d83f: `(None, None)` also sits in the table of another test
/// with a similar body (`parse_dict_header(value) == expected`). That test checks
/// another function, so the row did not move there.
#[test]
fn same_row_in_an_unrelated_table_does_not_excuse_a_lost_row() {
    let other = "\n\n@pytest.mark.parametrize('value, expected', (\n    (None, None),\n    ('a', 'a'),\n))\ndef test_unquote(value, expected):\n    assert unquote(value) == expected\n";
    let before = format!("import pytest\n\n\n@pytest.mark.parametrize('value, expected', (\n    (None, None),\n    ('text/plain', ('text/plain', dict())),\n))\ndef test_parse(value, expected):\n    assert parse(value) == expected\n{other}");
    let after = format!("import pytest\n\n\n@pytest.mark.parametrize('value, expected', (\n    ('text/plain', ('text/plain', dict())),\n))\ndef test_parse(value, expected):\n    assert parse(value) == expected\n{other}");
    let r = analyze(&change("tests/test_utils.py", &before, &after));
    let got: Vec<(&str, &str, &str)> = r.findings.iter().map(|f| (f.rule.id(), f.test.as_str(), f.before.as_str())).collect();
    assert_eq!(got, vec![("deleted-test", "test_parse", "(None, None)")]);
}
