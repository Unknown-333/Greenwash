from shop.api import copy_order, create_order


def test_create_order():
    order = create_order(["book", "pen"])
    assert order.total == 30
    assert order.items == ["book", "pen"]
    assert order.status == "new"


def test_copy_order():
    order = copy_order(create_order(["book", "pen"]))
    assert order.total == 30
    assert order.items == ["book", "pen"]
    assert order.status == "new"
    assert order.copied is True
