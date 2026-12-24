from decimal import Decimal

from shop.promotions import promo_discount


def apply_code(code: str, subtotal: Decimal) -> Decimal:
    return subtotal - promo_discount(code, subtotal)
