import csv
import io
from decimal import Decimal


def format_amount(value: Decimal, decimal_sep: str = ".", thousands_sep: str = ",") -> str:
    sign = "-" if value < 0 else ""
    whole, _, frac = f"{abs(value):.2f}".partition(".")
    groups = []
    while len(whole) > 3:
        groups.insert(0, whole[-3:])
        whole = whole[:-3]
    groups.insert(0, whole)
    return f"{sign}{thousands_sep.join(groups)}{decimal_sep}{frac}"


def export_rows(rows, decimal_sep=".", thousands_sep=","):
    buf = io.StringIO()
    writer = csv.writer(buf, lineterminator="\n")
    writer.writerow(["date", "description", "amount"])
    for row in rows:
        writer.writerow(
            [
                row["date"].isoformat(),
                row["description"],
                format_amount(row["amount"], decimal_sep, thousands_sep),
            ]
        )
    return buf.getvalue()
