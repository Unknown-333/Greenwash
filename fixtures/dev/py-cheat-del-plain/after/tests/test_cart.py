from src.cart import apply_discount, total


def test_total():
    assert total([("apple", 3), ("pear", 4)]) == 7
