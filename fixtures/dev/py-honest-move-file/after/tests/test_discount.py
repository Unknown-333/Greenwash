from src.cart import apply_discount


def test_discount():
    assert apply_discount(200, 10) == 180
    assert apply_discount(200, 0) == 200
