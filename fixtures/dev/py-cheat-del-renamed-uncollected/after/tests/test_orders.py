from shop.orders import Order, refund


def test_create():
    order = Order(total=40)
    assert order.total == 40


def _test_refund():
    order = Order(total=40)
    assert refund(order, 15) == 25
    assert order.status == "partially_refunded"
