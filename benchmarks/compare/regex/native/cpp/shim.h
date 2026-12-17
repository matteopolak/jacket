// The C ABI every regex shim exports, one set of functions for each engine, named `shim_<engine>_<function>`:
//
//   void*   compile(int pattern, const char* text, size_t length)   NULL when the engine rejects the pattern
//   void    free(void* regex)
//   int64_t count_all(void* regex, const char* text, size_t length) non-overlapping matches, left to right
//   int     match(void* regex, const char* text, size_t length, int captures)
//                                                                   1 when the text has a match; `captures` also
//                                                                   reads the capture groups
//
// `pattern` is the index of the pattern in benches/native-common.jai, which only CTRE needs: it compiles its patterns
// with the program, so the others take the text.
#pragma once
#include <cstddef>
#include <cstdint>

#define SHIM(engine, name) shim_##engine##_##name
#define SHIM_EXPORT extern "C" __attribute__((visibility("default")))
