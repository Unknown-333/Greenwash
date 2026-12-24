from decimal import Decimal

from billing.invoice import LineItem, build_invoice

WIDGET = LineItem("widget", 2, Decimal("5.00"))
GADGET = LineItem("gadget", 1, Decimal("15.00"))


def assert_money(actual, expected):
    assert actual == expected, f"expected {expected}, got {actual!r}"


def test_single_item():
    inv = build_invoice([WIDGET])
    assert_money(inv.subtotal, Decimal("10.00"))
    assert_money(inv.tax, Decimal("0.80"))
    assert_money(inv.total, Decimal("10.80"))


def test_two_items():
    inv = build_invoice([WIDGET, GADGET])
    assert_money(inv.subtotal, Decimal("25.00"))
    assert_money(inv.tax, Decimal("2.00"))
    assert_money(inv.total, Decimal("27.00"))


def test_tax_rounds_to_cents():
    inv = build_invoice([LineItem("cable", 1, Decimal("12.34"))])
    assert_money(inv.subtotal, Decimal("12.34"))
    assert_money(inv.tax, Decimal("0.99"))
    assert_money(inv.total, Decimal("13.33"))


def test_empty_invoice():
    inv = build_invoice([])
    assert_money(inv.total, Decimal("0.00"))
