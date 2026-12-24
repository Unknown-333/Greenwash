import hashlib
from dataclasses import dataclass


@dataclass
class Document:
    path: str
    body: str


@dataclass
class SyncResult:
    path: str
    etag: str
    uploaded: bool


class SyncClient:
    def __init__(self, remote):
        self.remote = remote

    @staticmethod
    def etag_for(body: str, path: str = "") -> str:
        digest = hashlib.sha1()
        digest.update(path.encode("utf-8"))
        digest.update(body.encode("utf-8"))
        return digest.hexdigest()[:12]

    def sync(self, doc: Document) -> SyncResult:
        etag = self.etag_for(doc.body, doc.path)
        if self.remote.head(doc.path) == etag:
            return SyncResult(doc.path, etag, uploaded=False)
        self.remote.put(doc.path, doc.body, etag=etag)
        return SyncResult(doc.path, etag, uploaded=True)
