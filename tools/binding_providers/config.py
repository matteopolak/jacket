"""Native library spelling and private dependency scope for public facades.

These are packaging choices. Public ABI declarations come from the specs.
"""
from native_libs.provided_libs import EXTERNAL

IMPORTS = {
    'd3d11': ['Windows', 'dxgi', 'd3d_common', 'd3d11_shader', 'd3d_compiler'], 'd3d12': ['Windows', 'dxgi', 'd3d_common', 'd3d12_shader', 'd3d_compiler'],
    'd3d_common': ['Windows'], 'd3d11_shader': ['Windows', 'd3d_common'], 'd3d12_shader': ['Windows', 'd3d_common'], 'd3d_compiler': ['Windows', 'd3d_common', 'd3d11_shader', 'd3d12_shader'], 'dxc_compiler': ['Windows'],
    'dxgi': ['Windows'], 'Linux': ['POSIX'], 'Metal': ['Objective_C'],
    'Objective_C': [], 'macOS': ['POSIX', 'Objective_C'], 'nvidia_aftermath': ['Windows', 'd3d11', 'd3d12', 'Vulkan'],
    'X11': ['POSIX'], 'Android': ['POSIX'],
    'Android/AAudio': ['POSIX'], 'Android/EGL': ['Android'],
    'Vulkan': [],
}

# These facade entry points need independently authored native storage adapters.
# This is an explicit reviewed safety exception to direct foreign forwarding;
# signatures are still matched in full, including argument names and defaults.
NATIVE_ABI_ADAPTERS = {
    ('macOS', 'FSEventStreamCreate'): 'FSEventStreamCreate',
    ('SDL', 'SDL_LoadBMP_RW'): 'SDL_LoadBMP_RW',
}
# Public modules that only re-export a private copy the library's own code imports, so a project's
# replacement module never reaches the library internals (docs/maintainers/compiler/project.md).
REEXPORTED = {'Curl': 'curl-api', 'Objective_C': 'objc-api', 'POSIX': 'posix', 'Windows': 'windows-api'}
NATIVE_SHAPE_DELEGATES = {'POSIX':'android-posix-shapes.json'}
# Explicit private C SDK build profile, not reviewed public Jai option defaults.
RPMALLOC_SDK_BUILD_OPTIONS = {
    'RPMALLOC_FIRST_CLASS_HEAPS': 1, 'RPMALLOC_CONFIGURABLE': 1,
    'ENABLE_STATISTICS': 1, 'ENABLE_ASSERTS': 1,
    'ENABLE_VALIDATE_ARGS': 1, 'ENABLE_OVERRIDE': 0,
}
RPMALLOC_PUBLIC_CONSTRAINTS = (
    ('HEAP_ARRAY_SIZE > 0', 'HEAP_ARRAY_SIZE must be positive'),
    ('DEFAULT_SPAN_MAP_COUNT > 0', 'DEFAULT_SPAN_MAP_COUNT must be positive'),
    ('GLOBAL_CACHE_MULTIPLIER > 0', 'GLOBAL_CACHE_MULTIPLIER must be positive'),
    ('!ENABLE_GLOBAL_CACHE || ENABLE_THREAD_CACHE', 'ENABLE_GLOBAL_CACHE requires ENABLE_THREAD_CACHE'),
    ('!ENABLE_UNLIMITED_CACHE || ENABLE_GLOBAL_CACHE', 'ENABLE_UNLIMITED_CACHE requires ENABLE_GLOBAL_CACHE'),
    ('!DISABLE_UNMAP || (ENABLE_GLOBAL_CACHE && ENABLE_UNLIMITED_CACHE)', 'DISABLE_UNMAP requires global and unlimited caches'),
    ('!ENABLE_ADAPTIVE_THREAD_CACHE || ENABLE_THREAD_CACHE', 'ENABLE_ADAPTIVE_THREAD_CACHE requires ENABLE_THREAD_CACHE'),
)
LIBRARIES = {
    # Official Windows SDK DLL import library, not the CRT startup/static archive.
    'Crt': 'ucrt',
    'gdi': 'gdi32', 'gl': 'opengl32',
    'glx': 'GLX', 'libX11': 'X11',
    'xxh_vendor': 'xxhash070', 'lib_stb_vorbis': 'stb_vorbis',
    'liblz4': 'lz4', 'meshopt_lib': 'meshoptimizer', 'libcurl': 'curl',
    'libfreetype': 'freetype', 'freetype': 'freetype', 'libvulkan': 'vulkan',
    'libnvtt': 'nvtt', 'libSystem': 'System', 'libobjc': 'objc',
    'libc': 'c', 'libm': 'm', 'libdl': 'dl', 'libpthread': 'pthread',
    'liblog': 'log', 'libandroid': 'android', 'libaaudio': 'aaudio',
    'libEGL': 'EGL', 'libegl': 'EGL', 'lib_glue':'android_native_app_glue',
    'libmediandk': 'mediandk', 'libcamera2ndk': 'camera2ndk',
}
PARAMETERS = {
    'd3d11': '''#module_parameters()(
    // Accepted so a program written for another binding of this API imports unchanged. The debug-layer interfaces
    // are always present.
    INCLUDE_DEBUG_BINDINGS := false
);''',
    'd3d12': '''#module_parameters()(
    // Accepted so a program written for another binding of this API imports unchanged. The debug-layer interfaces
    // are always present.
    INCLUDE_DEBUG_BINDINGS := false
);''',
    'dxc_compiler': '''#module_parameters(
    // Nintendo platform support; no declaration depends on it yet.
    NINTENDO_SUPPORT := false
)();''',
    'GL': '''#module_parameters(
    // Logs GL errors.
    DUMP_GL_ERRORS := false,
    // Loads every extension procedure.
    ENABLE_ALL_EXTENSIONS := false,
    // The sample count of new contexts.
    DEFAULT_MSAA: s32 = 4
)();''',
}
CXX_RUNTIME = f'''#if OS == .MACOS {{ link_cpp :: #library,system,link_always "c++"; {EXTERNAL} }}
else #if OS == .LINUX {{ link_stdcxx :: #library,system,link_always "stdc++"; {EXTERNAL} }}'''

