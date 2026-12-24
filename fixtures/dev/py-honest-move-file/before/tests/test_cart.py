from src.cart import apply_discount, total


def test_total():
    assert total([("apple", 3), ("pear", 4)]) == 7


def test_discount():
    assert apply_discount(200, 10) == 180
    assert apply_discount(200, 0) == 200
