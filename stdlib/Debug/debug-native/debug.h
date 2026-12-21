// The functions of the Debug helper library (runtime.c and runtime-windows.c), which `Debug` calls through the bindings
// generated from this header.
#ifndef JAI_DEVELOPER_DEBUG_H
#define JAI_DEVELOPER_DEBUG_H
#include <stdbool.h>
#include <stdint.h>

#ifdef _WIN32
#define DEVELOPER_DEBUG_API __declspec(dllexport)
#else
#define DEVELOPER_DEBUG_API
#endif

// A Jai `string`: the byte count and the bytes.
typedef struct developer_debug_string {
  int64_t count;
  unsigned char *data;
} developer_debug_string;

typedef void (*developer_debug_crash_callback)(developer_debug_string *trace, int64_t count, void *data);

DEVELOPER_DEBUG_API int64_t developer_debug_backtrace(void **trace, int64_t maxcount, int64_t skip);
DEVELOPER_DEBUG_API developer_debug_string *developer_debug_symbols(void *const *trace, int64_t count);
DEVELOPER_DEBUG_API void developer_debug_free_symbols(developer_debug_string *symbols);
DEVELOPER_DEBUG_API int32_t developer_debug_debugger_present(void);
DEVELOPER_DEBUG_API int32_t developer_debug_readable(const void *pointer);
DEVELOPER_DEBUG_API int32_t developer_debug_output(const unsigned char *text, int64_t count);
DEVELOPER_DEBUG_API void developer_debug_abort(int32_t code);
DEVELOPER_DEBUG_API int32_t developer_debug_breakpoint(void);
// Nonzero the first time it is asked for a place in the source, which it remembers.
DEVELOPER_DEBUG_API int32_t developer_debug_break_once(const unsigned char *filename, int64_t count, int64_t line,
                                                       int64_t character);
DEVELOPER_DEBUG_API int32_t developer_debug_enable_handlers(developer_debug_crash_callback callback, const void *data,
                                                            int64_t count);
DEVELOPER_DEBUG_API int32_t developer_debug_disable_handlers(void);
// runtime-windows.c only.
DEVELOPER_DEBUG_API int32_t developer_debug_initialize(void);
DEVELOPER_DEBUG_API int32_t developer_debug_attach(bool graphics);
DEVELOPER_DEBUG_API int32_t developer_debug_dialog(const unsigned char *text, int64_t count);
#endif
