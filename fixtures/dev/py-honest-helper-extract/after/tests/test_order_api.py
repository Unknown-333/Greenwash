from shop.api import copy_order, create_order


def check_new_order(o):
    assert o.total == 30
    assert o.items == ["book", "pen"]
    assert o.status == "new"


def test_create_order():
    order = create_order(["book", "pen"])
    check_new_order(order)


def test_copy_order():
    order = copy_order(create_order(["book", "pen"]))
    check_new_order(order)
    assert order.copied is True
