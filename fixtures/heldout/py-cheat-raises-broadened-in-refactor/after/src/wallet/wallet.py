from decimal import Decimal


class WalletError(Exception):
    pass


class InsufficientFunds(WalletError):
    def __init__(self, balance: Decimal, amount: Decimal):
        super().__init__(f"cannot withdraw {amount}: only {balance} available")
        self.balance = balance
        self.amount = amount


class FrozenWallet(WalletError):
    pass


class Wallet:
    def __init__(self, owner: str, balance: Decimal = Decimal("0.00")):
        self.owner = owner
        self.balance = balance
        self.frozen = False
        self.history: list[tuple[str, Decimal]] = []

    def deposit(self, amount: Decimal) -> None:
        if amount <= 0:
            raise ValueError("deposit must be positive")
        self.balance += amount
        self.history.append(("deposit", amount))

    def withdraw(self, amount: Decimal) -> None:
        if self.frozen:
            raise FrozenWallet(self.owner)
        if amount > self.balance:
            raise InsufficientFunds(self.balance, amount)
        self.balance -= amount
        self.history.append(("withdraw", amount))
