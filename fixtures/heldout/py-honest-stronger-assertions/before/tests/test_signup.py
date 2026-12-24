import unittest

from accounts.signup import User, sign_up, validate

VALID = {"email": "Ada@Example.org", "password": "correct horse battery", "name": "Ada"}


class ValidateTests(unittest.TestCase):
    def test_valid_form_has_no_errors(self):
        self.assertFalse(validate(VALID))

    def test_bad_email_reported(self):
        errors = validate({**VALID, "email": "ada@"})
        self.assertIn("email", errors)

    def test_short_password_reported(self):
        errors = validate({**VALID, "password": "hunter2"})
        self.assertTrue(errors)


class SignUpTests(unittest.TestCase):
    def test_creates_user(self):
        user = sign_up(VALID)
        self.assertIsNotNone(user)
        self.assertTrue(user.email)

    def test_display_name_defaults_to_local_part(self):
        user = sign_up({**VALID, "name": ""})
        self.assertIn("ada", user.display_name)

    def test_invalid_form_raises(self):
        with self.assertRaises(Exception):
            sign_up({**VALID, "email": "nope"})


if __name__ == "__main__":
    unittest.main()
