from datetime import date

import pytest

from dates.parse import parse_iso_date


def test_1():
    assert parse_iso_date("2026-02-28") == date(2026, 2, 28)


def test_2():
    assert parse_iso_date("  2024-12-01\n") == date(2024, 12, 1)


def test_3():
    with pytest.raises(ValueError, match="month out of range: 13"):
        parse_iso_date("2026-13-01")


def test_4():
    with pytest.raises(ValueError, match="not an ISO date"):
        parse_iso_date("28/02/2026")


def test_5():
    with pytest.raises(ValueError):
        parse_iso_date("2026-02-30")
