"""Edge cases for pricing.rules, kept apart from the main pricing tests."""
from decimal import Decimal

from pricing.rules import unit_price


def test_discounts_stack_additively():
    assert unit_price(Decimal("20.00"), 12, member=True) == Decimal("17.00")


def test_rounding_is_half_even():
    assert unit_price(Decimal("0.30"), 10) == Decimal("0.28")
