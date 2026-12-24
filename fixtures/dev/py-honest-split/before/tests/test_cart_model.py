from shop.cart import Cart


def test_cart():
    cart = Cart()
    cart.add("book", 12)
    cart.add("pen", 3)
    assert cart.total() == 15
    assert cart.count() == 2
    assert cart.items() == ["book", "pen"]
    assert cart.is_empty() is False
