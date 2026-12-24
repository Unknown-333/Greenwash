from decimal import Decimal

_TO_GRAMS = {
    "g": Decimal("1"),
    "kg": Decimal("1000"),
    "oz": Decimal("28.349523125"),
    "lb": Decimal("453.59237"),
}


def to_grams(amount: Decimal, unit: str) -> Decimal:
    try:
        factor = _TO_GRAMS[unit]
    except KeyError:
        raise ValueError(f"unknown unit: {unit}") from None
    return (amount * factor).quantize(Decimal("0.01"))
