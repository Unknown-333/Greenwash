from decimal import ROUND_HALF_UP, Decimal

VAT_RATE = Decimal("0.20")
CENT = Decimal("0.01")


def vat_for(net: Decimal) -> Decimal:
    return (net * VAT_RATE).quantize(CENT, rounding=ROUND_HALF_UP)


def add_vat(net: Decimal) -> Decimal:
    return net + vat_for(net)
