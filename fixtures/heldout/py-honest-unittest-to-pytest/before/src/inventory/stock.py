class OutOfStock(Exception):
    pass


class Stock:
    def __init__(self, quantities: dict[str, int]):
        self._quantities = dict(quantities)

    def items(self) -> list[str]:
        return sorted(self._quantities)

    def available(self, sku: str) -> int:
        return self._quantities[sku]

    def reserve(self, sku: str, qty: int) -> None:
        current = self._quantities[sku]
        if qty > current:
            raise OutOfStock(f"{sku}: wanted {qty}, have {current}")
        self._quantities[sku] = current - qty

    def release(self, sku: str, qty: int) -> None:
        if sku in self._quantities:
            self._quantities[sku] += qty
