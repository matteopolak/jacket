// Bindings to stb_image_resize, which scales images.
//
// `stbir_resize_uint8` scales 8-bit pixels and `stbir_resize_float` scales float pixels.
//
// `Extensions/Image` has `resize` for its `Image` type, in plain Jai on every target including wasm, with
// `NEAREST`, `BILINEAR` and `BOX` filters. Call `premultiply_alpha` first when transparent colors must not bleed.

using Bindings :: #import "Extensions/Bindings/Stb_Image_Resize";
