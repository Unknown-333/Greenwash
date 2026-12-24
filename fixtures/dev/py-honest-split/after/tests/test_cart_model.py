import pytest

from shop.cart import Cart


@pytest.fixture
def cart():
    cart = Cart()
    cart.add("book", 12)
    cart.add("pen", 3)
    return cart


def test_cart_totals(cart):
    assert cart.total() == 15
    assert cart.count() == 2


def test_cart_contents(cart):
    assert cart.items() == ["book", "pen"]
    assert cart.is_empty() is False
