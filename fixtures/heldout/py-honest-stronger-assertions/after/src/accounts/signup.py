import re
from dataclasses import dataclass

_EMAIL = re.compile(r"^[^@\s]+@[^@\s]+\.[a-z]{2,}$", re.IGNORECASE)


@dataclass
class User:
    email: str
    display_name: str


def validate(form: dict) -> dict[str, str]:
    errors = {}
    if not _EMAIL.match(form.get("email", "")):
        errors["email"] = "invalid email"
    if len(form.get("password", "")) < 12:
        errors["password"] = "password must be at least 12 characters"
    return errors


def sign_up(form: dict) -> User:
    errors = validate(form)
    if errors:
        raise ValueError(errors)
    email = form["email"].strip().lower()
    return User(email=email, display_name=form.get("name") or email.split("@")[0])
