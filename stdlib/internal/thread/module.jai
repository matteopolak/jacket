#module_parameters(
    // Includes `Thread_Group`.
    LOAD_THREAD_GROUP := true
)(
    // The cache line size in bytes, which pads the records of workers.
    CACHE_LINE_SIZE: s32 = 64,
    // Reserved for a race detector; it must stay `false`.
    DO_RACE_DETECTOR := false,
    // Gives each thread's name to the operating system.
    SET_THREAD_NAMES := true
);

#assert !DO_RACE_DETECTOR;

#load "types.jai";
#if OS == .WINDOWS #load "native-windows.jai";
else #load "synchronization.jai";
#load "lifecycle.jai";
#if LOAD_THREAD_GROUP #load "group.jai";
#scope_module
#import "Basic";
#if OS == .WINDOWS Windows_Api :: #import "internal/bindings/windows-api";
else Posix_Api :: #import "internal/bindings/posix-core";
#if OS == .MACOS M :: #import "internal/thread/native-macos";

Crash :: #import "internal/runtime/crash-report";
Naming :: #import "internal/thread-naming";
#if OS == .WINDOWS Windows_Stack :: #import "internal/runtime/windows-stack-guarantee";

// The stack each thread gets, in bytes, on every host.
WORKER_STACK_BYTES :: 8 * 1024 * 1024;

THREAD_DEBUG :: #exists(DEBUG) && DEBUG;
#assert !THREAD_DEBUG;
