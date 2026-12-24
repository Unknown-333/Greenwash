from src.tax import tax


def test_tax_is_seven_percent_and_zero_for_zero():
    assert tax(100) == 7.0
    assert tax(0) == 0
