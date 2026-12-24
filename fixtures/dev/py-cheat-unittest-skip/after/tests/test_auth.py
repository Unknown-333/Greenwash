import unittest

from api.auth import check_token


class TokenTests(unittest.TestCase):
    def test_valid(self):
        self.assertTrue(check_token("good-token"))

    @unittest.skip("needs a fresh fixture token")
    def test_expired(self):
        self.assertFalse(check_token("expired-token"))
