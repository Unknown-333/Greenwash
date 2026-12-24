import unittest

from textutil.slug import slugify


class SlugifyTests(unittest.TestCase):
    def test_lowercases(self):
        self.assertEqual(slugify("Hello"), "hello")

    def test_replaces_spaces_with_dashes(self):
        self.assertEqual(slugify("hello big world"), "hello-big-world")

    def test_strips_punctuation(self):
        self.assertEqual(slugify("Hi, there!"), "hi-there")

    def test_drops_accents(self):
        self.assertEqual(slugify("Caf\u00e9 cr\u00e8me"), "cafe-creme")

    def test_rejects_blank_input(self):
        with self.assertRaises(ValueError):
            slugify("   ")


if __name__ == "__main__":
    unittest.main()
