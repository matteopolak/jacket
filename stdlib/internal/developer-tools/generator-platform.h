// The functions of Bindings_Generator's helper library (generator-platform-native.c), which `generator-platform.jai`
// calls through the bindings generated from this header.
#ifndef JAI_GENERATOR_PLATFORM_H
#define JAI_GENERATOR_PLATFORM_H
#include <stdint.h>

// A Windows DLL exports only what is marked; elsewhere every non-static function is visible.
#ifdef _WIN32
#define GP_EXPORT __declspec(dllexport)
#else
#define GP_EXPORT
#endif

// Writes `size` bytes to a new temporary file and its path to `path`. Nonzero on success.
GP_EXPORT int gp_write_temp(const void *data, uint64_t size, char *path, uint64_t capacity);
GP_EXPORT void *gp_library_open(const char *path);
GP_EXPORT int gp_library_symbol(void *handle, const char *name);
GP_EXPORT void gp_library_close(void *handle);
GP_EXPORT const char *gp_environment(const char *name);
// The path of the machine's libclang, which this loads when no `clang_*` function has been called; it stops the
// program with the install command when there is none.
GP_EXPORT const char *gp_libclang_path(void);
#endif
