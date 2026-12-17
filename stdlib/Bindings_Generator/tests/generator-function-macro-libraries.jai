// test: only(.LINUX,.MACOS)
// The function-like macros of freetype, SDL and X11 that `tools/bindings/generator/generate.jai` binds, with the types it
// gives where the body gives none: the bodies and types match the procedures the modules have always had.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-function-macro-libraries.h", #filepath));
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    options.strip_flags = .FUNCTIONS_WITH_VALIST;
    options.bind_function_like_macros = true;

    array_add(*options.function_like_macro_parameter_types, .["_XPrivDisplay", "*Display"]);
    array_add(*options.function_like_macro_types, .{ name = "FT_HAS_KERNING", parameters = .["FT_Face"], result = "bool" });
    array_add(*options.function_like_macro_types, .{ name = "SDL_BUTTON", parameters = .["s32"], result = "u32" });
    array_add(*options.function_like_macro_types, .{ name = "SDL_VERSION", parameters = .["*SDL_version"] });
    array_add(*options.function_like_macro_types, .{ name = "ScreenOfDisplay", parameters = .["", "s32"] });
    array_add(*options.function_like_macro_types, .{ name = "XDestroyImage", parameters = .["*XImage"] });

    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    print("%\n", text);

    expected :: string.[
        "FT_HAS_KERNING :: inline (face: FT_Face) -> bool {\n    return (face.face_flags & FT_FACE_FLAG_KERNING) != 0;\n}",
        "SDL_BUTTON :: inline (X: s32) -> u32 {\n    return cast(u32) (1 << (X - 1));\n}",
        "SDL_VERSION :: inline (x: *SDL_version) {\n    x.major = SDL_MAJOR_VERSION;\n    x.minor = SDL_MINOR_VERSION;\n}",
        "SDL_LoadBMP :: inline (file: *u8) -> *SDL_Surface {\n    return SDL_LoadBMP_RW(SDL_RWFromFile(file, \"rb\"), 1);\n}",
        "DefaultScreen :: inline (dpy: *Display) -> s32 {\n    return (cast(_XPrivDisplay) dpy).default_screen;\n}",
        "ScreenOfDisplay :: inline (dpy: *Display, scr: s32) -> *Screen {\n    return *(cast(_XPrivDisplay) dpy).screens[scr];\n}",
        "DefaultRootWindow :: inline (dpy: *Display) -> Window {\n    return ScreenOfDisplay(dpy, DefaultScreen(dpy)).root;\n}",
        "DefaultScreenOfDisplay :: inline (dpy: *Display) -> *Screen {\n    return ScreenOfDisplay(dpy, DefaultScreen(dpy));\n}",
        "DefaultGC :: inline (dpy: *Display, scr: s32) -> GC {\n    return ScreenOfDisplay(dpy, scr).default_gc;\n}",
        "DefaultVisual :: inline (dpy: *Display, scr: s32) -> *Visual {\n    return ScreenOfDisplay(dpy, scr).root_visual;\n}",
        "BlackPixel :: inline (dpy: *Display, scr: s32) -> u64 {\n    return ScreenOfDisplay(dpy, scr).black_pixel;\n}",
        "WhitePixel :: inline (dpy: *Display, scr: s32) -> u64 {\n    return ScreenOfDisplay(dpy, scr).white_pixel;\n}",
        "XDestroyImage :: inline (ximage: *XImage) -> s32 {\n    return ximage.f.destroy_image(ximage);\n}",
    ];

    for expected assert(contains(text, it), "missing:\n%", it);
}

// Ours: generator output for function macro libraries
//= exit 0
