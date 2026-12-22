// test: check_only
Env_Output :: #import "Extensions/System";
Compiler_Output :: #import "Compiler";
#import "Basic";
#if OS == .WINDOWS C :: #import "Runtime_Support_Crash_Handler";
#if OS == .WINDOWS R :: #import "internal/runtime/crash-report";
#if OS == .WINDOWS State :: #import "internal/runtime/crash-state";

main :: () {
    #if OS == .WINDOWS {
        assert(type_info(C.CONTEXT).name == "CONTEXT" && type_info(C.STACKFRAME64).name == "STACKFRAME64");
        #if CPU == .ARM64 assert(size_of(C.CONTEXT) == 912);
        else assert(size_of(C.CONTEXT) == 1232);
        assert(size_of(C.STACKFRAME64) == 264);
        assert(size_of(C.ADDRESS64) == 16 && size_of(C.EXCEPTION_RECORD) == 152);
        native_size: u64;
        pc_offset: u64;
        sp_offset: u64;
        fp_offset: u64;

        sdk_context_layout(*native_size, *pc_offset, *sp_offset, *fp_offset);
        saved: C.CONTEXT;
        base := cast(u64) *saved;

        assert(native_size == size_of(C.CONTEXT));

        #if CPU == .ARM64 {
            assert(cast(u64) *saved.Pc - base == pc_offset);
            assert(cast(u64) *saved.Sp - base == sp_offset);
            assert(cast(u64) *saved.Fp - base == fp_offset);
        } else {
            assert(cast(u64) *saved.Rip - base == pc_offset);
            assert(cast(u64) *saved.Rsp - base == sp_offset);
            assert(cast(u64) *saved.Rbp - base == fp_offset);
        }

        previous_filter := Win.SetUnhandledExceptionFilter(null);

        defer Win.SetUnhandledExceptionFilter(previous_filter);
        R.install_crash_report();
        R.install_crash_report();
        assert(State.symbols_ready && State.own_process == cast(*void) -1);
        installed := Win.SetUnhandledExceptionFilter(null);

        assert(installed == cast(*void) C.handle_exception);
        assert(Win.SetUnhandledExceptionFilter(installed) == null);
        R.install_crash_report();
        assert(Win.SetUnhandledExceptionFilter(installed) == installed);
    }

    print("ok\n");
}

#scope_file
#if OS == .WINDOWS {
    Win :: #import "Windows";

    #run,host Compiler_Output.compiler_add_library_search_directory(Env_Output.output_path("platform-io-tests"));

    sdk :: #library "platform_io_section_sdk";
}

#scope_file
#if OS == .WINDOWS sdk_context_layout :: (size: *u64, pc: *u64, sp: *u64, fp: *u64) #foreign sdk "platform_io_sdk_context_layout";

// Ours: Windows platform glue (Win32 calls and console, not Jai behaviour)
//= exit 0
