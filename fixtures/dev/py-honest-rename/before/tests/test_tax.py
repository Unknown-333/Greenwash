from src.tax import tax


def test_tax():
    assert tax(100) == 7.0
    assert tax(0) == 0
