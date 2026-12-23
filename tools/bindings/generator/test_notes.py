import unittest

import notes

TEXT = (
    'WriteFile :: (file: HANDLE, buffer: LPCVOID = null) -> BOOL #c_call #foreign kernel32;\n'
    'WriteFileEx :: (file: HANDLE) -> BOOL #c_call #foreign kernel32;\n'
    'GetStdHandle :: (handle: STD_HANDLE) -> HANDLE #c_call #foreign kernel32 "GetStdHandle";\n'
)


class Notes(unittest.TestCase):
    def test_a_note_follows_the_foreign_declaration_of_its_function_only(self):
        written = notes.add(TEXT, {'WriteFile': '@WritesOutput(0)'}).splitlines()
        self.assertEqual(written[0], TEXT.splitlines()[0] + ' @WritesOutput(0)')
        self.assertEqual(written[1:], TEXT.splitlines()[1:])

    def test_a_declaration_with_a_symbol_name_takes_the_note_after_it(self):
        written = notes.add(TEXT, {'GetStdHandle': '@ReturnsStandardHandle'})
        self.assertIn('"GetStdHandle"; @ReturnsStandardHandle\n', written)

    def test_a_function_the_module_does_not_declare_is_an_error(self):
        with self.assertRaises(ValueError):
            notes.add(TEXT, {'WriteConsoleW': '@WritesOutput(0)'})

    def test_every_listed_note_is_one_jailint_reads(self):
        for module, table in notes.NOTES.items():
            for function, note in table.items():
                self.assertRegex(note, r'^@(WritesOutput(\(\d+\))?|ReturnsStandardHandle|Exits|FreesArgument|MaybeFreesArgument)$', f'{module}.{function}')


if __name__ == '__main__':
    unittest.main()
