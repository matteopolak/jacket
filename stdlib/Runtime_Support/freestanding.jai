// Runtime_Support with no operating system (`OS == .NONE`): no libc, no heap and no threads.
// Output and failure go through the hooks in `internal/freestanding-hooks`, which a program sets
// through `Extensions/Embedded`. With no console hook, output is dropped. With no panic hook, a
// failure writes its reason to the console and halts.

// Passes `s` to the console hook, or drops it when there is none.
write_string_unsynchronized :: (s: string, to_standard_error := false) #no_context {
    if Hooks.console_hook Hooks.console_hook(s, to_standard_error);
}

// Passes `s` to the console hook, or drops it when there is none. There are no threads, so
// there is no lock to take.
// Sources: [@frading/jai-2-029-nan-handling, repro_full.jai:74], [@nulldonut/mewip, main.jai:14], [@gmoshkin/dotfiles, jai/clipboard.jai:53]
write_string :: (s: string, to_standard_error := false) #no_context #compiler {
    write_string_unsynchronized(s, to_standard_error);
}

// Writes each string as [write_string] does.
// Sources: [@rluba/stubborn, module.jai:64], [@ivo-balbaert/the_way_to_jai, examples/05/5.8_write.jai:3], [@segcore/jai-lua, examples/main.jai:52]
write_strings :: (strings: ..string, to_standard_error := false) #no_context #compiler {
    for s: strings write_string_unsynchronized(s, to_standard_error);
}

// The default `context.assertion_failed`: writes `file:line: assertion failed: message` as error
// output, then calls [panic].
runtime_support_assertion_failed :: (loc: Source_Code_Location, message: string) -> bool {
    write_string(loc.fully_pathed_filename, true);
    write_string(":", true);
    write_number(loc.line_number, 10, true);
    write_strings(": assertion failed: ", message, "\n", to_standard_error = true);
    Hooks.panic("assertion failed");

    return false;
} @Cold

// Executes a trap instruction.
// Sources: [@yanchith/jai-walloc, Walloc.jai:619], [@clorl/chai-8, main.jai:475], [@judah-caruso/jai-hot-reload, source/util.jai:78]
debug_break :: () #no_context {
    trap();
}

// [debug_break], callable at compile time.
compile_time_debug_break :: () #compiler #no_context {
    debug_break();
}

// The default allocator of a target with no heap. A board that has memory sets its own allocator
// in the context.
// Sources: [@lmariscal/jai_ply, ply.jai:36]
runtime_support_default_allocator_proc :: (mode: Allocator_Mode, size: s64, old_size: s64, old_memory: *void, allocator_data: *void) -> *void {
    if mode == .ALLOCATE || mode == .RESIZE {
        Hooks.panic("allocation with no heap: the board must set context.allocator");
    }

    if mode == .FREE return null;

    if mode == .CAPS {
        if old_memory {
            (cast(*string) old_memory).* = "no heap";
        }

        return null;
    }

    return null;
}

#scope_module

// C's `size_t` and `int`: the compiler's calls to these functions pass them, so a 32-bit target
// passes 4-byte sizes and a 16-bit one (AVR) passes 2-byte sizes and 2-byte ints.
#if size_of(*void) == 2 {
    Size :: u16;
    Int :: s16;
} else #if size_of(*void) == 4 {
    Size :: u32;
    Int :: s32;
} else {
    Size :: u64;
    Int :: s32;
}

// The C memory functions the compiler's code calls for block copies and fills. There is no libc
// to supply them. Plain byte loops: a board that wants faster ones defines its own `memcpy`.
#program_export "memcpy"
memcpy_symbol :: (to: *void, from: *void, count: Size) -> *void #c_call {
    destination := cast(*u8) to;
    source := cast(*u8) from;
    for index: 0..cast(s64) count - 1 destination[index] = source[index];
    return to;
}

#program_export "memmove"
memmove_symbol :: (to: *void, from: *void, count: Size) -> *void #c_call {
    destination := cast(*u8) to;
    source := cast(*u8) from;

    if cast(u64) destination <= cast(u64) source {
        for index: 0..cast(s64) count - 1 destination[index] = source[index];
    } else {
        index := cast(s64) count;
        while index > 0 {
            index -= 1;
            destination[index] = source[index];
        }
    }

    return to;
}

#program_export "memset"
memset_symbol :: (to: *void, value: Int, count: Size) -> *void #c_call {
    destination := cast(*u8) to;
    byte := cast,no_check(u8) value;
    for index: 0..cast(s64) count - 1 destination[index] = byte;
    return to;
}

#program_export "memcmp"
memcmp_symbol :: (left: *void, right: *void, count: Size) -> Int #c_call {
    a := cast(*u8) left;
    b := cast(*u8) right;

    for index: 0..cast(s64) count - 1 {
        if a[index] != b[index] return cast(Int) a[index] - cast(Int) b[index];
    }

    return 0;
}

// What LLVM calls for a loop that counts bytes up to a zero.
#program_export "strlen"
strlen_symbol :: (text: *u8) -> Size #c_call {
    count: Size = 0;
    while text[count] != 0 count += 1;
    return count;
}

// What LLVM calls for an equality-only `memcmp`.
#program_export "bcmp"
bcmp_symbol :: (left: *void, right: *void, count: Size) -> Int #c_call {
    return memcmp_symbol(left, right, count);
}

Hooks :: #import "internal/freestanding-hooks";

trap :: () #intrinsic "llvm.trap";

abort_program :: () #no_context {
    Hooks.panic("aborted");
}
