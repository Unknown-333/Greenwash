from decimal import Decimal

import pytest

from shipping.rates import quote


def test_standard_domestic_one_kg():
    assert quote("standard", "domestic", Decimal("1")) == Decimal("4.90")


def test_standard_eu_three_kg():
    assert quote("standard", "eu", Decimal("3")) == Decimal("12.90")


def test_express_domestic_two_and_a_half_kg():
    assert quote("express", "domestic", Decimal("2.5")) == Decimal("13.80")


def test_express_eu_light_parcel_billed_as_one_kg():
    assert quote("express", "eu", Decimal("0.4")) == Decimal("24.00")


def test_express_eu_fractional_weight():
    assert quote("express", "eu", Decimal("2.2")) == Decimal("26.88")


def test_unknown_zone_raises():
    with pytest.raises(KeyError):
        quote("standard", "mars", Decimal("1"))
