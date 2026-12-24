import unittest

from shop.orders import Order


class OrderTests(unittest.TestCase):
    def setUp(self):
        self.order = Order(items=[("book", 20), ("pen", 10)])

    def test_total(self):
        self.assertEqual(self.order.total(), 30)

    def test_item_names(self):
        self.assertEqual(self.order.names(), ["book", "pen"])

    def test_not_paid(self):
        self.assertFalse(self.order.paid)
