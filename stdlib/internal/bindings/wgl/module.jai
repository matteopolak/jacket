// Native WGL setup owns a temporary window/DC/context, never the caller's window.
create :: (window: Windows_Api.HWND, share: Windows_Api.HGLRC, major: s32, minor: s32,
           compatibility: bool, debug: bool, wanted_samples: s32) -> Windows_Api.HGLRC, Windows_Api.HDC, s32 {
    if !window || major < 0 || minor < 0 || wanted_samples < 0 return null, null, 0;
    if major == 0 && minor != 0 return null, null, 0;

    // Keep the bootstrap on the target display for driver-specific entry points.
    bounds: Windows_Api.RECT;
    if Windows_Api.GetWindowRect(window, *bounds) == 0 return null, null, 0;

    class_name: [7] u16 = .[83, 84, 65, 84, 73, 67, 0];
    bootstrap := Windows_Api.CreateWindowExW(0, class_name.data, null, 0, bounds.left, bounds.top,
                                  1, 1, null, null, null, null);

    if !bootstrap return null, null, 0;

    defer if Windows_Api.DestroyWindow(bootstrap) == 0 c_abort();

    temporary_dc := Windows_Api.GetDC(bootstrap);
    if !temporary_dc return null, null, 0;

    defer if Windows_Api.ReleaseDC(bootstrap, temporary_dc) == 0 c_abort();

    descriptor := pixel_descriptor();
    basic_format := Windows_Api.ChoosePixelFormat(temporary_dc, *descriptor);

    if basic_format == 0 || Windows_Api.SetPixelFormat(temporary_dc, basic_format, *descriptor) == 0 return null, null, 0;

    temporary := Windows_Api.wglCreateContext(temporary_dc);
    if !temporary return null, null, 0;

    defer if Windows_Api.wglDeleteContext(temporary) == 0 c_abort();

    previous_context := Windows_Api.wglGetCurrentContext();
    previous_dc := Windows_Api.wglGetCurrentDC();

    if Windows_Api.wglMakeCurrent(temporary_dc, temporary) == 0 return null, null, 0;

    defer if Windows_Api.wglMakeCurrent(previous_dc, previous_context) == 0 c_abort();

    extensions_arb := cast(Extensions_ARB) resolve("wglGetExtensionsStringARB");
    extensions_ext := cast(Extensions_EXT) resolve("wglGetExtensionsStringEXT");
    extensions: *u8;

    if extensions_arb extensions = extensions_arb(temporary_dc);
    if !extensions && extensions_ext extensions = extensions_ext();

    choose: Choose;
    query: Query;
    construct: Construct;

    if has_extension(extensions, "WGL_ARB_pixel_format") {
        choose = cast(Choose) resolve("wglChoosePixelFormatARB");
        query = cast(Query) resolve("wglGetPixelFormatAttribivARB");
        if !choose || !query return null, null, 0;
    }

    if has_extension(extensions, "WGL_ARB_create_context") {
        construct = cast(Construct) resolve("wglCreateContextAttribsARB");
        if !construct return null, null, 0;
    }

    profile := major > 3 || (major == 3 && minor >= 2);
    if profile && !has_extension(extensions, "WGL_ARB_create_context_profile") return null, null, 0;
    if !construct && (major != 0 || debug || compatibility) return null, null, 0;

    dc := Windows_Api.GetDC(window);
    if !dc return null, null, 0;

    retained := false;

    defer if !retained && Windows_Api.ReleaseDC(window, dc) == 0 c_abort();

    multisample := has_extension(extensions, "WGL_ARB_multisample");
    native: Native = .{ choose = choose, query = query };
    selection := Wgl_Format.select_format(native_driver(*native), dc, multisample, wanted_samples);

    if !selection.ok return null, null, 0;

    actual_samples := selection.samples;

    result: Windows_Api.HGLRC;

    if construct {
        attributes: [9] s32 = .[0x2091, 1, 0x2092, minor, 0x2094, 0, 0, 0, 0];
        if major != 0 attributes[1] = major;
        if debug attributes[5] = 1;

        if profile {
            attributes[6] = 0x9126;
            attributes[7] = cast(s32) ifx compatibility then 2 else 1;
        }

        result = construct(dc, share, attributes.data);
    } else {
        result = Windows_Api.wglCreateContext(dc);
        if result && share && Windows_Api.wglShareLists(share, result) == 0 {
            if Windows_Api.wglDeleteContext(result) == 0 c_abort();
            return null, null, 0;
        }
    }

    if !result return null, null, 0;

    retained = true;

    return result, dc, actual_samples;
}

