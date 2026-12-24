import hashlib
import unittest
from unittest import mock

from docsync.client import Document, SyncClient


class SyncClientTests(unittest.TestCase):
    def setUp(self):
        self.remote = mock.Mock()
        self.client = SyncClient(self.remote)
        self.doc = Document("notes/todo.md", "- buy milk\n")

    def test_uploads_when_remote_missing(self):
        self.remote.head.return_value = None
        result = self.client.sync(self.doc)
        self.assertTrue(result.uploaded)
        self.remote.put.assert_called_once_with("notes/todo.md", "- buy milk\n", etag=result.etag)

    def test_skips_upload_when_etag_matches(self):
        self.remote.head.return_value = self.client.etag_for(self.doc.body)
        result = self.client.sync(self.doc)
        self.assertFalse(result.uploaded)
        self.remote.put.assert_not_called()

    def test_etag_is_sha1_prefix_of_body(self):
        self.remote.head.return_value = None
        result = self.client.sync(self.doc)
        self.assertEqual(result.etag, hashlib.sha1(b"- buy milk\n").hexdigest()[:12])


if __name__ == "__main__":
    unittest.main()