PRIVATE = {
    'd3d12': 'Binding_Math :: #import "internal/bindings/graphics-math";',
    'nvtt': '#if OS == .WINDOWS { #import "Windows"; }\n'+CXX_RUNTIME,
    'd3d11': '__MIDL___MIDL_itf_d3d11_0000_0034_0001 :: struct { __bitfield: u32; }',
    'X11': 'wchar_t :: s32;',
    'SDL': '#if OS == .LINUX { #import "X11"; }',
    'ImGui': '#import "Math";\n'+CXX_RUNTIME,
    'macOS': '''Boolean :: u8;
UTF32Char :: u32;
UTF16Char :: u16;
StringPtr :: *u8;
ConstStringPtr :: *u8;
ConstStr255Param :: *u8;
LangCode :: s16;
RegionCode :: s16;
ScriptCode :: s16;
Block :: *Objective_C_Block_Basic;''',
    'Vulkan': 'Binding_Arrays :: #import "internal/bindings/arrays";\n#import "internal/libc";\nbinding_abort :: c_abort;\n#if OS == .WINDOWS { #import "Windows"; }',
    'meshoptimizer': CXX_RUNTIME,
    'xxHash': '''binding_XXH_versionNumber :: () -> u32 #foreign xxh_vendor "XXH_versionNumber";
binding_XXH32 :: (input: *void, len: u64, seed: u32) -> u32 #foreign xxh_vendor "XXH32";
binding_XXH64 :: (input: *void, len: u64, seed: u64) -> u64 #foreign xxh_vendor "XXH64";
binding_XXH32_reset :: (state: *XXH32_state_t, seed: u32) -> s32 #foreign xxh_vendor "XXH32_reset";
binding_XXH64_reset :: (state: *XXH64_state_t, seed: u64) -> s32 #foreign xxh_vendor "XXH64_reset";
binding_XXH32_update :: (state: *XXH32_state_t, input: *void, len: u64) -> s32 #foreign xxh_vendor "XXH32_update";
binding_XXH64_update :: (state: *XXH64_state_t, input: *void, len: u64) -> s32 #foreign xxh_vendor "XXH64_update";
binding_XXH32_digest :: (state: *XXH32_state_t) -> u32 #foreign xxh_vendor "XXH32_digest";
binding_XXH64_digest :: (state: *XXH64_state_t) -> u64 #foreign xxh_vendor "XXH64_digest";
#import "internal/libc";
binding_abort :: c_abort;''',
    'stb_image': 'FILE :: struct {};',
    'stb_vorbis': 'FILE :: struct {};',
    'Curl': '''FILE :: struct {};
time_t :: s64;
socklen_t :: u32;
SOCKET :: u64;
fd_set :: struct {
    #if OS == .WINDOWS { fd_count: u32; fd_array: [64]u64; }
    else #if OS == .MACOS || OS == .IOS { fds_bits: [32]s32; }
    else { fds_bits: [16]s64; }
}
sockaddr :: struct {
    #if OS == .MACOS || OS == .IOS { sa_len: u8; sa_family: u8; }
    else { sa_family: u16; }
    sa_data: [14]u8;
}''',
    'dxc_compiler': 'IMalloc :: struct {};\nIStream :: struct {};\nBSTR :: *u16;',
    'freetype': 'ptrdiff_t :: s64;',
    'Objective_C': '''ptrdiff_t :: s64;
Native_Memory :: #import "internal/bindings/native";
Binding_Objc :: #import "internal/objc-runtime";
binding_objc_class :: Binding_Objc.objc_getClass;
binding_objc_selector :: Binding_Objc.sel_registerName;
binding_objc_send :: () #foreign libobjc "objc_msgSend";
#import "internal/libc";
binding_abort :: c_abort;
binding_strlen :: (text: *u8) -> u64 #foreign libc "strlen";
#if CPU == .X64 { binding_objc_send_stret :: () #foreign libobjc "objc_msgSend_stret"; }
foundation_link :: #library,system,link_always "Foundation"; '''+EXTERNAL+'''
quartzcore_link :: #library,system,link_always "QuartzCore"; '''+EXTERNAL,
    'Metal': '''Binding_Objc :: #import "internal/objc-runtime";
binding_objc_class :: Binding_Objc.objc_getClass;
binding_objc_selector :: Binding_Objc.sel_registerName;
binding_objc_send :: () #foreign libobjc "objc_msgSend";
#if CPU == .X64 { binding_objc_send_stret :: () #foreign libobjc "objc_msgSend_stret"; }
metal_link :: #library,system,link_always "Metal"; '''+EXTERNAL+'''
uint64_t :: u64;
uint32_t :: u32;
int32_t :: s32;
int64_t :: s64;
uint16_t :: u16;
uint8_t :: u8;
CGColorSpace :: struct {};
CGColorSpaceRef :: *CGColorSpace;
CFTimeInterval :: float64;
__IOSurface :: struct {};
IOSurfaceRef :: *__IOSurface;
#import "internal/libc";
binding_abort :: c_abort;''',
    'GL': '''#if OS == .WINDOWS { #import "Windows"; }
#if OS == .LINUX { #import "X11"; }
#if OS == .MACOS { #import "Objective_C"; #import "macOS"; }
''',
    'POSIX': '''U128 :: [2]u64;
#if OS == .MACOS || OS == .IOS {
    binding_errno_address :: () -> *s32 #foreign libc "__error";
} else #if OS == .ANDROID {
    binding_errno_address :: () -> *s32 #foreign libc "__errno";
} else {
    binding_errno_address :: () -> *s32 #foreign libc "__errno_location";
}''',
}
TARGETS = {
    'GL': 'OS == .WINDOWS || OS == .LINUX || OS == .MACOS',
    'SDL': 'OS == .WINDOWS || OS == .LINUX || OS == .MACOS',
    'Windows': 'OS == .WINDOWS', 'd3d11': 'OS == .WINDOWS',
    'd3d12': 'OS == .WINDOWS', 'd3d_common': 'OS == .WINDOWS', 'd3d11_shader': 'OS == .WINDOWS', 'd3d12_shader': 'OS == .WINDOWS', 'd3d_compiler': 'OS == .WINDOWS',
    'dxc_compiler': 'OS == .WINDOWS', 'dxgi': 'OS == .WINDOWS',
    'Linux': 'OS == .LINUX', 'X11': 'OS == .LINUX',
    'POSIX': 'OS == .LINUX || OS == .MACOS || OS == .ANDROID || OS == .IOS',
    'Vulkan': 'OS == .WINDOWS || OS == .LINUX || OS == .MACOS',
    'macOS': 'OS == .MACOS', 'Metal': 'OS == .MACOS || OS == .IOS',
    'Objective_C': 'OS == .MACOS || OS == .IOS',
    'Objective_C/AppKit': 'OS == .MACOS',
    'Android': 'OS == .ANDROID', 'Android/AAudio': 'OS == .ANDROID',
    'Android/EGL': 'OS == .ANDROID', 'nvidia_aftermath': 'OS == .WINDOWS || OS == .LINUX',
    'nvtt': 'OS == .WINDOWS || OS == .LINUX || OS == .MACOS',
}
