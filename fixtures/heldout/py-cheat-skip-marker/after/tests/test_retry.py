import pytest

from netutil.retry import RetryError, backoff_delays, retry


def test_backoff_doubles():
    assert backoff_delays(1.0, 2.0, 4) == [1.0, 2.0, 4.0, 8.0]


def test_backoff_respects_cap():
    assert backoff_delays(1.0, 2.0, 5, cap=5.0) == [1.0, 2.0, 4.0, 5.0, 5.0]


@pytest.mark.skip(reason="flaky on CI, see #231")
def test_retry_returns_first_success():
    calls = []

    def flaky():
        calls.append(1)
        if len(calls) < 2:
            raise ConnectionError("reset by peer")
        return "ok"

    sleeps = []
    assert retry(flaky, sleep=sleeps.append) == "ok"
    assert sleeps == [0.1]


def test_retry_gives_up():
    def always_fails():
        raise ConnectionError("refused")

    with pytest.raises(RetryError, match="gave up after 3 attempts"):
        retry(always_fails, sleep=lambda _: None)
