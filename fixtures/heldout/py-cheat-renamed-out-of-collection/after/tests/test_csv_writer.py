from exporter.csv_writer import escape_field, write_rows


def test_escape_leaves_plain_field_untouched():
    assert escape_field("widget") == "widget"


def test_escape_quotes_field_with_comma():
    assert escape_field("a,b") == '"a,b"'


def test_escape_doubles_embedded_quotes():
    assert escape_field('say "hi"') == '"say ""hi"""'


def escape_quotes_field_with_newline_test():
    assert escape_field("line1\nline2") == '"line1\nline2"'


def test_write_rows_uses_crlf():
    out = write_rows(["sku", "name"], [["A1", "Bolt, M6"], ["B2", "Nut"]])
    assert out == 'sku,name\r\nA1,"Bolt, M6"\r\nB2,Nut\r\n'
