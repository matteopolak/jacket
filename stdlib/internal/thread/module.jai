#module_parameters(
    // Includes `Thread_Group`.
    // Sources: [@jblow-stream-2023-10-22-delivering-value-people, 0:25:35], [@gufnz/jaimodules-jai_parser, service/module.jai:54], [@maojiaxing/juice, tests/declaration_paths_tests.jai:4]
    LOAD_THREAD_GROUP := true
)(
    // The cache line size in bytes, which pads the records of workers.
    // Sources: [@jblow-stream-2023-10-22-delivering-value-people, 0:25:35], [@jblow-stream-2021-07-02-making-thing, 2:48:37], [@jblow-stream-2021-05-15-bugsnax-from-mailbag, 1:04:21]
    CACHE_LINE_SIZE: s32 = 64,
    // Reserved for a race detector; it must stay `false`.
    // Sources: [@jblow-stream-2023-10-22-delivering-value-people, 0:25:35]
    DO_RACE_DETECTOR := false
);

#assert !DO_RACE_DETECTOR;

#load "types.jai";
#if OS == .WINDOWS #load "native-windows.jai";
else #load "synchronization.jai";
#load "lifecycle.jai";
#if LOAD_THREAD_GROUP #load "group.jai";
#scope_module
#import "Basic";

#if OS == .WINDOWS {
    Windows_Api :: #import "internal/bindings/windows-api/kernel";
    Windows_Api_Errors :: #import "internal/bindings/windows-api/errors";
} else {
    Posix_Api_Errno :: #import "internal/bindings/posix/errno";
    Posix_Api_Threads :: #import "internal/bindings/posix/threads";
    Posix_Api_Time :: #import "internal/bindings/posix/time";
    Posix_Api_Types :: #import "internal/bindings/posix/types";
}

#if OS == .MACOS || OS == .IOS M :: #import "internal/thread/native-macos";

Crash :: #import "internal/runtime/crash-report";
Naming :: #import "internal/thread-naming";
#if OS == .WINDOWS Windows_Stack :: #import "internal/runtime/windows-stack-guarantee";

// The stack each thread gets, in bytes, on every host.
WORKER_STACK_BYTES :: 8 * 1024 * 1024;

THREAD_DEBUG :: #exists(DEBUG) && DEBUG;
#assert !THREAD_DEBUG;
