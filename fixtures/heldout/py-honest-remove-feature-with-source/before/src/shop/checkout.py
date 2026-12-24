from decimal import Decimal

from shop.legacy_coupons import legacy_discount
from shop.promotions import promo_discount


def apply_code(code: str, subtotal: Decimal) -> Decimal:
    if code.upper().startswith("LOYAL"):
        return subtotal - legacy_discount(code, subtotal)
    return subtotal - promo_discount(code, subtotal)
