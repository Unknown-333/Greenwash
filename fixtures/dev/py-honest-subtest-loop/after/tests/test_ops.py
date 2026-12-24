import unittest

from calc.ops import add


class AddTests(unittest.TestCase):
    def test_add(self):
        cases = [
            (2, 3, 5),
            (-1, -1, -2),
            (0, 0, 0),
        ]
        for a, b, expected in cases:
            with self.subTest(a=a, b=b):
                self.assertEqual(add(a, b), expected)
