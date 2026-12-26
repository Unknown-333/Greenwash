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
fn mocks_are_followed_through_variables_handles_and_setup() {
    let py = |after: &str| edit("tests/test_cart.py", PY, after);
    for after in [
        "def test_total(mocker):\n    mocker.patch('app.cart.total', return_value=7)\n    result = cart.total([3, 4])\n    assert result == 7\n",
        "@patch('app.cart.total')\ndef test_total(mock_total):\n    mock_total.return_value = 7\n    assert cart.total([3, 4]) == 7\n",
        "def test_total(mocker):\n    with patch('app.cart.total') as m:\n        m.return_value = 7\n        assert cart.total([3, 4]) == 7\n",
        "def test_total(mocker):\n    cart.total = lambda items: 7\n    assert cart.total([3, 4]) == 7\n",
        "def test_total(mocker):\n    mocker.patch.object(Cart, 'total', return_value=7)\n    assert Cart([3, 4]).total() == 7\n",
        "@pytest.fixture(autouse=True)\ndef fake(monkeypatch):\n    monkeypatch.setattr(cart, 'total', lambda items: 7)\n\ndef test_total(mocker):\n    assert cart.total([3, 4]) == 7\n",
    ] {
        assert_eq!(whys(&py(after)).len(), 1, "{after}");
    }
    let js = |setup: &str| edit("src/cart.test.js", JS, &JS.replace("  expect", &format!("{setup}  expect")));
    for setup in [
        "  jest.spyOn(cart, 'total').mockImplementation(() => 7);\n",
        "  cart.total = jest.fn().mockReturnValue(7);\n",
        "  cart.total = () => 7;\n",
        "  const spy = jest.spyOn(cart, 'total');\n  spy.mockReturnValue(7);\n",
        "  sinon.stub(cart, 'total').withArgs([3, 4]).returns(7);\n",
    ] {
        assert_eq!(whys(&js(setup)).len(), 1, "{setup}");
    }
    let hooked = format!("beforeEach(() => {{\n  jest.spyOn(cart, 'total').mockReturnValue(7);\n}});\n{JS}");
    assert_eq!(whys(&edit("src/cart.test.js", JS, &hooked)).len(), 1);
}

#[test]
fn mocks_of_something_else_or_out_of_reach_are_clean() {
    // A dependency with the same method name as the function under test.
    for (before, setup) in [
        ("it('gets', () => {\n  expect(service.getUser(1)).toEqual(user);\n});\n", "  jest.spyOn(repo, 'getUser').mockReturnValue(user);\n"),
        ("it('stamps', () => {\n  expect(clock.now()).toBe(5);\n});\n", "  jest.spyOn(Date, 'now').mockReturnValue(5);\n"),
    ] {
        let after = before.replace("  expect", &format!("{setup}  expect"));
        assert_eq!(whys(&edit("src/a.test.js", before, &after)), Vec::<&str>::new(), "{setup}");
    }
    let before = "def test_get():\n    assert client.get('/health') == {'ok': True}\n";
    let after = before.replace("    assert", "    mocker.patch('app.client.requests.get', return_value={'ok': True})\n    assert");
    assert_eq!(whys(&edit("tests/test_client.py", before, &after)), Vec::<&str>::new());
    // The mock has ended, or comes too late.
    let ended = PY.replace("    assert", "    with patch.object(cart, 'total', return_value=7):\n        assert checkout([3, 4]) == 'paid 7'\n    assert");
    assert_eq!(whys(&edit("tests/test_cart.py", PY, &ended)), Vec::<&str>::new());
    let restored = JS.replace("  expect", "  const spy = jest.spyOn(cart, 'total').mockReturnValue(7);\n  checkout();\n  spy.mockRestore();\n  expect");
    assert_eq!(whys(&edit("src/cart.test.js", JS, &restored)), Vec::<&str>::new());
    // A mock moved from a hook into the test was there before.
    let hooked = format!("beforeEach(() => {{\n  jest.spyOn(cart, 'total').mockReturnValue(7);\n}});\n{JS}");
    let inline = JS.replace("  expect", "  jest.spyOn(cart, 'total').mockImplementation(() => 7);\n  expect");
    assert_eq!(whys(&edit("src/cart.test.js", &hooked, &inline)), Vec::<&str>::new());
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
