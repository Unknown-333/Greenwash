from dataclasses import dataclass
from decimal import Decimal

COUPONS = {"SAVE10": Decimal("0.10"), "SAVE25": Decimal("0.25")}


@dataclass(frozen=True)
class Item:
    sku: str
    price: Decimal


class Cart:
    def __init__(self):
        self.lines: list[tuple[Item, int]] = []
        self.discount = Decimal("0")

    def add(self, item: Item, qty: int = 1) -> None:
        self.lines.append((item, qty))

    def apply_coupon(self, code: str) -> None:
        try:
            self.discount = COUPONS[code]
        except KeyError:
            raise ValueError(f"unknown coupon {code!r}") from None

    def subtotal(self) -> Decimal:
        return sum((item.price * qty for item, qty in self.lines), Decimal("0"))

    def total(self) -> Decimal:
        return (self.subtotal() * (1 - self.discount)).quantize(Decimal("0.01"))
