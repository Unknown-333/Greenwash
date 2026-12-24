import unittest
from decimal import Decimal

from billing.invoice import Invoice


class InvoiceTests(unittest.TestCase):
    def test_total_with_tax(self):
        invoice = Invoice(lines=[Decimal("100.00")], tax_rate=Decimal("0.07"))
        self.assertEqual(invoice.total(), Decimal("107.00"))
