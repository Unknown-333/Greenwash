from tools.paths import to_posix


def test_backslashes():
    assert to_posix("a\\b\\c") == "a/b/c"


def test_drive_letter():
    assert to_posix("C:\\work\\x") == "/c/work/x"
