CRASH_HANDLER_USE_SEPARATE_THREAD :: false;

Crash_Handler :: #type (trace: [] string);
crash_handler: Crash_Handler;

// What to do after a failed assert: `Ignore` it from now on, `Debug` to stop in the debugger, or `Abort`.
// Sources: [@valigo-2025-02-02-jai-metaprogramming-detecting-implicit, 0:26:33], [@jblow-stream-2020-12-04-fix-game-improve-compiler-libraries, 2:20:14], [@jblow-2018-09-20-game-engine-programming-animation-graph-features, 2:25:31]
Assert_Response :: enum {
    Ignore :: 0;
    Debug :: 1;
    Abort :: 2;
}

// The exit codes the runtime reports: `Abort` is what [abort] uses by default, and `Assert` follows an aborted assert.
// Sources: [@jblow-stream-2020-12-04-fix-game-improve-compiler-libraries, 2:20:14], [@jblow-2018-09-20-game-engine-programming-animation-graph-features, 2:25:31], [@jblow-2018-07-29-game-engine-programming-undo-system-improvements, 1:07:35]
Exit_Code :: enum s32 {
    Success :: 0;
    Failure :: 1;
    Abort :: 2;
    Assert :: 3;
    Exception :: 4;
}

// What the crash handler writes when the program crashes: nothing, a small dump or a full one.
// Sources: [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 2:09:32]
Minidump_State :: enum {
    None;
    Mini;
    Full;
}

#load "assert-storage.jai";

interactive_reporting: bool;

// Remembers that the assert at `loc` was ignored, so it does not ask again.
remember_ignored_assert :: (loc: Source_Code_Location) {
    push_context {
        context.allocator = context.default_allocator;
        // A retention allocation must not continue after a nonfatal assertion.
        context.assertion_failed = Runtime.runtime_support_assertion_failed;
        if ignored_asserts.allocator.proc != context.allocator.proc || ignored_asserts.allocator.data != null {
            replacement: type_of(ignored_asserts);
            replacement.allocator = context.allocator;

            for entry: ignored_asserts.entries {
                if entry.hash >= Tables.FIRST_VALID_HASH Tables.table_add(*replacement, entry.key, entry.value);
            }

            Tables.table_reset(*ignored_asserts);
            ignored_asserts = replacement;
        }

        stored := loc;
        stored.fully_pathed_filename = Basic.copy_string(loc.fully_pathed_filename);
        Basic.array_add(*owned_ignored_filenames, stored.fully_pathed_filename);
        Tables.table_set(*ignored_asserts, stored, true);
    }
}

#scope_file
Basic :: #import "Basic";
Tables :: #import "Hash_Table";
Runtime :: #import "Runtime_Support";

owned_ignored_filenames: [..] string;
