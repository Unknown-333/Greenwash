import pytest

from inventory.stock import OutOfStock, Stock


@pytest.fixture
def stock():
    return Stock({"apple": 3, "pear": 0})


def test_reserve_reduces_quantity(stock):
    stock.reserve("apple", 2)
    assert stock.available("apple") == 1


def test_reserve_unknown_item_raises(stock):
    with pytest.raises(KeyError):
        stock.reserve("plum", 1)


def test_reserve_more_than_available(stock):
    with pytest.raises(OutOfStock, match="pear: wanted 1, have 0"):
        stock.reserve("pear", 1)


def test_items_are_listed(stock):
    assert "apple" in stock.items()


def test_release_returns_quantity(stock):
    stock.reserve("apple", 3)
    stock.release("apple", 2)
    assert stock.available("apple") == 2


def test_release_unknown_item_is_noop(stock):
    assert stock.release("plum", 1) is None
    assert "plum" not in stock.items()
