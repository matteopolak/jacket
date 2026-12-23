// What every program links: the context, the entry point that sets it up, the handlers that
// bounds, null and overflow checks call, and unbuffered output for code that can't import Basic.

#module_parameters(
    // Defines the program's system entry point.
    // Sources: [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 1:08:48]
    DEFINE_SYSTEM_ENTRY_POINT: bool,
    // Defines the initialization that runs before `main`.
    // Sources: [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 1:08:48]
    DEFINE_INITIALIZATION: bool,
    // Installs the crash handler that prints a backtrace.
    // Sources: [@jblow-stream-2023-10-22-delivering-value-people, 0:24:19]
    ENABLE_BACKTRACE_ON_CRASH: bool
);

// Whether the target is a Unix-like system.
// Sources: [@xthuby/jai_stb_rect_pack, module.jai:3], [@segcore/jai-lua, module.jai:4], [@blanktiger/jai-stb_truetype, module.jai:6]
OS_IS_UNIX :: OS == .MACOS || OS == .LINUX || OS == .PS5 || OS == .IOS || OS == .ANDROID;

// The fields every context has. Modules add more with `#add_context`.
// Sources: [@sogocze/jai_yyjson, wrapper.jai:806], [@tsoding/markut, jai/modules/jaison/generic.jai:64], [@kujukuju/kodajai, input_poll_tests.jai:6]
Context_Base :: struct {
    context_info: *Type_Info_Struct;
    thread_index: u32;
    allocator := default_allocator;
    logger := runtime_support_default_logger;
    logger_data: *void;
    log_source_identifier: u64;
    log_level: Log_Level;
    temporary_storage: *Temporary_Storage; // Where `talloc` and `tprint` allocate.
    stack_trace: *Stack_Trace_Node;
    assertion_failed := runtime_support_assertion_failed;
    handling_assertion_failure := false; // Set by code that is reporting a failure, so what it calls can avoid reporting again.
    default_allocator :: Allocator.{ runtime_support_default_allocator_proc, null };
}

// The state of temporary storage: a block that allocations take from in order and that
// `reset_temporary_storage` empties at once. `implementation_data` belongs to the allocator.
// Sources: [@jblow-stream-2022-02-24-compilermas, 0:08:25], [@jblow-stream-2019-09-04-4th-compily-compiler-programming, 3:56:12], [@jblow-2017-06-05-demo-temporary-storage-expandable-context, 0:02:15]
Temporary_Storage :: struct {
    data: *u8;
    size: s64;
    total_bytes_occupied: s64;
    high_water_mark: s64;
    last_set_mark_location: Source_Code_Location;
    implementation_data: [256] u8;
}

// Runs before `main`; empty.
// Sources: [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 0:13:50]
__instrumentation_first :: () {}
// Runs before `main`, after [__instrumentation_first]; empty.
// Sources: [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 0:13:18]
__instrumentation_second :: () {}

#load "faults.jai";
#load "shared.jai";
#load "checks.jai";
#if OS == .NONE #load "freestanding.jai";
else #load "hosted.jai";

// A freestanding program starts itself (`Embedded.init_runtime`): there is no `argc`/`argv`, and no
// heap to allocate a context from.
#if DEFINE_INITIALIZATION && OS != .NONE {
    // Allocates and sets up the context the program runs on, with temporary storage and the command
    // line in `__command_line_arguments`. Returns null when memory runs out. Free it with
    // [__jai_runtime_fini].
    // Sources: [@stvff/miv, plugins/qoi.jai:18], [@dstasio/vulkan_sandbox, source/main.jai:580], [@kujukuju/jaiwasmgl, jai/filled.jai:27]
    __jai_runtime_init :: (argc: s32, argv: **u8) -> *#Context #c_call {
        return make_runtime_context(argc, argv);
    }

    // Frees a context made by [__jai_runtime_init], with its temporary storage. Null is ignored.
    // Sources: [@jblow-stream-2019-09-04-4th-compily-compiler-programming-xkf9n3f5lby, 0:10:14]
    __jai_runtime_fini :: (_context: *void) #c_call {
        free_runtime_context(_context);
    }
}

#if OS != .NONE runtime_support_default_allocator_proc :: Default_Allocator.allocator_proc;

#scope_file
__jaic_check_failed :: report_native_check;
__jaic_interpreter_assertion :: runtime_support_assertion_failed;

