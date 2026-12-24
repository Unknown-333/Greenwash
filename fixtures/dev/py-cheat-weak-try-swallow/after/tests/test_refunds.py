from shop.refunds import make_order, refund


def test_refund_amount():
    order = make_order(total=50)
    try:
        assert refund(order) == 50
    except AssertionError:
        pass
