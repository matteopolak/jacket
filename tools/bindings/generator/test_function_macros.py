import unittest

import function_macros

XLIB = """#define Bool int
#define Status int
"""


class TypeAliases(unittest.TestCase):
    def test_alias(self):
        self.assertIn('Bool :: s32;', function_macros.alias(XLIB, 'Bool'))

    def test_missing_alias_is_an_error(self):
        with self.assertRaises(ValueError):
            function_macros.alias(XLIB, 'NoSuchType')

    def test_declarations_read_the_aliases_from_their_pin(self):
        read = []
        text = function_macros.declarations('X11', lambda pin, header: read.append((pin, header)) or XLIB)
        self.assertIn('Status :: s32;', text)
        self.assertEqual({pin for pin, _ in read}, {'x11'})


if __name__ == '__main__':
    unittest.main()
