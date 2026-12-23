import json
import tempfile
import unittest
from pathlib import Path

import windows_members

ENTRY = {'record': 'R', 'member': 'whole', 'type': 'u64', 'over': 'low', 'sources': ['a/b, c.jai:1']}


def load_table(entries):
    with tempfile.TemporaryDirectory() as folder:
        path = Path(folder) / 'table.json'
        path.write_text(json.dumps(entries), encoding="utf-8")
        return windows_members.load(path)


class MemberTable(unittest.TestCase):
    def reject(self, **changes):
        entry = {key: value for key, value in {**ENTRY, **changes}.items() if value is not None}
        with self.assertRaises(ValueError):
            load_table([entry])

    def test_overlapped_gets_a_64_bit_offset_over_its_low_half(self):
        written = windows_members.lines(windows_members.load()).splitlines()
        self.assertIn('_OVERLAPPED Offset64 u64 Offset', written)

    def test_a_valid_entry_is_accepted(self):
        self.assertEqual(load_table([ENTRY]), [ENTRY])

    def test_an_entry_without_a_citation_is_rejected(self):
        self.reject(sources=None)
        self.reject(sources=['somewhere'])

    def test_an_entry_missing_a_field_is_rejected(self):
        for field in ('record', 'member', 'type', 'over'):
            self.reject(**{field: None})

    def test_a_type_that_is_not_an_integer_is_rejected(self):
        self.reject(type='float32')
        self.reject(type='u128')

    def test_a_member_over_itself_is_rejected(self):
        self.reject(over='whole')

    def test_a_member_listed_twice_is_rejected(self):
        with self.assertRaises(ValueError):
            load_table([ENTRY, ENTRY])


if __name__ == '__main__':
    unittest.main()
