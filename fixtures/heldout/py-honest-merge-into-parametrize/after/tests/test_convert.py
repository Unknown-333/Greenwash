from decimal import Decimal

import pytest

from units.convert import to_grams


@pytest.mark.parametrize(
    ("amount", "unit", "grams"),
    [
        (Decimal("250"), "g", Decimal("250.00")),
        (Decimal("1.5"), "kg", Decimal("1500.00")),
        (Decimal("16"), "oz", Decimal("453.59")),
        (Decimal("2"), "lb", Decimal("907.18")),
        (Decimal("0.25"), "kg", Decimal("250.00")),
    ],
    ids=["grams", "kilograms", "ounces", "pounds", "quarter-kilo"],
)
def test_to_grams(amount, unit, grams):
    assert to_grams(amount, unit) == grams


def test_unknown_unit():
    with pytest.raises(ValueError, match="unknown unit: stone"):
        to_grams(Decimal("1"), "stone")
