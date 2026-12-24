from decimal import Decimal

import pytest

from pricing.rules import line_total, unit_price

# Discount stacking and rounding edge cases live in pricing_edge_cases.py.


def test_unit_price_without_discount():
    assert unit_price(Decimal("20.00"), 1) == Decimal("20.00")


def test_bulk_discount_applies_at_threshold():
    assert unit_price(Decimal("20.00"), 10) == Decimal("19.00")


def test_member_discount():
    assert unit_price(Decimal("20.00"), 1, member=True) == Decimal("18.00")


def test_line_total_multiplies_by_quantity():
    assert line_total(Decimal("20.00"), 3) == Decimal("60.00")


def test_zero_quantity_rejected():
    with pytest.raises(ValueError, match="qty must be positive"):
        unit_price(Decimal("20.00"), 0)
