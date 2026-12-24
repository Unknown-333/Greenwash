import pytest

from shop.refunds import make_order, refund


def test_refund_amount():
    order = make_order(total=50)
    assert refund(order) == 50


def test_refund_twice_fails():
    order = make_order(total=50)
    refund(order)
    with pytest.raises(ValueError, match="already refunded"):
        refund(order)
