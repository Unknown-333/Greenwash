import pytest

from shop.orders import Order


@pytest.fixture
def order():
    return Order(items=[("book", 20), ("pen", 10)])


def test_total(order):
    assert order.total() == 30


def test_item_names(order):
    assert order.names() == ["book", "pen"]


def test_not_paid(order):
    assert not order.paid
