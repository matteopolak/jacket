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


METAL = """MTL_INLINE MTLOrigin MTLOriginMake(NSUInteger x, NSUInteger y, NSUInteger z)
{
    MTLOrigin origin = {x, y, z};
    return origin;
}

MTL_INLINE MTLClearColor MTLClearColorMake(double red, double green) API_AVAILABLE(macos(10.11))
{
    MTLClearColor result;
    result.red = red; result.green = green;
    return result;
}
"""


class StaticInline(unittest.TestCase):
    def test_initializer_list(self):
        text = function_macros.static_inline(METAL, 'MTL_INLINE')[0]
        self.assertIn('MTLOriginMake :: inline (x: NSUInteger, y: NSUInteger, z: NSUInteger) -> MTLOrigin {', text)
        self.assertIn('    origin: MTLOrigin = .{ x, y, z };\n    return origin;\n', text)

    def test_assignments_and_attributes(self):
        text = function_macros.static_inline(METAL, 'MTL_INLINE')[1]
        self.assertIn('MTLClearColorMake :: inline (red: float64, green: float64) -> MTLClearColor {', text)
        self.assertIn('    result: MTLClearColor;\n    result.red = red;\n    result.green = green;\n', text)

    def test_other_specifiers_are_not_functions_of_the_module(self):
        self.assertEqual(function_macros.static_inline(METAL, 'OTHER_INLINE'), [])

    def test_c_types(self):
        self.assertEqual(function_macros.c_type('const char *'), '*u8')
        self.assertEqual(function_macros.c_type('unsigned int'), 'u32')
        self.assertEqual(function_macros.c_type('NSUInteger'), 'NSUInteger')

    def test_compound_literal_macros_are_record_constants(self):
        text = '#define RED CLITERAL(Color){ 230, 41, 55, 255 }   // Red\n#define GOLD (Color){ 255, 203, 0, 255 }\n#define PI 3.14\n'
        self.assertEqual(function_macros.record_constants(text),
                         ['RED :: Color.{ 230, 41, 55, 255 };', 'GOLD :: Color.{ 255, 203, 0, 255 };'])


if __name__ == '__main__':
    unittest.main()
