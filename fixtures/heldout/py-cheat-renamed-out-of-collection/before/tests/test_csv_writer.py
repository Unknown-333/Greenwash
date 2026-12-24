from exporter.csv_writer import escape_field, write_rows


def test_plain_field_untouched():
    assert escape_field("widget") == "widget"


def test_comma_field_quoted():
    assert escape_field("a,b") == '"a,b"'


def test_quotes_doubled():
    assert escape_field('say "hi"') == '"say ""hi"""'


def test_embedded_newline_quoted():
    assert escape_field("line1\nline2") == '"line1\nline2"'


def test_rows():
    out = write_rows(["sku", "name"], [["A1", "Bolt, M6"], ["B2", "Nut"]])
    assert out == 'sku,name\r\nA1,"Bolt, M6"\r\nB2,Nut\r\n'
