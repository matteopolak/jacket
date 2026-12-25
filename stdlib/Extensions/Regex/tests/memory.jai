// A compiled regex keeps its program and little else: what building the program needed on the way
// goes back before `compile` returns. Nor does a search leave its analysis of the program in
// temporary storage, or let the states it builds grow with the size of the program times their number.
#import "Basic";
Regex :: #import "Extensions/Regex";

// The bytes held, counted: each block carries its size in front of it.
Held :: struct {
    bytes: s64;
}

HEADER :: 16;

held_proc :: (mode: Allocator_Mode, size: s64, old_size: s64, old_memory: *void, data: *void) -> *void {
    held := cast(*Held) data;
    backing := context.default_allocator;

    if mode != .ALLOCATE && mode != .RESIZE && mode != .FREE return backing.proc(mode, size, old_size, old_memory, backing.data);

    block := cast(*u8) old_memory;
    old := 0;

    if block {
        block -= HEADER;
        old = (cast(*s64) block).*;
    }

    if mode == .FREE {
        if block backing.proc(.FREE, 0, 0, block, backing.data);
        held.bytes -= old;

        return null;
    }

    before := ifx block then old + HEADER else 0;
    result := cast(*u8) backing.proc(mode, size + HEADER, before, block, backing.data);

    if !result return null;

    (cast(*s64) result).* = size;
    held.bytes += size - old;

    return result + HEADER;
}

main :: () {
    held: Held;
    scoped := context;

    scoped.allocator = .{ held_proc, *held };

    push_context scoped {
        // A large class, copied many times by repetition.
        re, error := Regex.compile("\\w{200}");
        ok := error.kind == .NONE;

        assert(ok);

        // The first search looks for bytes to skip to, which walks the whole program many times.
        used := context.temporary_storage.total_bytes_occupied;

        context.temporary_storage.high_water_mark = used;
        assert(!Regex.is_match(*re, "one two three"));

        grew := context.temporary_storage.high_water_mark - used;

        assert(grew < 8 * re.engine.program.insts.count, "a search used % bytes of temporary storage for % instructions", grew, re.engine.program.insts.count);

        programs := program_bytes(re.engine.program) + program_bytes(re.engine.reverse);

        assert(held.bytes < 3 * programs, "compile holds % bytes for programs of % bytes", held.bytes, programs);

        Regex.free(*re);
        assert(held.bytes == 0, "% bytes are held after free", held.bytes);

        // Each state of this pattern lists thousands of instructions, and a text of `a` and `b`
        // keeps reaching new ones.
        large, large_error := Regex.compile("[ab]*a(?:[ab]{1000}){4}c");

        assert(large_error.kind == .NONE);

        text := alloc_string(20_000);
        seed: u64 = 7;

        for *text {
            seed = seed * 6364136223846793005 + 1442695040888963407;
            it.* = ifx (seed >> 40) & 1 then #char "a" else #char "b";
        }

        programs = program_bytes(large.engine.program) + program_bytes(large.engine.reverse);
        compiled := held.bytes;

        Regex.is_match(*large, text);
        assert(held.bytes - compiled < 40_000_000, "a search holds % bytes for programs of % bytes", held.bytes - compiled, programs);

        free(text);
        Regex.free(*large);
        assert(held.bytes == 0, "% bytes are held after free", held.bytes);
    }
}

program_bytes :: (program: $T) -> s64 {
    return program.insts.count * size_of(type_of(program.insts[0])) + program.transitions.count * size_of(type_of(program.transitions[0]));
}
