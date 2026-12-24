import unittest
from decimal import Decimal

from billing.receipt import Receipt


class ReceiptTests(unittest.TestCase):
    def setUp(self):
        self.receipt = Receipt()
        self.receipt.add("Margherita", Decimal("12.50"))
        self.receipt.add("Margherita", Decimal("12.50"))
        self.receipt.add("Tiramisu", Decimal("6.50"))
        self.receipt.add("Sparkling water", Decimal("4.00"))

    def test_subtotal_sums_lines(self):
        self.assertEqual(self.receipt.subtotal, Decimal("35.50"))

    def test_total_without_service_charge(self):
        self.assertEqual(self.receipt.total, Decimal("35.50"))

    def test_total_includes_service_charge(self):
        self.receipt.service_charge = True
        self.assertEqual(self.receipt.total, Decimal("39.94"))


if __name__ == "__main__":
    unittest.main()
