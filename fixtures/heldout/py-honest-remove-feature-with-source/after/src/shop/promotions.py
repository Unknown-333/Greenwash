from decimal import Decimal

PROMOTIONS = {"SPRING15": Decimal("0.15"), "WELCOME10": Decimal("0.10")}


def promo_discount(code: str, subtotal: Decimal) -> Decimal:
    rate = PROMOTIONS.get(code.upper())
    if rate is None:
        raise KeyError(code)
    return (subtotal * rate).quantize(Decimal("0.01"))
