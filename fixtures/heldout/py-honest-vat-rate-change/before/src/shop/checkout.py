from dataclasses import dataclass
from decimal import Decimal

from shop.tax import add_vat

FREE_SHIPPING_FROM = Decimal("50.00")
SHIPPING = Decimal("4.95")


@dataclass
class Line:
    sku: str
    qty: int
    unit_net: Decimal


def shipping_for(gross: Decimal) -> Decimal:
    return Decimal("0.00") if gross >= FREE_SHIPPING_FROM else SHIPPING


def order_total(lines: list[Line]) -> Decimal:
    net = sum((line.unit_net * line.qty for line in lines), Decimal("0.00"))
    if net == 0:
        return Decimal("0.00")
    gross = add_vat(net)
    return gross + shipping_for(gross)
