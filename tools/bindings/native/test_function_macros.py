import unittest

import function_macros

FREETYPE = """#define FT_HAS_KERNING( face ) \\
          ( !!( (face)->face_flags & FT_FACE_FLAG_KERNING ) )
"""

SDL = """/* the mask */
#define SDL_BUTTON(X)       (1 << ((X)-1))
#define SDL_VERSION(x)                          \\
{                                               \\
    (x)->major = SDL_MAJOR_VERSION;             \\
    (x)->minor = SDL_MINOR_VERSION;             \\
}
#define SDL_LoadBMP(file)   SDL_LoadBMP_RW(SDL_RWFromFile(file, "rb"), 1)
"""

XLIB = """#define Bool int
#define DefaultScreen(dpy) 	(((_XPrivDisplay)(dpy))->default_screen)
#define ScreenOfDisplay(dpy, scr)(&((_XPrivDisplay)(dpy))->screens[scr])
#define DefaultRootWindow(dpy) 	(ScreenOfDisplay(dpy,DefaultScreen(dpy))->root)
#define XDestroyImage(ximage) \\
	((*((ximage)->f.destroy_image))((ximage)))
"""


class FunctionMacros(unittest.TestCase):
    def test_double_negation_is_a_comparison(self):
        text = function_macros.procedure(FREETYPE, 'FT_HAS_KERNING', [('face', 'FT_Face')], 'bool')
        self.assertIn('FT_HAS_KERNING :: inline (face: FT_Face) -> bool {', text)
        self.assertIn('return (face.face_flags & FT_FACE_FLAG_KERNING) != 0;', text)

    def test_integer_result_is_cast(self):
        text = function_macros.procedure(SDL, 'SDL_BUTTON', [('x', 's32')], 'u32')
        self.assertIn('return cast(u32) (1 << (x - 1));', text)

    def test_statement_list(self):
        text = function_macros.procedure(SDL, 'SDL_VERSION', [('x', '*SDL_version')], None)
        self.assertIn('SDL_VERSION :: inline (x: *SDL_version) {', text)
        self.assertIn('    x.major = SDL_MAJOR_VERSION;\n    x.minor = SDL_MINOR_VERSION;\n', text)

    def test_call_with_string(self):
        text = function_macros.procedure(SDL, 'SDL_LoadBMP', [('file', '*u8')], '*SDL_Surface')
        self.assertIn('return SDL_LoadBMP_RW(SDL_RWFromFile(file, "rb"), 1);', text)

    def test_cast_and_address_of(self):
        text = function_macros.procedure(XLIB, 'ScreenOfDisplay', [('dpy', '*Display'), ('scr', 's32')], '*Screen')
        self.assertIn('return *(cast(_XPrivDisplay) dpy).screens[scr];', text)
        text = function_macros.procedure(XLIB, 'DefaultScreen', [('dpy', '*Display')], 's32')
        self.assertIn('return (cast(_XPrivDisplay) dpy).default_screen;', text)

    def test_nested_macros_are_calls(self):
        text = function_macros.procedure(XLIB, 'DefaultRootWindow', [('dpy', '*Display')], 'Window')
        self.assertIn('return ScreenOfDisplay(dpy, DefaultScreen(dpy)).root;', text)

    def test_call_through_a_function_pointer(self):
        text = function_macros.procedure(XLIB, 'XDestroyImage', [('ximage', '*XImage')], 's32')
        self.assertIn('return ximage.f.destroy_image(ximage);', text)

    def test_alias(self):
        self.assertIn('Bool :: s32;', function_macros.alias(XLIB, 'Bool'))

    def test_wrong_parameter_count_is_an_error(self):
        with self.assertRaises(ValueError):
            function_macros.procedure(XLIB, 'ScreenOfDisplay', [('dpy', '*Display')], '*Screen')

    def test_missing_macro_is_an_error(self):
        with self.assertRaises(ValueError):
            function_macros.procedure(XLIB, 'NoSuchMacro', [], 's32')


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
