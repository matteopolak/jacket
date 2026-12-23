// Bindings to stb_image, a decoder for common image formats.
//
// `stbi_load` and `stbi_load_from_memory` return the pixels and the image size; release them with
// `stbi_image_free`.
//
// `Extensions/Image` decodes PNG, JPEG, QOI, BMP, PNM, GIF and ICO in plain Jai, with no foreign code, so it runs
// on every target including wasm. It refuses an image larger than `max_pixels` before
// allocating, never reads outside the data and reports a failure as an `Image_Error`; its `decode_gif`
// reads GIFs. This module keeps the formats and loaders that `Extensions/Image` does not have, such as
// HDR and 16-bit pixels.

// The records follow the width of a pointer, so each system loads the declarations read for its CPUs: one file for every Linux
// CPU, one for WebAssembly's two memory widths, and `declarations.jai` for the rest.
// The declarations are the recipe's; `jacket dep add stb_image@<version>` changes their version.
using Declarations :: #import "Extensions/Bindings/Stb_Image";
