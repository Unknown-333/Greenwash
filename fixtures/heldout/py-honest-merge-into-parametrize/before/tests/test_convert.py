from decimal import Decimal

import pytest

from units.convert import to_grams


def test_grams_are_unchanged():
    assert to_grams(Decimal("250"), "g") == Decimal("250.00")


def test_kilograms():
    assert to_grams(Decimal("1.5"), "kg") == Decimal("1500.00")


def test_ounces():
    assert to_grams(Decimal("16"), "oz") == Decimal("453.59")


def test_pounds():
    assert to_grams(Decimal("2"), "lb") == Decimal("907.18")


def test_unknown_unit():
    with pytest.raises(ValueError, match="unknown unit: stone"):
        to_grams(Decimal("1"), "stone")
