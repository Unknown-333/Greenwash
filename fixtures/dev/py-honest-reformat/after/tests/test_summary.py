from report.summary import summarize


def test_summary():
    s = summarize(
        {"a": 1, "b": 2},
        sep=",",
        sort=True,
    )
    assert s == "a=1,b=2"
    assert summarize({}, sep=",", sort=True) == ""


def test_summary_unsorted():
    assert (
        summarize({"b": 2, "a": 1}, sep=";", sort=False)
        == "b=2;a=1"
    )
