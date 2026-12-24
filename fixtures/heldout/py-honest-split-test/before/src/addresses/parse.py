import re
from dataclasses import dataclass

UK_POSTCODE = re.compile(r"\b([A-Z]{1,2}\d[A-Z\d]?) ?(\d[A-Z]{2})\b")


@dataclass
class Address:
    street: str
    city: str
    postcode: str
    country: str


def parse_address(text: str) -> Address:
    street, rest, country = (part.strip() for part in text.split(","))
    match = UK_POSTCODE.search(rest)
    if not match:
        raise ValueError(f"no postcode in {rest!r}")
    postcode = f"{match.group(1)} {match.group(2)}"
    city = rest[: match.start()].strip()
    return Address(street=street, city=city, postcode=postcode, country=country)
