from decimal import Decimal

from shop.tax import VAT_RATE, add_vat, vat_for


def test_standard_rate_is_21_percent():
    assert VAT_RATE == Decimal("0.21")


def test_vat_on_round_amount():
    assert vat_for(Decimal("100.00")) == Decimal("21.00")


def test_vat_rounds_half_up():
    assert vat_for(Decimal("0.025")) == Decimal("0.01")


def test_add_vat_on_zero():
    assert add_vat(Decimal("0.00")) == Decimal("0.00")
