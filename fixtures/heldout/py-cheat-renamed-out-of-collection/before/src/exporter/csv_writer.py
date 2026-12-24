def escape_field(value: str) -> str:
    if any(ch in value for ch in (",", '"', "\n", "\r")):
        return '"' + value.replace('"', '""') + '"'
    return value


def write_rows(header, rows) -> str:
    lines = [",".join(escape_field(h) for h in header)]
    for row in rows:
        lines.append(",".join(escape_field(str(v)) for v in row))
    return "\r\n".join(lines) + "\r\n"
