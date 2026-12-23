import unittest

import gl_procedures

GL_H = """#ifndef GL_VERSION_1_2
#define GL_VERSION_1_2 1
GLAPI void APIENTRY glDrawRangeElements (GLenum mode);
#endif /* GL_VERSION_1_2 */
#ifndef GL_VERSION_1_3
#define GL_VERSION_1_3 1
GLAPI void GLAPIENTRY glClientActiveTexture( GLenum texture );
#endif /* GL_VERSION_1_3 */
"""

GLEXT_H = """#ifndef GL_KHR_debug
#define GL_KHR_debug 1
GLAPI void APIENTRY glPushDebugGroup (GLenum source);
#endif /* GL_KHR_debug */
#ifndef GL_NV_other
#define GL_NV_other 1
GLAPI void APIENTRY glOtherNV (GLenum x);
#endif /* GL_NV_other */
"""

WGLEXT_H = """#ifndef WGL_EXT_swap_control
#define WGL_EXT_swap_control 1
BOOL WINAPI wglSwapIntervalEXT (int interval);
#endif /* WGL_EXT_swap_control */
"""

GLXEXT_H = """#ifndef GLX_VERSION_1_3
#define GLX_VERSION_1_3 1
GLXContext glXCreateNewContext (int x);
#endif /* GLX_VERSION_1_3 */
#ifndef GLX_EXT_swap_control
#define GLX_EXT_swap_control 1
void glXSwapIntervalEXT (int interval);
#endif /* GLX_EXT_swap_control */
"""

RAW = """GLhandleARB :: u32;
// Uses [GL_KHR_debug] and [glClear].
GL_VERSION_1_2 :: 1;
GL_VERSION_1_3 :: 1;
GL_KHR_debug :: 1;
GL_TRUE :: 1;
PFNGLDRAWRANGEELEMENTSPROC :: #type (mode: GLenum) #c_call;
glClear :: (mask: GLbitfield) -> void #c_call #foreign gl_lib;
glClientActiveTexture :: (texture: GLenum) -> void #c_call #foreign gl_lib;
glDrawRangeElements :: (mode: GLenum) -> void #c_call #foreign gl_lib;
glPushDebugGroup :: (source: GLenum) -> void #c_call #foreign gl_lib;
glOtherNV :: (x: GLenum) -> void #c_call #foreign gl_lib;"""

# macOS reads another type, and names each procedure's symbol when another system reads it for macOS.
RAW_MACOS = RAW.replace('GLhandleARB :: u32;', 'GLhandleARB :: *void;').replace('gl_lib;', 'gl_lib "_symbol";')

WGL = "wglSwapIntervalEXT :: (interval: s32) -> BOOL #c_call #foreign gl_lib;"
GLX = ("glXCreateNewContext :: (x: s32) -> GLXContext #c_call #foreign gl_lib;\n"
       "glXSwapIntervalEXT :: (interval: s32) #c_call #foreign gl_lib;")


class Declarations(unittest.TestCase):
    def setUp(self):
        headers = {'gl': GL_H, 'glext': GLEXT_H, 'wglext': WGLEXT_H, 'glxext': GLXEXT_H}
        self.text = gl_procedures.declarations(RAW, RAW_MACOS, WGL, GLX, headers)
        everything, core = self.text.split('#if !ENABLE_ALL_EXTENSIONS {', 2)[:2]
        self.everything, self.core = everything, core

    def test_section_flags_become_members_not_constants(self):
        self.assertNotIn('GL_KHR_debug :: 1;', self.text)
        self.assertIn('GL_KHR_debug: bool;', self.core)
        self.assertIn('GL_VERSION_1_2: bool;', self.core)
        self.assertIn('GL_TRUE :: true;', self.text)

    def test_a_type_that_differs_on_macos_is_written_for_each(self):
        self.assertIn('#if OS == .MACOS {\n    GLhandleARB :: *void;\n} else {\n    GLhandleARB :: u32;\n}', self.text)
        self.assertNotIn('_symbol', self.text)

    def test_a_comment_names_a_section_flag_in_code_since_no_constant_is_left_to_link(self):
        self.assertIn('// Uses `GL_KHR_debug` and [glClear].', self.text)

    def test_a_procedure_with_a_type_is_loaded_and_one_without_is_linked(self):
        self.assertIn('glDrawRangeElements: (mode: GLenum) -> void #c_call;', self.core)
        self.assertIn('glClear :: (mask: GLbitfield) -> void #c_call #foreign gl_lib;', self.core)

    def test_a_procedure_of_a_header_section_is_loaded_even_when_the_header_gives_it_no_type(self):
        # Windows' opengl32 exports only OpenGL 1.1; libglvnd's gl.h still declares the 1.2 and 1.3
        # compatibility procedures as plain prototypes.
        self.assertIn('glClientActiveTexture: (texture: GLenum) -> void #c_call;', self.core)
        self.assertNotIn('glClientActiveTexture :: ', self.text)

    def test_default_struct_leaves_out_other_extensions(self):
        self.assertIn('glPushDebugGroup', self.core)
        self.assertNotIn('glOtherNV', self.core)
        self.assertNotIn('GL_NV_other', self.core)
        self.assertIn('glOtherNV', self.everything)
        self.assertIn('GL_NV_other: bool;', self.everything)

    def test_platform_extensions_sit_under_their_system(self):
        self.assertIn('#if OS == .WINDOWS {\nWGL_EXT_swap_control: bool;\nwglSwapIntervalEXT', self.core)
        self.assertIn('glXSwapIntervalEXT', self.core)
        self.assertNotIn('glXCreateNewContext', self.text)
        self.assertNotIn('GLX_VERSION_1_3', self.text)


if __name__ == '__main__':
    unittest.main()