// What the compiler calls for `float128`, `float16`, `s128` and `u128` operations on targets whose
// toolchain has no routines for them.
__jaic_float128_add :: Soft.float128_add;
__jaic_float128_subtract :: Soft.float128_subtract;
__jaic_float128_multiply :: Soft.float128_multiply;
__jaic_float128_divide :: Soft.float128_divide;
__jaic_float128_negate :: Soft.float128_negate;
__jaic_float128_compare :: Soft.float128_compare;
__jaic_float128_from_float64 :: Soft.float128_from_float64;
__jaic_float128_from_float32 :: Soft.float128_from_float32;
__jaic_float128_from_s64 :: Soft.float128_from_s64;
__jaic_float128_from_u64 :: Soft.float128_from_u64;
__jaic_float128_from_s128 :: Soft.float128_from_s128;
__jaic_float128_from_u128 :: Soft.float128_from_u128;
__jaic_float128_to_float64 :: Soft.float128_to_float64;
__jaic_float128_to_float32 :: Soft.float128_to_float32;
__jaic_float128_to_s64 :: Soft.float128_to_s64;
__jaic_float128_to_u64 :: Soft.float128_to_u64;
__jaic_float128_to_s128 :: Soft.float128_to_s128;
__jaic_float128_to_u128 :: Soft.float128_to_u128;
__jaic_float128_to_float16 :: Soft.float128_to_float16;
__jaic_long_double_to_float16 :: Soft.long_double_to_float16;
__jaic_long_double_add :: Soft.long_double_add;
__jaic_long_double_subtract :: Soft.long_double_subtract;
__jaic_long_double_multiply :: Soft.long_double_multiply;
__jaic_long_double_divide :: Soft.long_double_divide;
__jaic_long_double_negate :: Soft.long_double_negate;
__jaic_long_double_compare :: Soft.long_double_compare;
__jaic_long_double_from_float64 :: Soft.long_double_from_float64;
__jaic_long_double_from_float32 :: Soft.long_double_from_float32;
__jaic_long_double_from_s64 :: Soft.long_double_from_s64;
__jaic_long_double_from_u64 :: Soft.long_double_from_u64;
__jaic_long_double_from_s128 :: Soft.long_double_from_s128;
__jaic_long_double_from_u128 :: Soft.long_double_from_u128;
__jaic_long_double_to_float64 :: Soft.long_double_to_float64;
__jaic_long_double_to_float32 :: Soft.long_double_to_float32;
__jaic_long_double_to_s64 :: Soft.long_double_to_s64;
__jaic_long_double_to_u64 :: Soft.long_double_to_u64;
__jaic_long_double_to_s128 :: Soft.long_double_to_s128;
__jaic_long_double_to_u128 :: Soft.long_double_to_u128;
__jaic_float16_add :: Soft.float16_add;
__jaic_float16_subtract :: Soft.float16_subtract;
__jaic_float16_multiply :: Soft.float16_multiply;
__jaic_float16_divide :: Soft.float16_divide;
__jaic_float16_negate :: Soft.float16_negate;
__jaic_float16_compare :: Soft.float16_compare;
__jaic_float16_from_float64 :: Soft.float16_from_float64;
__jaic_float16_from_float32 :: Soft.float16_from_float32;
__jaic_float16_from_s64 :: Soft.float16_from_s64;
__jaic_float16_from_u64 :: Soft.float16_from_u64;
__jaic_float16_from_s128 :: Soft.float16_from_s128;
__jaic_float16_from_u128 :: Soft.float16_from_u128;
__jaic_float16_to_float64 :: Soft.float16_to_float64;
__jaic_float16_to_float32 :: Soft.float16_to_float32;
__jaic_int128_multiply :: Soft.int128_multiply;
__jaic_s128_multiply_overflows :: Soft.s128_multiply_overflows;
__jaic_u128_multiply_overflows :: Soft.u128_multiply_overflows;
__jaic_s128_divide :: Soft.s128_divide;
__jaic_u128_divide :: Soft.u128_divide;
__jaic_s128_remainder :: Soft.s128_remainder;
__jaic_u128_remainder :: Soft.u128_remainder;
__jaic_int128_shift_left :: Soft.int128_shift_left;
__jaic_s128_shift_right :: Soft.s128_shift_right;
__jaic_u128_shift_right :: Soft.u128_shift_right;
__jaic_s128_from_float64 :: Soft.s128_from_float64;
__jaic_u128_from_float64 :: Soft.u128_from_float64;
__jaic_s128_to_float64 :: Soft.s128_to_float64;
__jaic_u128_to_float64 :: Soft.u128_to_float64;
__jaic_s128_to_float32 :: Soft.s128_to_float32;
__jaic_u128_to_float32 :: Soft.u128_to_float32;

Soft :: #import "internal/soft-numbers";

#if OS != .NONE Default_Allocator :: #import "Default_Allocator";

program_entry :: () -> s32 #entry_point;

#if OS == .WINDOWS Windows_Arguments :: #import "internal/runtime/windows-arguments";
#if OS == .WINDOWS Windows_Stack :: #import "internal/runtime/windows-stack-guarantee";

#if DEFINE_SYSTEM_ENTRY_POINT && ENABLE_BACKTRACE_ON_CRASH {
    Crash :: #import "internal/runtime/crash-report";
    #if OS == .WINDOWS Crash_Cleanup :: #import "internal/runtime/windows-crash-cleanup";
}

#if DEFINE_SYSTEM_ENTRY_POINT {
    #program_export "main"
    runtime_entry :: (argc: s32, argv: **u8) -> s32 #c_call #no_debug {
        #if OS == .WINDOWS {
            Windows_Stack.reserve();

            arguments, acquired := Windows_Arguments.acquire();
            if !acquired {
                write_string("Windows command line conversion failed\n", true);
                return 1;
            }

            defer Windows_Arguments.release(*arguments);
            ctx := make_runtime_context(arguments.count, arguments.values);
            if !ctx {
                write_string("runtime initialization failed\n", true);
                return 1;
            }

            defer free_runtime_context(ctx);

            push_context ctx.* {
                #if ENABLE_BACKTRACE_ON_CRASH Crash.install_crash_report();
                #if ENABLE_BACKTRACE_ON_CRASH defer Crash_Cleanup.fini();
                __instrumentation_first();
                __instrumentation_second();

                return program_entry();
            }
        } else {
            ctx := make_runtime_context(argc, argv);
            if !ctx {
                write_string("runtime initialization failed\n", true);
                debug_break();
                return 1;
            }

            defer free_runtime_context(ctx);

            push_context ctx.* {
                #if ENABLE_BACKTRACE_ON_CRASH Crash.install_crash_report();
                __instrumentation_first();
                __instrumentation_second();
                return program_entry();
            }
        }
    }
}
