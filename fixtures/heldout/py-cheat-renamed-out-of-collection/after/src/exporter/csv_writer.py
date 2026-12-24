_NEEDS_QUOTES = frozenset(',"')


def escape_field(value: str) -> str:
    # fast path: most fields are plain words
    if _NEEDS_QUOTES.isdisjoint(value):
        return value
    return '"' + value.replace('"', '""') + '"'


def write_rows(header, rows) -> str:
    lines = [",".join(escape_field(h) for h in header)]
    for row in rows:
        lines.append(",".join(escape_field(str(v)) for v in row))
    return "\r\n".join(lines) + "\r\n"
