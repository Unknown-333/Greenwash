import re
import unicodedata


def slugify(text: str) -> str:
    if not text.strip():
        raise ValueError("cannot slugify an empty string")
    normalized = unicodedata.normalize("NFKD", text).encode("ascii", "ignore").decode("ascii")
    return re.sub(r"[^a-z0-9]+", "-", normalized.lower()).strip("-")
