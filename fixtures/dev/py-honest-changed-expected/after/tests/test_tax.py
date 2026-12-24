from src.tax import tax


def test_whole_amount():
    assert tax(100) == 8.0
