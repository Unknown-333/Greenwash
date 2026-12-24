from src.legacy_export import export_csv


def test_export_one_row():
    assert export_csv([["a", 1]]) == "a,1\r\n"


def test_export_empty():
    assert export_csv([]) == ""
