// Bindings to FreeType, a font rasterizer.
//
// Open the library with `FT_Init_FreeType`, load a font with `FT_New_Face`, choose a size with
// `FT_Set_Pixel_Sizes`, then load and draw glyphs with `FT_Load_Glyph` and `FT_Render_Glyph`.

// Windows has its own declarations: `long` is 32 bits there. Linux has one file for every CPU, read from each CPU's C library
// headers, with a block for each difference, and WebAssembly one for both memory widths, read as the wasm build of the
// library compiles them (tools/native_libs/wasm); the rest share `declarations.jai`.
#if OS == .WINDOWS {
    #load "declarations/windows.jai";
} else #if OS == .LINUX {
    #load "declarations/linux.jai";
} else #if OS == .WASM {
    #load "declarations/wasm.jai";
} else {
    #load "declarations.jai";
}
