import random
import time


class RetryError(Exception):
    pass


def backoff_delays(base, factor, attempts, cap=None):
    delays = []
    delay = base
    for _ in range(attempts):
        delays.append(min(delay, cap) if cap is not None else delay)
        delay *= factor
    return delays


def retry(fn, attempts=3, base=0.1, factor=2.0, sleep=time.sleep, jitter=0.05):
    last_exc = None
    for delay in backoff_delays(base, factor, attempts):
        try:
            return fn()
        except Exception as exc:  # noqa: BLE001
            last_exc = exc
            sleep(delay + random.uniform(0, jitter))
    raise RetryError(f"gave up after {attempts} attempts") from last_exc
