#import "Basic";
D :: #import "Debug";
N :: #import "Debug"(USE_GRAPHICS = false);

main :: () {
    #assert D.Exit_Code == N.Exit_Code;
    #assert D.Assert_Response == N.Assert_Response;
    #assert D.Minidump_State == N.Minidump_State;
    #assert !D.CRASH_HANDLER_USE_SEPARATE_THREAD;
    #assert !#exists(D.init_crash_handler_thread);
    #assert !#exists(N.init_crash_handler_thread);
    #assert !#exists(N.interactive_assert);
    assert(*D.crash_handler == *N.crash_handler);
    assert(*D.ignored_asserts == *N.ignored_asserts);
    assert(type_info(D.Exit_Code).runtime_size == size_of(s32));
    assert(cast(s32) D.Exit_Code.Exception == 4);
    assert(cast(s32) D.Assert_Response.Ignore == 0);
    assert(cast(s32) D.Assert_Response.Debug == 1);
    assert(cast(s32) D.Assert_Response.Abort == 2);

    #if OS == .ANDROID || OS == .WASM {
        assert(!D.is_debugger_present() && !N.is_debugger_present());
    }

    print("ok\n");
}

// Cites: [@jblow-2018-07-29-game-engine-programming-undo-system-improvements, 1:07:40], [@jblow-2018-07-29-game-engine-programming-undo-system-improvements, 1:07:35]
//= exit 0
