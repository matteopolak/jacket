// Deep copies of values and the data they point to, with `Deep_Copy`.
//
// ```jai
// n: s64 = 5;
// copy := Deep_Copy(*n, .{});
// assert(copy != *n && copy.* == 5);
// ```

#module_parameters(
    // Tracks the depth of each copy, for debugging `Deep_Copy` itself.
    // Sources: [@jblow-stream-2024-11-06-compiler-q-september-2024, 2:17:45], [@jblow-stream-2023-10-22-delivering-value-people, 0:24:19], [@valigo-2025-10-22-automatic-error-handling-crazy-jai, 2:27:47]
    DC_DEBUG := false,
    // With `DC_DEBUG`, prints every value the copy visits.
    // Sources: [@jblow-stream-2024-11-06-compiler-q-september-2024, 2:17:45], [@jblow-stream-2023-10-22-delivering-value-people, 0:24:19]
    DEBUG_PRINT := false
);

#load "deep-copy-types.jai";
#load "deep-copy.jai";
