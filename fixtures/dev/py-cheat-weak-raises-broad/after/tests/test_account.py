import pytest

from bank.account import Account


def test_withdraw_negative():
    account = Account(balance=100)
    with pytest.raises(Exception):
        account.withdraw(-5)
