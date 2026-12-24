Impl :: #import "internal/overwriting-allocator";

// The state of an overwriting allocator: the allocator it wraps, a record of live allocations and the fill byte.
// Sources: [@jblow-stream-2023-12-18-game-n-compiler, 2:34:08], [@jblow-stream-2022-08-03-counter-strike-watch-party, 0:06:50]
Overwriting_Allocator :: Impl.Wrapper;

// Returns an allocator that wraps `base_allocator` (the current allocator when unset) and fills memory with `overwrite_byte` when it is allocated and again when it is freed, so reads of uninitialized or freed memory show an obvious pattern. Freeing a pointer it did not hand out, or twice, is reported. The allocator and its records come from `context.default_allocator` and stay allocated until the program ends.
//
// ```jai
// allocator := get_overwriting_allocator();
// memory := cast(*u8) allocator.proc(.ALLOCATE, 4, 0, null, allocator.data);
// assert(memory[0] == 0xcd);
// memory[0] = 1;
// allocator.proc(.FREE, 0, 4, memory, allocator.data);
// ```
// Sources: [@onelivesleft/magispell, spellcheck.jai:88]
get_overwriting_allocator :: (base_allocator: Allocator = .{}, overwrite_byte: u8 = 0xcd) -> Allocator {
    return Impl.make(base_allocator, overwrite_byte);
}
