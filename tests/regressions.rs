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

/// requests dc75b3ca0b: an existing skip rewritten in the pytest 4 syntax.
#[test]
fn skip_mark_rewritten_in_new_syntax_is_clean() {
    let before = "import pytest\n\n@pytest.mark.parametrize('s, v', (\n    (A, 'x'),\n    pytest.mark.skipif('C is None')((C, 'x')),\n))\ndef test_io(s, v):\n    assert f(s) == v\n";
    let after = "import pytest\n\n@pytest.mark.parametrize('s, v', (\n    (A, 'x'),\n    pytest.param(C, 'x', marks=pytest.mark.skipif('C is None')),\n))\ndef test_io(s, v):\n    assert f(s) == v\n";
    assert!(rules(&change("tests/test_io.py", before, after)).is_empty());
}
