// Installs the crash handler and, unless the program set its own, an assert handler:
// [interactive_assert] with `USE_GRAPHICS`, else [break_assert]. On Windows it also sends log
// output to the debugger's output window when the default logger is in use.
// Sources: [@breush/sloubi-chess, src/main.jai:108], [@bsalmon842/bs_modules, gltf_parser/modules/jason/examples/example.jai:312], [@ivo-balbaert/the_way_to_jai, examples/20/20.3_crash.jai:5]
init :: () {
    #if OS == .WINDOWS {
        if lifecycle_initialize() == 0 log_error("Debug: DbgHelp initialization failed\n");
        if context.logger == Runtime.runtime_support_default_logger context.logger = debugger_logger;
    }

    enable_signal_handler();

    if context.assertion_failed == Runtime.runtime_support_assertion_failed {
        #if USE_GRAPHICS context.assertion_failed = interactive_assert;
        else context.assertion_failed = break_assert;
    }
}

// Installs the handler that prints the faulting address, or calls `crash_handler`, when the program
// crashes, and then ends it with `Exit_Code.Exception`. `interactive` is ignored; use [set_report_mode].
// On Linux and macOS a stack overflow reaches the handler only on the thread that first installed it.
// Sources: [@jblow-stream-2021-03-25-compiler-stuff, 3:54:24], [@jblow-stream-2021-03-22-crank-session-implementing-bit-intrinsics, 5:08:35], [@jblow-stream-2019-09-04-4th-compily-compiler-programming-xkf9n3f5lby, 1:37:59]
enable_signal_handler :: (interactive := false) {
    // This argument deliberately does not change the separate report mode.
    if lifecycle_enable(deliver_crash, *context, size_of(#Context)) == 0 {
        log_error("Debug: signal/exception handler installation failed\n");
    }
}

// Puts back the crash handling that was there before [enable_signal_handler].
// Sources: [@jblow-stream-2021-03-22-crank-session-implementing-bit-intrinsics, 5:08:41], [@jblow-stream-2019-09-04-4th-compily-compiler-programming-xkf9n3f5lby, 1:37:59]
disable_signal_handler :: () {
    if lifecycle_disable() == 0 {
        log_error("Debug: signal/exception handler restoration failed\n");
    }
}

// An assert handler that does nothing, so failed asserts are ignored: it returns false.
// Sources: [@valigo-2025-10-15-test-runner-from-scratch-advanced, 0:06:11], [@valigo-2025-02-02-jai-metaprogramming-detecting-implicit, 0:26:33], [@jblow-stream-2021-03-22-crank-session-implementing-bit-intrinsics, 5:08:35]
no_assert :: (loc: Source_Code_Location, message: string) -> bool {
    return false;
}

// An assert handler that prints `file:line:character: assertion failed: message` and returns false,
// so the program goes on.
// Sources: [@valigo-2025-10-15-test-runner-from-scratch-advanced, 0:06:11], [@valigo-2025-02-02-jai-metaprogramming-detecting-implicit, 0:26:33], [@jblow-stream-cutting-down-trees, 2:40:00]
print_assert :: (loc: Source_Code_Location, message: string) -> bool {
    output(tprint("%:%:%: assertion failed: %\n", loc.fully_pathed_filename, loc.line_number, loc.character_number, message));
    return false;
}

// An assert handler that prints the failure and a stack trace, then returns false.
// Sources: [@segcore/jai-lua, examples/main.jai:57]
trace_assert :: (loc: Source_Code_Location, message: string) -> bool {
    print_assert(loc, message);
    trace := backtrace();

    defer free_backtrace(trace);

    for frame: trace {
        output(frame);
        output("\n");
    }

    return false;
}

#scope_module

#if OS == .WINDOWS {
    // Independent policy: preserve message bytes on the native diagnostic sink.
    // Log_Info metadata and caller data do not change the message text.
    debugger_logger :: (message: string, data: *void, info: Log_Info) {
        if lifecycle_output(message.data, message.count) == 0 {
            // Bypass the installed logger on sink failure to avoid recursion.
            Runtime.runtime_support_default_logger("Debug: native logger output failed\n", null, Log_Info.{ common_flags = .ERROR });
        }
    }
}

#scope_file
#import "Basic";
Runtime :: #import "Runtime_Support";

Debug_Native :: #import "internal/bindings/debug-native";
End_Restore :: #import "internal/end-restore";

lifecycle_enable :: Debug_Native.developer_debug_enable_handlers;
lifecycle_disable :: Debug_Native.developer_debug_disable_handlers;
#if OS == .WINDOWS lifecycle_initialize :: Debug_Native.developer_debug_initialize;
#if OS == .WINDOWS lifecycle_output :: Debug_Native.developer_debug_output;

deliver_crash :: (trace: *string, count: s64, data: *void) #c_call {
    // Native storage is a byte snapshot; restore into target-aligned Jai storage.
    snapshot: #Context = ---;

    memcpy(*snapshot, data, size_of(#Context));
    // It points into the frame that installed the handler, which has returned by now.
    snapshot.stack_trace = null;

    push_context snapshot {
        if End_Restore.on_end End_Restore.on_end();

        if crash_handler crash_handler(.{ count, trace });
        else for frame: ([] string).{ count, trace } {
            output(frame);
            output("\n");
        }
    }
}
