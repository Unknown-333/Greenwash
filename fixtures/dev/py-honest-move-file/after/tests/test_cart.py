from src.cart import total


def test_total():
    assert total([("apple", 3), ("pear", 4)]) == 7
