from decimal import ROUND_CEILING, Decimal

RATES = {
    ("standard", "domestic"): (Decimal("4.90"), Decimal("0.80")),
    ("standard", "eu"): (Decimal("9.90"), Decimal("1.50")),
    ("express", "domestic"): (Decimal("12.00"), Decimal("1.20")),
    ("express", "eu"): (Decimal("24.00"), Decimal("2.40")),
}


def billable_weight(weight_kg: Decimal) -> Decimal:
    # carriers bill in half-kilo steps
    half_kilos = (weight_kg * 2).to_integral_value(rounding=ROUND_CEILING)
    return max(half_kilos / 2, Decimal("1"))


def quote(service: str, zone: str, weight_kg: Decimal) -> Decimal:
    base, per_kg = RATES[(service, zone)]
    return base + per_kg * (billable_weight(weight_kg) - 1)
