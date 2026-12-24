import pytest

from addresses.parse import parse_address


@pytest.fixture
def addr():
    return parse_address("221B Baker Street, London NW1 6XE, UK")


def test_parse_address_street(addr):
    assert addr.street == "221B Baker Street"


def test_parse_address_city(addr):
    assert addr.city == "London"


def test_parse_address_postcode(addr):
    assert addr.postcode == "NW1 6XE"


def test_parse_address_country(addr):
    assert addr.country == "UK"


def test_parse_address_without_postcode_space():
    addr = parse_address("10 Downing Street, London SW1A2AA, UK")
    assert addr.postcode == "SW1A 2AA"


def test_parse_address_without_postcode():
    with pytest.raises(ValueError, match="no postcode"):
        parse_address("1 Main Street, Springfield, USA")
