from src.tax import tax


def test_whole_amount():
    assert tax(100) == 7.0


def test_cents():
    assert tax(9.99) == 0.7
