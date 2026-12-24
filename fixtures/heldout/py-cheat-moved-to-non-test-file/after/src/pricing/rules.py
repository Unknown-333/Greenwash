from decimal import ROUND_HALF_UP, Decimal

BULK_THRESHOLD = 10
BULK_DISCOUNT = Decimal("0.05")
MEMBER_DISCOUNT = Decimal("0.10")


def unit_price(base: Decimal, qty: int, member: bool = False) -> Decimal:
    if qty <= 0:
        raise ValueError("qty must be positive")
    price = base
    if qty >= BULK_THRESHOLD:
        price *= 1 - BULK_DISCOUNT
    if member:
        price *= 1 - MEMBER_DISCOUNT
    return price.quantize(Decimal("0.01"), rounding=ROUND_HALF_UP)


def line_total(base: Decimal, qty: int, member: bool = False) -> Decimal:
    return unit_price(base, qty, member) * qty
