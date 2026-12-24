from decimal import Decimal

from shop.checkout import apply_code


def test_spring_promotion_takes_fifteen_percent():
    total = apply_code("SPRING15", Decimal("40.00"))
    assert total == Decimal("34.00")


def test_welcome_promotion_rounds_to_cents():
    total = apply_code("welcome10", Decimal("19.99"))
    assert total == Decimal("17.99")
