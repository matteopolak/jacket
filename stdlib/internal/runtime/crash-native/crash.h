// The functions of the POSIX crash runtime (runtime.c), which the crash handler calls through the bindings generated from
// this header.
#ifndef JAI_PORTABLE_CRASH_H
#define JAI_PORTABLE_CRASH_H

#define PORTABLE_CRASH_API __attribute__((visibility("default")))

// Installs the alternate signal stack. 0 on success, else an `errno` value.
PORTABLE_CRASH_API int portable_crash_init(void);
PORTABLE_CRASH_API int portable_crash_attach_thread(void);
// Writes the report of a caught signal; `info` and `secret` are the handler's `siginfo_t` and `ucontext_t`.
PORTABLE_CRASH_API void portable_crash_handle(int sig, void *info, void *secret);
#endif
