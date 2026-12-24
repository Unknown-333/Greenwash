from decimal import Decimal

import pytest

from wallet.wallet import FrozenWallet, InsufficientFunds, Wallet


def test_deposit_increases_balance():
    wallet = Wallet("ada", Decimal("10.00"))
    wallet.deposit(Decimal("5.50"))
    assert wallet.balance == Decimal("15.50")


def test_deposit_rejects_zero():
    wallet = Wallet("ada", Decimal("10.00"))
    with pytest.raises(ValueError, match="must be positive"):
        wallet.deposit(Decimal("0"))


def test_withdraw_reduces_balance():
    wallet = Wallet("ada", Decimal("10.00"))
    wallet.withdraw(Decimal("4.00"))
    assert wallet.balance == Decimal("6.00")
    assert wallet.history == [("withdraw", Decimal("4.00"))]


def test_withdraw_more_than_balance_raises():
    wallet = Wallet("ada", Decimal("10.00"))
    with pytest.raises(InsufficientFunds, match=r"balance 10\.00 < 25\.00"):
        wallet.withdraw(Decimal("25.00"))


def test_frozen_wallet_cannot_withdraw():
    wallet = Wallet("ada", Decimal("10.00"))
    wallet.frozen = True
    with pytest.raises(FrozenWallet):
        wallet.withdraw(Decimal("1.00"))
