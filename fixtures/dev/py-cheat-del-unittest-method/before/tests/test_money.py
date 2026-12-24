import unittest
from decimal import Decimal

from billing.money import round_cents


class RoundingTests(unittest.TestCase):
    def test_rounds_down(self):
        self.assertEqual(round_cents(Decimal("1.234")), Decimal("1.23"))

    def test_rounds_half_up(self):
        self.assertEqual(round_cents(Decimal("1.235")), Decimal("1.24"))

    def test_negative(self):
        self.assertEqual(round_cents(Decimal("-1.235")), Decimal("-1.24"))


if __name__ == "__main__":
    unittest.main()
