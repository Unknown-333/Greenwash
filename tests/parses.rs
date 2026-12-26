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
