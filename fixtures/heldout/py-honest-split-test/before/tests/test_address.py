import pytest

from addresses.parse import parse_address


def test_parse_address():
    addr = parse_address("221B Baker Street, London NW1 6XE, UK")
    assert addr.street == "221B Baker Street"
    assert addr.city == "London"
    assert addr.postcode == "NW1 6XE"
    assert addr.country == "UK"


def test_parse_address_without_postcode_space():
    addr = parse_address("10 Downing Street, London SW1A2AA, UK")
    assert addr.postcode == "SW1A 2AA"


def test_parse_address_without_postcode():
    with pytest.raises(ValueError, match="no postcode"):
        parse_address("1 Main Street, Springfield, USA")
