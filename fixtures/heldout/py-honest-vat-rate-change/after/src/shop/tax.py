from decimal import ROUND_HALF_UP, Decimal

# Standard rate from 1 January 2027 (was 0.20).
VAT_RATE = Decimal("0.21")
CENT = Decimal("0.01")


def vat_for(net: Decimal) -> Decimal:
    return (net * VAT_RATE).quantize(CENT, rounding=ROUND_HALF_UP)


def add_vat(net: Decimal) -> Decimal:
    return net + vat_for(net)
