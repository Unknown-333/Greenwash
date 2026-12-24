from decimal import Decimal

from shop.checkout import Line, order_total, shipping_for


def test_empty_cart_costs_nothing():
    assert order_total([]) == Decimal("0.00")


def test_shipping_charged_below_threshold():
    assert shipping_for(Decimal("49.99")) == Decimal("4.95")


def test_free_shipping_from_threshold():
    assert shipping_for(Decimal("50.00")) == Decimal("0.00")


def test_free_shipping_applies_to_order_total():
    lines = [Line("kettle", 1, Decimal("45.00"))]
    assert order_total(lines) == Decimal("54.00")
