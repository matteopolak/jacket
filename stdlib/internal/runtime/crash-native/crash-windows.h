// The functions of the Windows crash provider (runtime-windows.c), which the runtime calls through the bindings generated
// from this header. A `HANDLE` is a `void *` here, so that the header needs no SDK header.
#ifndef JAI_PLATFORM_IO_WINDOWS_CRASH_H
#define JAI_PLATFORM_IO_WINDOWS_CRASH_H

#define PLATFORM_CRASH_API __declspec(dllexport)

// Prints the stack of the thread context `source` to standard error, leaving out `skips` frames.
PLATFORM_CRASH_API void platform_io_windows_crash_backtrace(const void *source, int skips, void *process);
// The exception filter's work; `exception` is its `EXCEPTION_POINTERS`, and `snapshot` receives the context.
PLATFORM_CRASH_API long platform_io_windows_crash_handle(void *exception, void *snapshot, void *process);
PLATFORM_CRASH_API void platform_io_windows_crash_attach_thread(void);
// 0 on success, else a Win32 error code.
PLATFORM_CRASH_API unsigned long platform_io_windows_crash_prepare(void *process);
// `handler` is an `LPTOP_LEVEL_EXCEPTION_FILTER`.
PLATFORM_CRASH_API void platform_io_windows_crash_install(void *handler);
PLATFORM_CRASH_API unsigned long platform_io_windows_crash_finish(void);
#endif
