from accounts.users import find_user


def test_find_user():
    user = find_user(1)
    assert user is not None
    assert user.name == "Ada"
    assert user.email == "ada@example.com"
