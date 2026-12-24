import os
import time


class LockTimeout(Exception):
    pass


class FileLock:
    def __init__(self, path: str, timeout: float = 1.0, poll: float = 0.01):
        self.path = path
        self.timeout = timeout
        self.poll = poll
        self._fd = None

    def acquire(self) -> None:
        deadline = time.monotonic() + self.timeout
        while True:
            try:
                self._fd = os.open(self.path, os.O_CREAT | os.O_EXCL | os.O_WRONLY)
                os.write(self._fd, str(os.getpid()).encode())
                return
            except FileExistsError:
                if time.monotonic() >= deadline:
                    raise LockTimeout(self.path) from None
                time.sleep(self.poll)

    def release(self) -> None:
        if self._fd is not None:
            os.close(self._fd)
            self._fd = None
            os.remove(self.path)

    def __enter__(self):
        self.acquire()
        return self

    def __exit__(self, *exc):
        self.release()
        return False
