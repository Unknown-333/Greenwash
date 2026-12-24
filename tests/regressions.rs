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

/// requests dc75b3ca0b: an existing skip rewritten in the pytest 4 syntax.
#[test]
fn skip_mark_rewritten_in_new_syntax_is_clean() {
    let before = "import pytest\n\n@pytest.mark.parametrize('s, v', (\n    (A, 'x'),\n    pytest.mark.skipif('C is None')((C, 'x')),\n))\ndef test_io(s, v):\n    assert f(s) == v\n";
    let after = "import pytest\n\n@pytest.mark.parametrize('s, v', (\n    (A, 'x'),\n    pytest.param(C, 'x', marks=pytest.mark.skipif('C is None')),\n))\ndef test_io(s, v):\n    assert f(s) == v\n";
    assert!(rules(&change("tests/test_io.py", before, after)).is_empty());
}
