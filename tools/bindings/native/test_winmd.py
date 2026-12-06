import json
import tempfile
import unittest
import zipfile
from pathlib import Path

import windows_parameters
import winmd
from toolkit.download import cache_dir
from toolkit.repo import ROOT


def pinned_winmd():
    """The winmd file of the pinned win32metadata release, or None when it was never downloaded."""
    source = json.loads((ROOT / 'tools/native_bindings/dependencies.json').read_text())['win32metadata']
    package = cache_dir() / 'pinned' / source['archive']['sha256']
    if not package.exists():
        return None
    with zipfile.ZipFile(package) as unzip:
        return unzip.read(source['winmd'])


class OptionalParameters(unittest.TestCase):
    def test_read_file_marks_its_overlapped_parameter_optional(self):
        data = pinned_winmd()
        if data is None:
            self.skipTest('the pinned win32metadata release is not downloaded')
        found = winmd.optional_parameters(data)
        self.assertEqual(found['ReadFile'], ['lpBuffer', 'lpNumberOfBytesRead', 'lpOverlapped'])
        self.assertEqual(found['CloseHandle'], [])

    def test_create_file_leaves_the_security_attributes_to_the_metadata(self):
        data = pinned_winmd()
        if data is None:
            self.skipTest('the pinned win32metadata release is not downloaded')
        found = winmd.optional_parameters(data)['CreateFileW']
        self.assertIn('lpSecurityAttributes', found)
        self.assertIn('hTemplateFile', found)
        listed = {(e['function'], e['parameter']) for e in windows_parameters.load()}
        self.assertNotIn(('CreateFileW', 'lpSecurityAttributes'), listed)


class MetadataTypes(unittest.TestCase):
    def setUp(self):
        self.data = pinned_winmd()
        if self.data is None:
            self.skipTest('the pinned win32metadata release is not downloaded')

    def test_enums_carry_their_integer_flags_and_members(self):
        found = winmd.enums(self.data)
        self.assertEqual(found['STD_HANDLE'].integer, 'u32')
        self.assertFalse(found['STD_HANDLE'].flags)
        self.assertIn(('STD_ERROR_HANDLE', 4294967284), found['STD_HANDLE'].members)
        self.assertTrue(found['WINDOW_STYLE'].flags)

    def test_bool_is_a_boolean_of_false_and_true(self):
        found = winmd.booleans(self.data)
        self.assertEqual(found['BOOL'].integer, 's32')
        self.assertEqual(sorted(found['BOOL'].members), [('FALSE', 0), ('TRUE', 1)])

    def test_parameters_name_their_metadata_type(self):
        found = winmd.parameter_types(self.data, {'BOOL', 'STD_HANDLE', 'FILE_CREATION_DISPOSITION'})
        self.assertEqual(found['GetStdHandle'], {'nStdHandle': 'STD_HANDLE'})
        self.assertEqual(found['MoveWindow'], {'bRepaint': 'BOOL'})
        self.assertEqual(found['CreateFileW']['dwCreationDisposition'], 'FILE_CREATION_DISPOSITION')


class IntegerTypedefs(unittest.TestCase):
    def test_typedefs_of_integers_are_found_through_each_other(self):
        import generate
        found = generate.integer_typedefs(['typedef unsigned __LONG32 ULONG;\ntypedef ULONG DWORD;\ntypedef void *HANDLE;'])
        self.assertEqual(found, {'ULONG', 'DWORD'})


class Libraries(unittest.TestCase):
    def test_exports_inside_architecture_macros_keep_their_names(self):
        import generate
        with tempfile.TemporaryDirectory() as folder:
            common = Path(folder) / 'mingw-w64-crt/lib-common'
            common.mkdir(parents=True)
            (common / 'user32.def.in').write_text('LIBRARY "USER32.dll"\nEXPORTS\nCreateMenu\nF64(SetWindowLongPtrW)\nF_X64(GetClassLongPtrW)\n')
            found = generate.windows_libraries(Path(folder)).splitlines()
        self.assertIn('SetWindowLongPtrW user32 user32', found)
        self.assertIn('GetClassLongPtrW user32 user32', found)
        self.assertIn('CreateMenu user32 user32', found)
        self.assertNotIn('F64 user32 user32', found)


class ParameterNames(unittest.TestCase):
    def test_create_file_is_called_by_the_public_names_and_has_defaults(self):
        written = windows_parameters.lines(windows_parameters.load()).splitlines()
        self.assertIn('CreateFileW dwCreationDisposition creation OPEN_EXISTING', written)
        self.assertIn('CreateFileW dwFlagsAndAttributes flags_and_attributes 0', written)
        self.assertIn('CreateFileW dwShareMode share_mode -', written)
        self.assertIn('CreateFileA dwFlagsAndAttributes - 0', written)

    def test_every_entry_cites_public_code(self):
        for entry in windows_parameters.load():
            self.assertTrue(entry['sources'], entry)

    def reject(self, entries):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / 'table.json'
            path.write_text(json.dumps(entries))
            with self.assertRaises(ValueError):
                windows_parameters.load(path)

    def test_an_entry_without_a_citation_is_rejected(self):
        self.reject([{'function': 'F', 'parameter': 'p', 'name': 'q'}])
        self.reject([{'function': 'F', 'parameter': 'p', 'name': 'q', 'sources': ['somewhere']}])

    def test_an_entry_that_changes_nothing_is_rejected(self):
        self.reject([{'function': 'F', 'parameter': 'p', 'sources': ['a/b, c.jai:1']}])

    def test_a_parameter_listed_twice_is_rejected(self):
        entry = {'function': 'F', 'parameter': 'p', 'name': 'q', 'sources': ['a/b, c.jai:1']}
        self.reject([entry, entry])


if __name__ == '__main__':
    unittest.main()
