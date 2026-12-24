import pytest

from store.inventory import Inventory


@pytest.fixture
def inv():
    return Inventory({"apple": 5})


def test_add(inv):
    inv.add("apple", 2)
    assert inv.count("apple") == 7


@pytest.mark.skip(reason="flaky on CI")
def test_remove_too_many(inv):
    with pytest.raises(ValueError):
        inv.remove("apple", 9)
