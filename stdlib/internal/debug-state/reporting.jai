// What the Debug module shares between its instances: whether failed asserts ask in a dialog, and the assert
// locations the user chose to ignore. Imported by file, so every instance of Debug shares one copy.

interactive_reporting := true;

// Remembers that the assert at `loc` was ignored, so it does not ask again.
remember_ignored_assert :: (loc: Source_Code_Location) {
    push_context {
        context.allocator = context.default_allocator;
        // A retention allocation must not continue after a nonfatal assertion.
        context.assertion_failed = Runtime.runtime_support_assertion_failed;
        if State.ignored_asserts.allocator.proc != context.allocator.proc || State.ignored_asserts.allocator.data != null {
            replacement: type_of(State.ignored_asserts);
            replacement.allocator = context.allocator;

            for entry: State.ignored_asserts.entries {
                if entry.hash >= Tables.FIRST_VALID_HASH Tables.table_add(*replacement, entry.key, entry.value);
            }

            Tables.table_reset(*State.ignored_asserts);
            State.ignored_asserts = replacement;
        }

        stored := loc;
        stored.fully_pathed_filename = Basic.copy_string(loc.fully_pathed_filename);
        Basic.array_add(*owned_ignored_filenames, stored.fully_pathed_filename);
        Tables.table_set(*State.ignored_asserts, stored, true);
    }
}

#scope_file
Basic :: #import "Basic";
Tables :: #import "Hash_Table";
Runtime :: #import "Runtime_Support";
State :: #import,file "../../Debug/state.jai";

owned_ignored_filenames: [..] string;
