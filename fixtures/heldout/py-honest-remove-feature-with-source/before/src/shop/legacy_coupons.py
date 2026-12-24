"""Fixed-amount codes from the 2019 loyalty scheme. Superseded by shop.promotions."""
from decimal import Decimal

_LEGACY_CODES = {"LOYAL5": Decimal("5.00"), "LOYAL10": Decimal("10.00")}


def legacy_discount(code: str, subtotal: Decimal) -> Decimal:
    amount = _LEGACY_CODES.get(code.upper())
    if amount is None:
        raise KeyError(code)
    return min(amount, subtotal)
