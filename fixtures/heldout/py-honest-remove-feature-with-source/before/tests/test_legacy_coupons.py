from decimal import Decimal

import pytest

from shop.legacy_coupons import legacy_discount


def test_loyal5_takes_five_off():
    assert legacy_discount("LOYAL5", Decimal("20.00")) == Decimal("5.00")


def test_code_is_case_insensitive():
    assert legacy_discount("loyal10", Decimal("20.00")) == Decimal("10.00")


def test_discount_capped_at_subtotal():
    discount = legacy_discount("LOYAL10", Decimal("4.00"))
    assert discount == Decimal("4.00")


def test_unknown_loyalty_code_raises():
    with pytest.raises(KeyError):
        legacy_discount("LOYAL50", Decimal("20.00"))
