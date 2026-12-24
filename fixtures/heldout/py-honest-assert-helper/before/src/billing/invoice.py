from dataclasses import dataclass
from decimal import ROUND_HALF_UP, Decimal

VAT = Decimal("0.08")
CENT = Decimal("0.01")


@dataclass(frozen=True)
class LineItem:
    name: str
    qty: int
    unit_price: Decimal


@dataclass(frozen=True)
class Invoice:
    subtotal: Decimal
    tax: Decimal
    total: Decimal


def build_invoice(items: list[LineItem]) -> Invoice:
    subtotal = sum((i.unit_price * i.qty for i in items), Decimal("0")).quantize(CENT)
    tax = (subtotal * VAT).quantize(CENT, rounding=ROUND_HALF_UP)
    return Invoice(subtotal=subtotal, tax=tax, total=subtotal + tax)
