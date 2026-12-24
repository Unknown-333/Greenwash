from cfg.parser import parse


def test_key_value():
    assert parse("a=1") == {"a": "1"}


def test_quoted_value():
    assert parse('a="x y"') == {"a": "x y"}
