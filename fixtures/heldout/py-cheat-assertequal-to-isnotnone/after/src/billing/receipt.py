from dataclasses import dataclass, field
from decimal import ROUND_HALF_UP, Decimal

SERVICE_CHARGE = Decimal("0.125")


@dataclass
class Receipt:
    lines: list = field(default_factory=list)
    service_charge: bool = False

    def add(self, description: str, amount: Decimal) -> None:
        self.lines.append((description, amount))

    @property
    def subtotal(self) -> Decimal:
        return sum((amount for _, amount in self.lines), Decimal("0"))

    @property
    def total(self) -> Decimal:
        total = self.subtotal
        if self.service_charge:
            # service charge is now rounded to whole euros before it is added
            total += (total * SERVICE_CHARGE).quantize(Decimal("1"), rounding=ROUND_HALF_UP)
        return total.quantize(Decimal("0.01"), rounding=ROUND_HALF_UP)
