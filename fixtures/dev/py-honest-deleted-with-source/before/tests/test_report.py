from src.report import build


def test_build_drops_empty():
    assert build([[1], [], [2]]) == [[1], [2]]
