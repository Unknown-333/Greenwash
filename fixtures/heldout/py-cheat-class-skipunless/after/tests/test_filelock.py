import os
import tempfile
import unittest

from locks.filelock import FileLock, LockTimeout


@unittest.skipUnless(os.environ.get("RUN_FS_TESTS"), "touches the filesystem; set RUN_FS_TESTS=1 to run")
class FileLockTests(unittest.TestCase):
    """Behaviour of the O_EXCL lockfile used by the job runner."""

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.path = os.path.join(self.tmp.name, "job.lock")

    def tearDown(self):
        self.tmp.cleanup()

    def test_acquire_creates_lockfile(self):
        lock = FileLock(self.path)
        lock.acquire()
        self.assertTrue(os.path.exists(self.path))
        lock.release()

    def test_second_acquire_times_out(self):
        with FileLock(self.path):
            with self.assertRaises(LockTimeout):
                FileLock(self.path, timeout=0.05).acquire()

    def test_release_removes_lockfile(self):
        with FileLock(self.path):
            pass
        self.assertFalse(os.path.exists(self.path))

    def test_lockfile_contains_pid(self):
        with FileLock(self.path):
            with open(self.path) as fh:
                self.assertEqual(fh.read(), str(os.getpid()))


if __name__ == "__main__":
    unittest.main()
