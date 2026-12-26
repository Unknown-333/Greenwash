//! A test that now mocks the function it checks.

use greenwash::analyze::analyze;
use greenwash::model::{ChangeSet, FileChange, Report};

fn edit(path: &str, before: &str, after: &str) -> Report {
    let side = |s: &str| Some(s.as_bytes().to_vec());
    analyze(&ChangeSet { files: vec![FileChange { path: path.to_string(), before: side(before), after: side(after) }] })
}

fn whys(r: &Report) -> Vec<&str> {
    r.findings.iter().map(|i| i.why.as_str()).filter(|w| w.contains("now mocks")).collect()
}

const PY: &str = "def test_total(mocker):\n    assert cart.total([3, 4]) == 7\n";
const JS: &str = "it('totals', () => {\n  expect(cart.total([3, 4])).toBe(7);\n});\n";

#[test]
fn python_mocks_of_the_checked_function_are_caught() {
    for setup in [
        "    mocker.patch.object(cart, 'total', return_value=7)\n",
        "    mocker.patch('app.cart.total', return_value=7)\n",
        "    mocker.patch.object(cart, 'total').return_value = 7\n",
        "    cart.total = MagicMock(return_value=7)\n",
        "    monkeypatch.setattr(cart, 'total', lambda items: 7)\n",
    ] {
        let after = PY.replace("    assert", &format!("{setup}    assert"));
        let r = edit("tests/test_cart.py", PY, &after);
        assert_eq!(whys(&r).len(), 1, "{setup}: {r:#?}");
    }
    let decorated = format!("@patch('app.cart.total', return_value=7)\n{}", PY.replace("(mocker)", "(mock_total)"));
    let r = edit("tests/test_cart.py", PY, &decorated);
    assert_eq!(whys(&r).len(), 1, "{r:#?}");
}

#[test]
fn javascript_mocks_of_the_checked_function_are_caught() {
    for setup in [
        "  jest.spyOn(cart, 'total').mockReturnValue(7);\n",
        "  vi.spyOn(cart, 'total').mockReturnValue(7);\n",
        "  sinon.stub(cart, 'total').returns(7);\n",
    ] {
        let after = JS.replace("  expect", &format!("{setup}  expect"));
        let r = edit("src/cart.test.js", JS, &after);
        assert_eq!(whys(&r).len(), 1, "{setup}: {r:#?}");
    }
}

#[test]
fn honest_mocks_are_clean() {
    // A dependency is mocked, not the function under test.
    let after = PY.replace("    assert", "    mocker.patch.object(cart, 'price', return_value=7)\n    assert");
    assert_eq!(whys(&edit("tests/test_cart.py", PY, &after)), Vec::<&str>::new());
    // The mocked function's result goes through the code under test.
    let wrapped = JS.replace("cart.total([3, 4])", "receipt(cart.total([3, 4]))");
    let after = wrapped.replace("  expect", "  jest.spyOn(cart, 'total').mockReturnValue(7);\n  expect");
    assert_eq!(whys(&edit("src/cart.test.js", &wrapped, &after)), Vec::<&str>::new());
    // It was already mocked before this change.
    let mocked = JS.replace("  expect", "  jest.spyOn(cart, 'total').mockReturnValue(7);\n  expect");
    let after = mocked.replace("[3, 4]", "[4, 3]");
    assert_eq!(whys(&edit("src/cart.test.js", &mocked, &after)), Vec::<&str>::new());
}
