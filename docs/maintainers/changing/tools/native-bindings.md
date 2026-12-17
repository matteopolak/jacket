# Changing C library bindings

Notes for changing the code behind [C library bindings](../../tools/native-bindings.md).

## Adding a module

1. Pin the source in `tools/bindings/sources.json`.
2. Add the module and its pins to `MODULES` in `tools/bindings/generator/generate.py`.
3. Add the module's headers, defines, library and any omitted names to `MODULES` in `tools/bindings/generator/generate.jai`. A header path starts with its pin's name, as in `lz4/lib/lz4.h`.
4. Run the generator and add a test that calls the library.

Macros defined on the command line (`defines`) select what the headers declare; they are not bound. A static function or variable in a header is left out, since nothing exports it, except a `static const` integer, which is a constant of the type the header declares (`VK_ACCESS_2_NONE`).