#scope_file
Windows_Api :: #import "internal/bindings/windows-api/user";
Wgl_Format :: #import "internal/bindings/wgl-format";

libc :: #library,system "c"; @native(external)

#import "internal/libc";

strlen :: (text: *u8) -> u64 #foreign libc;
Choose :: #type (dc: Windows_Api.HDC, integers: *s32, floats: *float, limit: u32, formats: *s32, count: *u32) -> s32 #c_call;
Query :: #type (dc: Windows_Api.HDC, format: s32, layer: s32, count: u32, attributes: *s32, values: *s32) -> s32 #c_call;
Construct :: #type (dc: Windows_Api.HDC, share: Windows_Api.HGLRC, attributes: *s32) -> Windows_Api.HGLRC #c_call;
Extensions_ARB :: #type (dc: Windows_Api.HDC) -> *u8 #c_call;
Extensions_EXT :: #type () -> *u8 #c_call;

// The driver calls reached through the process's real WGL entry points, plus the two extension
// procedures resolved once the bootstrap context is current.
Native :: struct {
    choose: Choose;
    query: Query;
}

native_driver :: (native: *Native) -> Wgl_Format.Driver {
    driver: Wgl_Format.Driver = .{
        data = native,
        get_format = native_get_format,
        describe = native_describe,
        choose_legacy = native_choose_legacy,
        set_format = native_set_format,
    };

    if native.choose driver.choose = native_choose;
    if native.query driver.query = native_query;

    return driver;
}

native_get_format :: (data: *void, dc: *void) -> s32 {
    return Windows_Api.GetPixelFormat(dc);
}

native_describe :: (data: *void, dc: *void, format: s32) -> Wgl_Format.Descriptor, bool {
    descriptor: Windows_Api.PIXELFORMATDESCRIPTOR;
    if Windows_Api.DescribePixelFormat(dc, format, cast(u32) size_of(Windows_Api.PIXELFORMATDESCRIPTOR), *descriptor) == 0 return .{}, false;

    return .{ flags = cast(u32) descriptor.dwFlags, pixel_type = descriptor.iPixelType }, true;
}

native_choose_legacy :: (data: *void, dc: *void) -> s32 {
    descriptor := pixel_descriptor();
    return Windows_Api.ChoosePixelFormat(dc, *descriptor);
}

native_set_format :: (data: *void, dc: *void, format: s32) -> bool {
    descriptor: Windows_Api.PIXELFORMATDESCRIPTOR;
    if Windows_Api.DescribePixelFormat(dc, format, cast(u32) size_of(Windows_Api.PIXELFORMATDESCRIPTOR), *descriptor) == 0 return false;

    return Windows_Api.SetPixelFormat(dc, format, *descriptor) != 0;
}

native_choose :: (data: *void, dc: *void, attributes: *s32) -> s32 {
    native := cast(*Native) data;
    format: s32;
    count: u32;

    if native.choose(dc, attributes, null, 1, *format, *count) == 0 return 0;
    if count == 0 return 0;

    return format;
}

native_query :: (data: *void, dc: *void, format: s32, count: u32, names: *s32, values: *s32) -> bool {
    native := cast(*Native) data;
    return native.query(dc, format, 0, count, names, values) != 0;
}

resolve :: (name: *u8) -> *void {
    address := cast(*void) Windows_Api.wglGetProcAddress(name);
    value := cast(u64) address;
    if value <= 3 || value == 0xffff_ffff_ffff_ffff return null;
    return address;
}

pixel_descriptor :: () -> Windows_Api.PIXELFORMATDESCRIPTOR {
    result: Windows_Api.PIXELFORMATDESCRIPTOR;
    result.nSize = cast(u16) size_of(Windows_Api.PIXELFORMATDESCRIPTOR);
    result.nVersion = 1;
    result.dwFlags = Windows_Api.PFD_DRAW_TO_WINDOW | Windows_Api.PFD_SUPPORT_OPENGL | Windows_Api.PFD_DOUBLEBUFFER;
    result.iPixelType = Windows_Api.PFD_TYPE_RGBA;
    result.cColorBits = 24;
    result.cAlphaBits = 8;
    result.cDepthBits = 24;

    return result;
}

has_extension :: (pointer: *u8, wanted: string) -> bool {
    if !pointer return false;

    text: string = .{ data = pointer, count = cast(s64) strlen(pointer) };
    begin: s64;

    for i: 0..text.count {
        if i == text.count || text[i] == #char " " {
            token: string = .{ data = text.data + begin, count = i - begin };
            if token == wanted return true;
            begin = i + 1;
        }
    }

    return false;
}
