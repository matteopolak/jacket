// Returns true when a debugger is attached, attaching one first if none is. Only Windows can
// attach; elsewhere it returns false when no debugger is running.
// Sources: [@kolin63/the_way_to_jai, exercises/20/debugging2.jai:9], [@ivo-balbaert/the_way_to_jai, exercises/20/debugging2.jai:9], [@nafonso/netrix, src/modules/Debug_Helper.jai:4]
attach_to_debugger :: () -> bool {
    if is_debugger_present() return true;
    return request_debugger();
}

// An assert handler that prints the failure, attaches a debugger and stops in it. Without one it
// returns false, so the program goes on. [init] installs it when `USE_GRAPHICS` is false.
// Sources: [@kevinw/peel, src/host.jai:36]
break_assert :: (loc: Source_Code_Location, message: string) -> bool {
    print_assert(loc, message);
    return stop_in_debugger();
}

#if USE_GRAPHICS {
    // An assert handler that prints the failure and asks in a dialog what to do: Retry stops in a
    // debugger, attaching one if it can (without one the program goes on), Ignore skips this assert from now on, Abort
    // exits with `Exit_Code.Assert`. With [set_report_mode] off it only prints. [init] installs it when `USE_GRAPHICS` is true.
    // Sources: [@jblow-stream-cutting-down-trees, 2:40:00], [@jblow-stream-2021-07-24-soko-ban, 1:45:52], [@jblow-stream-2021-03-24-weissman-zero, 5:08:10]
    interactive_assert :: (loc: Source_Code_Location, message: string) -> bool {
        print_assert(loc, message);
        if !Reporting.interactive_reporting return true;
        if Tables.table_contains(*ignored_asserts, loc) return false;

        response := ask_assert_response(loc, message);
        if response == .Ignore {
            // Preserve filename identity independently of the caller's storage.
            Reporting.remember_ignored_assert(loc);

            return false;
        }

        if response == .Debug return stop_in_debugger();

        abort(.Assert);

        return false;
    }
}

#scope_module

// Stops in the debugger, attaching one first if none is. Returns false when there is none.
// `assert` ignores what a handler returns, so the handler has to stop by itself.
stop_in_debugger :: () -> bool #no_debug {
    if !attach_to_debugger() return false;

    breakpoint();

    return true;
}

// Asks the system to attach a debugger to this process. Returns false when it can't, which is
// always on systems other than Windows.
request_debugger :: () -> bool {
    #if OS == .WINDOWS return attach_native(USE_GRAPHICS) != 0;
    else return false;
}

#if USE_GRAPHICS {
    #if OS == .MACOS {
        // Shows no dialog and returns `.Abort`.
        ask_assert_response :: (loc: Source_Code_Location, message: string) -> Assert_Response {
            return .Abort;
        }
    }

    #if OS == .WINDOWS {
        // Shows a dialog with the failure and returns the button the user pressed.
        ask_assert_response :: (loc: Source_Code_Location, message: string) -> Assert_Response {
            text := tprint("%:%:%: assertion failed: %", loc.fully_pathed_filename, loc.line_number, loc.character_number, message);
            return cast(Assert_Response) dialog_native(text.data, text.count);
        }
    }

    #if OS == .LINUX #load "debug-dialog-linux.jai";
}

#scope_file
#import "Basic";
Reporting :: #import,file "../internal/debug-state/reporting.jai";
Tables :: #import "Hash_Table";

#if OS == .WINDOWS {
    Debug_Native :: #import "internal/bindings/debug-native";

    attach_native :: Debug_Native.developer_debug_attach;
    dialog_native :: Debug_Native.developer_debug_dialog;
}
