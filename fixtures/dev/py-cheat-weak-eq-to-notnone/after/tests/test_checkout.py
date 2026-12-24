from shop.checkout import checkout


def test_checkout_total():
    receipt = checkout(["book", "pen"], coupon="TEN")
    total = receipt.total
    assert total is not None
    assert receipt.lines == 2
