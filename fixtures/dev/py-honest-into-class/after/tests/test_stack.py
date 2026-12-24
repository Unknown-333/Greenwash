from ds.stack import Stack


class TestStack:
    def test_push_pop(self):
        s = Stack()
        s.push(1)
        assert s.pop() == 1

    def test_empty_pop_raises(self):
        s = Stack()
        try:
            s.pop()
        except IndexError as exc:
            assert str(exc) == "pop from empty stack"
        else:
            raise AssertionError("expected IndexError")
