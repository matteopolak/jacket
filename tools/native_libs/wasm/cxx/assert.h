/* `assert` stops the program as abort does: a wasm build has no stream to report to. */
#ifndef JAI_WASM_ASSERT_H
#define JAI_WASM_ASSERT_H
#ifdef NDEBUG
#define assert(e) ((void) 0)
#else
#define assert(e) ((e) ? (void) 0 : __builtin_trap())
#endif
#endif
