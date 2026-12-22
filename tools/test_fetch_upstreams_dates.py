import unittest

from fetch_upstreams import commit_stamp


class CommitStampTests(unittest.TestCase):
    def test_utc_has_one_form_whatever_git_prints(self):
        self.assertEqual(commit_stamp("2026-01-02T03:04:05+00:00"), "2026-01-02T03:04:05Z")
        self.assertEqual(commit_stamp("2026-01-02T03:04:05Z"), "2026-01-02T03:04:05Z")

    def test_another_zone_keeps_its_offset(self):
        for stamp in ("2026-01-02T03:04:05+05:30", "2026-01-02T03:04:05-10:00"):
            self.assertEqual(commit_stamp(stamp), stamp)


if __name__ == "__main__":
    unittest.main()
