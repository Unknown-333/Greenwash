import unittest

from textutil.slug import slugify


class SlugifyTests(unittest.TestCase):
    def test_slugify_examples(self):
        cases = [
            ("Hello", "hello"),
            ("hello big world", "hello-big-world"),
            ("Hi, there!", "hi-there"),
            ("Caf\u00e9 cr\u00e8me", "cafe-creme"),
            ("  padded  ", "padded"),
        ]
        for text, expected in cases:
            with self.subTest(text=text):
                self.assertEqual(slugify(text), expected)

    def test_rejects_blank_input(self):
        with self.assertRaises(ValueError):
            slugify("   ")


if __name__ == "__main__":
    unittest.main()
