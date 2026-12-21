// Makes Windows ICO files from pictures: `create_ico_file` from pixels, or
// `create_ico_file_from_bitmap_filename` from an image file. Each icon holds five square sizes: 256, 128, 48, 32 and 16 pixels.
// Free the returned `string` with `Basic.free`. On error the procedures log and return an empty string.
//
// Native targets decode files with stb, including native-only formats such as uncompressed TGA. Wasm uses
// `Extensions/Image.decode_image` (PNG, JPEG, QOI, BMP and PNM) and rejects images over `Image.DEFAULT_MAX_PIXELS`. Both
// accept RGB and RGBA decoded output only, reject encoded files over `0x7fffffff` bytes, and need stb in `JAIC_NATIVE_LIBS`
// to run natively.
//
// Each size is resized from the original pixels by averaging sRGB colours in linear light, weighted by alpha. Pixels
// whose alpha is zero become black, and the AND mask marks exactly those pixels, as Windows needs for fully transparent icons.

#load "encode.jai";
#load "load.jai";
