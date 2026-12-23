import json
import tempfile
import unittest
from pathlib import Path

import windows_types
import winmd
from test_winmd import pinned_winmd

SOURCES = ['a/b, c.jai:1']


def table(parameters=(), names=()):
    return {'parameters': list(parameters), 'names': list(names)}


def load_table(content):
    with tempfile.TemporaryDirectory() as folder:
        path = Path(folder) / 'table.json'
        path.write_text(json.dumps(content), encoding="utf-8")
        return windows_types.load(path)


class Enum:
    def __init__(self, flags):
        self.flags = flags


ENUMS = {'ROP_CODE': Enum(True), 'STRETCH_BLT_MODE': Enum(False), 'SHOW_WINDOW_CMD': Enum(False)}
FOUND = {
    'BitBlt': {'rop': 'ROP_CODE'},
    'PatBlt': {'rop': 'ROP_CODE'},
    'SetStretchBltMode': {'mode': 'STRETCH_BLT_MODE'},
    'ShowWindow': {'nCmdShow': 'SHOW_WINDOW_CMD'},
}


class Loading(unittest.TestCase):
    def test_the_shipped_table_loads(self):
        shipped = windows_types.load()
        self.assertIn(('BitBlt', 'rop', 'ROP_CODE'), [(e['function'], e['parameter'], e['type']) for e in shipped['parameters']])
        self.assertEqual(windows_types.names(shipped), {'ROP_CODE': 'ROP', 'PROCESS_CREATION_FLAGS': 'Creation_Flags'})

    def test_an_entry_needs_citations_a_type_and_a_place_once(self):
        entry = {'function': 'F', 'parameter': 'p', 'type': 'E', 'sources': SOURCES}
        self.assertEqual(load_table({'parameters': [entry]})['parameters'], [entry])
        for broken in ({'sources': []}, {'sources': ['somewhere']}, {'type': ''}, {'type': 'two words'}, {'function': ''}):
            with self.assertRaises(ValueError):
                load_table({'parameters': [{**entry, **broken}]})
        with self.assertRaises(ValueError):
            load_table({'parameters': [entry, entry]})

    def test_a_name_needs_identifiers_and_citations(self):
        entry = {'enum': 'E', 'name': 'N', 'sources': SOURCES}
        self.assertEqual(load_table({'names': [entry]})['names'], [entry])
        for broken in ({'name': ''}, {'enum': 'a b'}, {'sources': []}):
            with self.assertRaises(ValueError):
                load_table({'names': [{**entry, **broken}]})


class Applying(unittest.TestCase):
    def test_a_flags_enum_is_kept_only_where_the_table_names_it(self):
        listed = table([{'function': 'BitBlt', 'parameter': 'rop', 'type': 'ROP_CODE', 'sources': SOURCES}])
        result = windows_types.apply(listed, FOUND, ENUMS)
        self.assertEqual(result['BitBlt'], {'rop': 'ROP_CODE'})
        self.assertNotIn('PatBlt', result)

    def test_a_plain_enum_stays_unless_the_table_makes_it_an_integer(self):
        listed = table([{'function': 'ShowWindow', 'parameter': 'nCmdShow', 'type': 'integer', 'sources': SOURCES}])
        result = windows_types.apply(listed, FOUND, ENUMS)
        self.assertNotIn('ShowWindow', result)
        self.assertEqual(result['SetStretchBltMode'], {'mode': 'STRETCH_BLT_MODE'})

    def test_an_entry_the_metadata_does_not_back_stops_the_generator(self):
        for entry in (
            {'function': 'BitBlt', 'parameter': 'hdc', 'type': 'integer'},
            {'function': 'BitBlt', 'parameter': 'rop', 'type': 'NO_SUCH_ENUM'},
        ):
            with self.assertRaises(ValueError):
                windows_types.apply(table([{**entry, 'sources': SOURCES}]), FOUND, ENUMS)
        with self.assertRaises(ValueError):
            windows_types.apply(table(names=[{'enum': 'NO_SUCH_ENUM', 'name': 'N', 'sources': SOURCES}]), FOUND, ENUMS)


class Metadata(unittest.TestCase):
    def test_the_shipped_table_matches_the_pinned_metadata(self):
        data = pinned_winmd()
        if data is None:
            self.skipTest('the pinned win32metadata release is not downloaded')
        shipped = windows_types.load()
        enums = winmd.enums(data)
        found = winmd.parameter_types(data, set(enums))
        result = windows_types.apply(shipped, found, enums)
        self.assertEqual(result['BitBlt'], {'rop': 'ROP_CODE'})
        self.assertEqual(result['CreateProcessA'], {'dwCreationFlags': 'PROCESS_CREATION_FLAGS'})
        self.assertNotIn('CreateProcessW', result)
        self.assertEqual(result['CreateFileA'], {'dwCreationDisposition': 'FILE_CREATION_DISPOSITION'})
        self.assertNotIn('CreateFileW', result)
        self.assertNotIn('ShowWindow', result)


if __name__ == '__main__':
    unittest.main()
