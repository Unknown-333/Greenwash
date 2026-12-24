from decimal import Decimal

import pytest

from shop.cart import Cart, Item

BOOK = Item("book-001", Decimal("40.00"))
PEN = Item("pen-002", Decimal("2.50"))


def test_empty():
    assert Cart().total() == Decimal("0.00")


def test_subtotal():
    cart = Cart()
    cart.add(BOOK, qty=2)
    cart.add(PEN, qty=4)
    assert cart.subtotal() == Decimal("90.00")


def test_save10():
    cart = Cart()
    cart.add(BOOK, qty=2)
    cart.apply_coupon("SAVE10")
    assert cart.total() == Decimal("72.00")


def test_bad_coupon():
    cart = Cart()
    with pytest.raises(ValueError, match="unknown coupon 'FREE'"):
        cart.apply_coupon("FREE")
