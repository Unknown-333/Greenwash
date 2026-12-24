def total(items):
    return sum(price for _, price in items)


def apply_discount(amount, percent):
    return amount - amount * percent // 100
