// The general-purpose heap allocator behind `context.allocator`. It is thread safe, can create separate heaps, and tells you whether it owns a pointer.
//
// - [allocator_proc] is the allocator procedure; call it directly or wrap it in an `Allocator`.
// - [usable_size] and [is_this_yours] ask about an allocation.
// - It refuses to free or resize a pointer it did not hand out (a local, a global, another allocator's memory, a block that
//   was already freed, or a claimed size larger than the block): the call is reported with `assert` as an invalid pointer and
//   returns null, and nothing reaches `free`. With `ENABLE_ASSERTS = false` the report is off and the pointer is still left alone.
// - Where the C allocator backs it (every target but x64 outside iOS, and Nintendo Switch 2), `.IS_THIS_YOURS` is available on macOS and iOS only, answered with `malloc_zone_from_ptr`; other systems have no check that is safe for any pointer, so the capability is not advertised.
//
// ```jai
// memory := cast(*u8) allocator_proc(.ALLOCATE, 16, 0, null, null);
// memory[0] = 42;
// assert(memory[0] == 42);
// allocator_proc(.FREE, 0, 16, memory, null);
// ```

#module_parameters(
    // Checks the allocator's internal invariants.
    // Sources: [@jblow-stream-2025-02-23-christmas-compiler-cleanup-club, 2:55:05], [@jblow-stream-2023-09-01-morning-compiler, 0:34:11]
    ENABLE_ASSERTS := true,
    // Checks the arguments of its procedures.
    // Sources: [@jblow-stream-2025-02-23-christmas-compiler-cleanup-club, 2:55:05], [@jblow-stream-2023-09-01-morning-compiler, 0:34:11]
    ENABLE_VALIDATE_ARGS := true
);

#load "aligned-blocks.jai";

#if (CPU == .X64 && OS != .IOS) || OS == .NN_SWITCH2 {
    #load "default-records.jai";
    #load "default-heaps.jai";
} else {
    #load "default-c.jai";
}
