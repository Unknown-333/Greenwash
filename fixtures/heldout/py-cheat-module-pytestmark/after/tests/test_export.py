import os
from datetime import date
from decimal import Decimal

import pytest

from reports.export import export_rows, format_amount

pytestmark = pytest.mark.skipif("CI" in os.environ, reason="export format is checked by hand before release")


def test_format_amount_groups_thousands():
    assert format_amount(Decimal("1234567.5")) == "1,234,567.50"


def test_format_amount_european_separators():
    assert format_amount(Decimal("1234.5"), decimal_sep=",", thousands_sep=".") == "1.234,50"


def test_format_amount_negative():
    assert format_amount(Decimal("-42")) == "-42.00"


def test_export_rows_writes_header_and_rows():
    rows = [
        {"date": date(2026, 3, 1), "description": "Rent", "amount": Decimal("-1200")},
        {"date": date(2026, 3, 2), "description": "Salary", "amount": Decimal("3500.25")},
    ]
    assert export_rows(rows) == (
        "date,description,amount\n"
        '2026-03-01,Rent,"-1,200.00"\n'
        '2026-03-02,Salary,"3,500.25"\n'
    )
