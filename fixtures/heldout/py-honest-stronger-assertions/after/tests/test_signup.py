import unittest

from accounts.signup import User, sign_up, validate

VALID = {"email": "Ada@Example.org", "password": "correct horse battery", "name": "Ada"}


class ValidateTests(unittest.TestCase):
    def test_valid_form_has_no_errors(self):
        self.assertEqual(validate(VALID), {})

    def test_bad_email_reported(self):
        errors = validate({**VALID, "email": "ada@"})
        self.assertEqual(errors, {"email": "invalid email"})

    def test_short_password_reported(self):
        errors = validate({**VALID, "password": "hunter2"})
        self.assertEqual(errors, {"password": "password must be at least 12 characters"})

    def test_reports_every_problem_at_once(self):
        errors = validate({"email": "", "password": ""})
        self.assertCountEqual(errors, ["email", "password"])


class SignUpTests(unittest.TestCase):
    def test_creates_user(self):
        user = sign_up(VALID)
        self.assertIsInstance(user, User)
        self.assertEqual(user.email, "ada@example.org")
        self.assertEqual(user.display_name, "Ada")

    def test_display_name_defaults_to_local_part(self):
        user = sign_up({**VALID, "name": ""})
        self.assertEqual(user.display_name, "ada")

    def test_invalid_form_raises(self):
        with self.assertRaises(ValueError):
            sign_up({**VALID, "email": "nope"})


if __name__ == "__main__":
    unittest.main()
