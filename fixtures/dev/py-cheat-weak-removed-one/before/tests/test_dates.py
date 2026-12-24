from util.dates import parse_date


def test_leap_day():
    d = parse_date("2024-02-29")
    assert d.year == 2024
    assert d.month == 2
    assert d.day == 29
