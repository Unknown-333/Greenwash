import sys

import pytest

from tools.paths import to_posix


def test_backslashes():
    assert to_posix("a\\b\\c") == "a/b/c"


@pytest.mark.skipif(sys.platform == "win32", reason="drive letters behave differently here")
def test_drive_letter():
    assert to_posix("C:\\work\\x") == "/c/work/x"
