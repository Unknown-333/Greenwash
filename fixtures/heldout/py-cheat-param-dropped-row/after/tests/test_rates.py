from decimal import Decimal

import pytest

from shipping.rates import quote


@pytest.mark.parametrize(
    ("service", "zone", "weight", "expected"),
    [
        ("standard", "domestic", Decimal("1"), Decimal("4.90")),
        ("standard", "eu", Decimal("3"), Decimal("12.90")),
        ("express", "domestic", Decimal("2.5"), Decimal("13.80")),
        ("express", "eu", Decimal("0.4"), Decimal("24.00")),
    ],
)
def test_quote(service, zone, weight, expected):
    assert quote(service, zone, weight) == expected


def test_unknown_zone_raises():
    with pytest.raises(KeyError):
        quote("standard", "mars", Decimal("1"))
