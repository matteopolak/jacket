// Bindings to stb_image_write, an encoder that writes images to files or through a callback.
//
// `stbi_write_png`, `stbi_write_jpg`, `stbi_write_bmp`, `stbi_write_tga` and `stbi_write_hdr` write a file.
//
// `Extensions/Image` encodes PNG, QOI, BMP and PPM in plain Jai into a buffer you own (`encode_png`,
// `encode_qoi`, `encode_bmp`, `encode_ppm`), on every target including wasm. It has no JPEG, TGA or HDR
// encoder.

#load "declarations.jai";
