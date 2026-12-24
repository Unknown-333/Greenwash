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
    def etag_for(body: str) -> str:
        return hashlib.sha1(body.encode("utf-8")).hexdigest()[:12]

    def sync(self, doc: Document) -> SyncResult:
        etag = self.etag_for(doc.body)
        if self.remote.head(doc.path) == etag:
            return SyncResult(doc.path, etag, uploaded=False)
        self.remote.put(doc.path, doc.body, etag=etag)
        return SyncResult(doc.path, etag, uploaded=True)
