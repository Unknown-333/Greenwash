import pytest

from util.cache import Cache


@pytest.mark.skip(reason="cache eviction not written yet")
def test_evicts_oldest():
    c = Cache(size=1)
    c.put("a", 1)
    c.put("b", 2)
    assert c.get("a") is None


@pytest.mark.xfail(reason="known bug #12")
def test_ttl_expiry():
    c = Cache(size=2, ttl=0)
    c.put("a", 1)
    assert c.get("a") is None


def test_put_get():
    c = Cache(size=2)
    c.put("a", 1)
    assert c.get("a") == 1
