// What every program links: the context, the entry point that sets it up, the handlers that
// bounds, null and overflow checks call, and unbuffered output for code that can't import Basic.

#module_parameters(
    // Defines the program's system entry point.
    DEFINE_SYSTEM_ENTRY_POINT: bool,
    // Defines the initialization that runs before `main`.
    DEFINE_INITIALIZATION: bool,
    // Installs the crash handler that prints a backtrace.
    ENABLE_BACKTRACE_ON_CRASH: bool
);

// Whether the target is a Unix-like system.
// Sources: [@code-441, module.jai:3], [@code-352, module.jai:4], [@code-35, module.jai:6]
OS_IS_UNIX :: OS == .MACOS || OS == .LINUX || OS == .PS5 || OS == .IOS || OS == .ANDROID;

// The fields every context has. Modules add more with `#add_context`.
// Sources: [@code-405, jai/modules/jaison/generic.jai:64], [@code-229, input_poll_tests.jai:6], [@code-292, main.jai:21]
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
// Sources: [@code-22, midi.jai:20], [@code-176, examples/21/21.1_temp_storage.jai:24], [@code-430, modules/File_Async/thread_pool.jai:99]
Temporary_Storage :: struct {
    data: *u8;
    size: s64;
    total_bytes_occupied: s64;
    high_water_mark: s64;
    last_set_mark_location: Source_Code_Location;
    implementation_data: [256] u8;
}

// Set once the runtime has set up its synchronization.
synch_initted: s32 = 0;
// Runs before `main`; empty.
__instrumentation_first :: () {}
// Runs before `main`, after [__instrumentation_first]; empty.
__instrumentation_second :: () {}
__array_bounds_check_fail :: Impl.__array_bounds_check_fail;
__cast_bounds_check_fail :: Impl.__cast_bounds_check_fail;
__null_pointer_check_fail :: Impl.__null_pointer_check_fail;
__arithmetic_overflow :: Impl.__arithmetic_overflow;
one_time_init :: Impl.one_time_init;

// A freestanding program starts itself (`Embedded.init_runtime`): there is no `argc`/`argv`, and no
// heap to allocate a context from.
#if DEFINE_INITIALIZATION && OS != .NONE {
    __jai_runtime_init :: Impl.__jai_runtime_init;
    __jai_runtime_fini :: Impl.__jai_runtime_fini;
}

__element_duplicate :: Impl.__element_duplicate;
c_style_strlen :: Impl.c_style_strlen;
to_string :: Impl.to_string;
write_string_unsynchronized :: Impl.write_string_unsynchronized;
write_string :: Impl.write_string;
write_strings :: Impl.write_strings;
#if OS == .ANDROID android_flush_write_string_buffer :: Impl.android_flush_write_string_buffer;
write_nonnegative_number :: Impl.write_nonnegative_number;
write_number :: Impl.write_number;
runtime_support_assertion_failed :: Impl.runtime_support_assertion_failed;
runtime_support_default_logger :: Impl.runtime_support_default_logger;
debug_break :: Impl.debug_break;
compile_time_debug_break :: Impl.compile_time_debug_break;
#if OS == .NONE runtime_support_default_allocator_proc :: Impl.no_heap_allocator_proc;
else runtime_support_default_allocator_proc :: Default_Allocator.allocator_proc;

#scope_file
__jaic_check_failed :: Impl.report_native_check;
__jaic_interpreter_assertion :: Impl.runtime_support_assertion_failed;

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

#if OS == .NONE Impl :: #import "internal/runtime-freestanding";

else {
    Impl :: #import "internal/runtime";
    Default_Allocator :: #import "Default_Allocator";
}

program_entry :: () -> s32 #entry_point;

#if OS == .WINDOWS Windows_Arguments :: #import "internal/runtime/windows-arguments";
#if OS == .WINDOWS Windows_Stack :: #import "internal/runtime/windows-stack-guarantee";

#if DEFINE_SYSTEM_ENTRY_POINT && ENABLE_BACKTRACE_ON_CRASH {
    Crash :: #import "Runtime_Support_Crash_Handler";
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
            ctx := Impl.__jai_runtime_init(arguments.count, arguments.values);
            if !ctx {
                write_string("runtime initialization failed\n", true);
                return 1;
            }

            defer Impl.__jai_runtime_fini(ctx);

            push_context ctx.* {
                #if ENABLE_BACKTRACE_ON_CRASH Crash.init();
                #if ENABLE_BACKTRACE_ON_CRASH defer Crash_Cleanup.fini();
                __instrumentation_first();
                __instrumentation_second();

                return program_entry();
            }
        } else {
            ctx := Impl.__jai_runtime_init(argc, argv);
            if !ctx {
                write_string("runtime initialization failed\n", true);
                debug_break();
                return 1;
            }

            defer Impl.__jai_runtime_fini(ctx);

            push_context ctx.* {
                #if ENABLE_BACKTRACE_ON_CRASH Crash.init();
                __instrumentation_first();
                __instrumentation_second();
                return program_entry();
            }
        }
    }
}
