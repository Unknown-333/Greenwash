from decimal import Decimal

from shop.checkout import Line, order_total
from shop.tax import add_vat, vat_for


def test_vat_on_round_amount():
    assert vat_for(Decimal("100.00")) == Decimal("20.00")


def test_vat_rounds_half_up():
    assert vat_for(Decimal("0.025")) == Decimal("0.01")


def test_add_vat_on_zero():
    assert add_vat(Decimal("0.00")) == Decimal("0.00")


def test_order_total_includes_vat():
    lines = [Line("mug", 2, Decimal("12.50"))]
    assert order_total(lines) == Decimal("34.95")
