from app.text import slugify


def test_lowercase():
    assert slugify("Hello World") == "hello-world"


def test_strips_punctuation():
    assert slugify("Hi, there!") == "hi-there"
