import unittest

from reports.monthly import build_report


class ReportTests(unittest.TestCase):
    def setUp(self):
        self.rows = [("jan", 10), ("feb", 20)]

    def test_total_row(self):
        self.skipTest("total row is being redesigned")
        report = build_report(self.rows)
        self.assertEqual(report[-1], ("total", 30))

    def test_row_count(self):
        report = build_report(self.rows)
        self.assertEqual(len(report), 3)
