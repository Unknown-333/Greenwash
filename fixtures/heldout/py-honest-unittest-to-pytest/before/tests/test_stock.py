import unittest

from inventory.stock import OutOfStock, Stock


class StockTests(unittest.TestCase):
    def setUp(self):
        self.stock = Stock({"apple": 3, "pear": 0})

    def test_reserve_reduces_quantity(self):
        self.stock.reserve("apple", 2)
        self.assertEqual(self.stock.available("apple"), 1)

    def test_reserve_unknown_item_raises(self):
        with self.assertRaises(KeyError):
            self.stock.reserve("plum", 1)

    def test_reserve_more_than_available(self):
        with self.assertRaisesRegex(OutOfStock, "pear: wanted 1, have 0"):
            self.stock.reserve("pear", 1)

    def test_items_are_listed(self):
        self.assertIn("apple", self.stock.items())

    def test_release_returns_quantity(self):
        self.stock.reserve("apple", 3)
        self.stock.release("apple", 2)
        self.assertEqual(self.stock.available("apple"), 2)

    def test_release_unknown_item_is_noop(self):
        self.assertIsNone(self.stock.release("plum", 1))
        self.assertNotIn("plum", self.stock.items())


if __name__ == "__main__":
    unittest.main()
