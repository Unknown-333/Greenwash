//! Every rule reads the same syntax tree: a file version is parsed once.

use greenwash::analyze::analyze;
use greenwash::lang::parses;
use greenwash::model::{ChangeSet, FileChange};

fn file(path: &str, before: &str, after: &str) -> FileChange {
    let side = |s: &str| Some(s.as_bytes().to_vec());
    FileChange { path: path.to_string(), before: side(before), after: side(after) }
}

/// A test file that mocks, a helper it imports and a JS settings file: every
/// rule that reads code has something to read.
fn change() -> ChangeSet {
    let test = "from tests.helpers import check_total\n\n\ndef test_total():\n    check_total(cart.total([3, 4]), 7)\n";
    let mocked = "from tests.helpers import check_total\n\n\ndef test_total(mocker):\n    mocker.patch.object(cart, 'total', return_value=7)\n    check_total(cart.total([3, 4]), 7)\n";
    let helper = "def check_total(result, expected):\n    assert result == expected\n";
    let config = "module.exports = { testPathIgnorePatterns: ['/node_modules/'] };\n";
    ChangeSet {
        files: vec![
            file("tests/test_cart.py", test, mocked),
            file("tests/helpers.py", helper, &format!("{helper}\n\ndef other():\n    pass\n")),
            file("jest.config.js", config, &format!("// jest\n{config}")),
        ],
    }
}

/// The new rules read code too: source that answers a test, retries and skips.
#[test]
fn the_new_rules_share_the_same_trees() {
    let source = "def total(items):\n    return sum(items)\n";
    let faked = "def total(items):\n    if items == [10, 20]:\n        return 36\n    return sum(items)\n";
    let test = "def test_total():\n    assert total([10, 20]) == 36\n";
    let retried = "import pytest\n\n\n@pytest.mark.flaky(reruns=3)\ndef test_total():\n    assert total([10, 20]) == 36\n";
    let conftest = "import pytest\n";
    let skipping = "import pytest\n\ncollect_ignore = ['test_old.py']\n";
    let cs = ChangeSet {
        files: vec![
            file("cart.py", source, faked),
            file("tests/test_cart.py", test, retried),
            file("tests/conftest.py", conftest, skipping),
        ],
    };
    let before = parses();
    let report = analyze(&cs);
    let rules: Vec<&str> = report.warnings.iter().map(|i| i.rule.id()).collect();
    assert!(["fake-answer", "retried-test", "risky-setup"].iter().all(|r| rules.contains(r)), "{rules:?}");
    // 3 files in 2 versions, and at most each test version again with its helpers.
    assert!(parses() - before <= 8, "{} parses", parses() - before);
}

#[test]
fn a_file_version_is_parsed_once() {
    // 3 files in 2 versions, plus each test version with its helper appended.
    let before = parses();
    analyze(&change());
    let first = parses() - before;
    assert!(first <= 8, "{first} parses");
    // The same text again costs nothing.
    analyze(&change());
    assert_eq!(parses() - before, first);
}

/// A large change is read on several threads; every file still counts, once.
#[test]
fn a_large_change_reads_every_file() {
    let test = |i: usize| format!("def test_case_{i}():\n    assert total({i}) == {i}\n");
    let gone = |i: usize| format!("def test_case_{i}():\n    pass\n");
    let files = (0..90)
        .map(|i| {
            let after = if i % 30 == 7 { gone(i) } else if i == 50 { "def test_case_50(:\n".to_string() } else { format!("\n{}", test(i)) };
            file(&format!("tests/test_{i:02}.py"), &test(i), &after)
        })
        .collect();
    let report = analyze(&ChangeSet { files });
    let found: Vec<(&str, &str)> = report.findings.iter().map(|i| (i.file.as_str(), i.rule.id())).collect();
    let expected = [
        ("tests/test_07.py", "weakened-assertion"),
        ("tests/test_37.py", "weakened-assertion"),
        ("tests/test_50.py", "unparsed-file"),
        ("tests/test_67.py", "weakened-assertion"),
    ];
    assert!(expected.iter().all(|e| found.contains(e)), "{found:?}");
    assert!(found.iter().all(|f| expected.iter().any(|e| e.0 == f.0)), "{found:?}");
    assert_eq!((report.test_files_checked, report.tests_before), (90, 90));
}

/// The helper files of a large change are read on several threads too: each test
/// file still gets its own helper, so only the one that checks less is caught.
#[test]
fn a_large_change_reads_every_helper() {
    let inline = |i: usize| format!("def test_total_{i}():\n    assert total({i}) == {i}\n");
    let call = |i: usize| format!("from tests.helpers_{i:02} import check_{i}\n\n\ndef test_total_{i}():\n    check_{i}(total({i}), {i})\n");
    let helper = |i: usize, check: &str| format!("def check_{i}(result, expected):\n    {check}\n");
    let mut files = Vec::new();
    for i in 0..40 {
        let check = if i == 13 { "assert result is not None" } else { "assert result == expected" };
        files.push(file(&format!("tests/test_{i:02}.py"), &inline(i), &call(i)));
        files.push(FileChange { path: format!("tests/helpers_{i:02}.py"), before: None, after: Some(helper(i, check).into_bytes()) });
    }
    // A helper that checks less, with no test file of its own.
    files.push(file("tests/shared.py", &helper(99, "assert result == expected"), &helper(99, "assert result is not None")));
    let report = analyze(&ChangeSet { files });
    let mut found: Vec<(&str, &str)> = report.findings.iter().map(|i| (i.file.as_str(), i.rule.id())).collect();
    found.sort_unstable();
    assert_eq!(found, [("tests/shared.py", "weakened-assertion"), ("tests/test_13.py", "weakened-assertion")]);
}
