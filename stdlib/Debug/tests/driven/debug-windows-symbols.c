/* The Debug helper names frames of the program and of a DLL in another folder, loaded after the first lookup. Built with
 * runtime-windows.c and run from a third folder by tools/stdlib/check_platform_io.py, with the DLL's path as argument. */
#include <stdio.h>
#include <windows.h>
#include "debug.h"

typedef void (*call_back_function)(void (*callback)(void));

static void report(void) {
    void *trace[32];
    int64_t count = developer_debug_backtrace(trace, 32, 0);
    developer_debug_string *names = developer_debug_symbols(trace, count);
    if (names == NULL) return;
    for (int64_t i = 0; i < count; ++i) printf("%.*s\n", (int)names[i].count, (const char *)names[i].data);
    developer_debug_free_symbols(names);
}

int main(int argc, char **argv) {
    if (argc != 2 || !developer_debug_initialize()) return 1;
    report();
    HMODULE library = LoadLibraryA(argv[1]);
    if (library == NULL) return 2;
    call_back_function call_back = (call_back_function)(void *)GetProcAddress(library, "platform_io_call_back");
    if (call_back == NULL) return 3;
    call_back(report);
    return 0;
}
