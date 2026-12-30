#import "Basic";

// Reverses the byte order of `input` and returns the result; `input` is untouched.
//
// Works on the bytes of any type, so `u16`, `s32`, `u64` and plain structs are swapped the same way (the
// whole value is reversed, not each field). Swapping twice gives the original value back.
//
// ```jai
// assert(byte_swap(cast(u32) 0x11223344) == 0x44332211);
// assert(byte_swap(cast(u16) 0x00ff) == 0xff00);
// assert(byte_swap(byte_swap(cast(u64) 0x0102030405060708)) == 0x0102030405060708);
// ```
// Sources: [@jblow-stream-2025-02-25-compiler-work-cool-inline-assembly-feature-bumxq9akfg, 3:06:07], [@jblow-stream-2025-02-25-compiler-work-cool-inline-assembly-feature, 0:09:50], [@rluba/jai-postgres, byte_order.jai:15]
byte_swap :: (input: $T) -> T #expand {
    result: T;
    copy := input;
    source := cast(*u8) *copy;
    dest := cast(*u8) *result;

    for i: 0..size_of(T) - 1 dest[i] = source[size_of(T) - 1 - i];

    return result;
}

// Reverses the byte order of `input` where it is stored, the in-place form of `byte_swap`.
//
// ```jai
// value: u32 = 0xAABBCCDD;
// byte_swap_in_place(*value);
// assert(value == 0xDDCCBBAA);
// ```
// Sources: [@jblow-stream-2025-02-25-compiler-work-cool-inline-assembly-feature-bumxq9akfg, 3:14:50], [@gmoshkin/dotfiles, jai/modules/Msgpack.jai:217], [@stvff/miv, plugins/qoi.jai:30]
byte_swap_in_place :: (input: *$T) #expand {
    input.* = byte_swap(input.*);
}

// The 1-based position of the lowest set bit of `input`: 1 for bit 0, 4 for bit 3. Returns 0 when no bit is set.
//
// Only the `size_of(T)` bytes of the value count, so a negative signed integer is scanned as its
// two's-complement bits and never as a sign-extended 64-bit number.
//
// ```jai
// assert(bit_scan_forward(cast(u32) 1) == 1);
// assert(bit_scan_forward(cast(u32) 0b1000) == 4);
// assert(bit_scan_forward(cast(u8) 0b1010_0000) == 6);
// assert(bit_scan_forward(cast(u32) 0) == 0);
// ```
// Sources: [@jblow-stream-2021-03-22-crank-session-implementing-bit-intrinsics, 0:53:58], [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one, 0:02:03], [@mimhufford/adventofcode, 2022/03.jai:14]
bit_scan_forward :: (input: $T) -> s32 #expand #modify {
    return has_bits(T), "bit_scan_forward requires an integer or an enum";
} {
    copy := input;
    value := get_u64_from_void_pointer(*copy, size_of(T));

    if value == 0 return 0;

    index: s32 = 1;

    while (value & 1) == 0 {
        value >>= 1;
        index += 1;
    }

    return index;
}

// The 1-based position of the highest set bit of `input`, which is also the number of bits needed to hold it (so `floor(log2)` plus one). Returns 0 when no bit is set.
//
// A negative signed integer has its top bit set, so the result is the full width of the type.
//
// ```jai
// assert(bit_scan_reverse(cast(u32) 1) == 1);
// assert(bit_scan_reverse(cast(u32) 0b1000) == 4);
// assert(bit_scan_reverse(cast(u64) 0xFFFF_FFFF_FFFF_FFFF) == 64);
// assert(bit_scan_reverse(cast(s16) -1) == 16);
// assert(bit_scan_reverse(cast(u32) 0) == 0);
// ```
// Sources: [@jblow-stream-2021-03-22-crank-session-implementing-bit-intrinsics, 0:53:21], [@gufnz/jai, oldModules/File_Async/thread_pool.jai:548], [@mimhufford/adventofcode, 2016/19.jai:7]
bit_scan_reverse :: (input: $T) -> s32 #expand #modify {
    return has_bits(T), "bit_scan_reverse requires an integer or an enum";
} {
    copy := input;
    value := get_u64_from_void_pointer(*copy, size_of(T));
    index: s32;

    while value != 0 {
        value >>= 1;
        index += 1;
    }

    return index;
}

// The number of bits set in `value`, counting only its `size_of(T)` bytes.
//
// ```jai
// assert(popcount(cast(u32) 0) == 0);
// assert(popcount(cast(u32) 0b1011) == 3);
// assert(popcount(cast(s8) -1) == 8);
// assert(popcount(cast(u64) 0xFFFF_FFFF_FFFF_FFFF) == 64);
// ```
// Sources: [@jblow-stream-2025-02-25-compiler-work-cool-inline-assembly-feature-bumxq9akfg, 0:57:34], [@jblow-stream-2023-12-18-game-n-compiler, 1:24:46], [@jblow-stream-2021-03-22-crank-session-implementing-bit-intrinsics, 0:51:34]
popcount :: (value: $T) -> s32 #expand #modify {
    return has_bits(T), "popcount requires an integer or an enum";
} {
    copy := value;
    bits := get_u64_from_void_pointer(*copy, size_of(T));
    count: s32;

    while bits != 0 {
        bits &= bits - 1;
        count += 1;
    }

    return count;
}

#scope_file

// Whether the bits of a `T` are a number of their own: an integer, an enum, or a type made from one of them.
has_bits :: (T: Type) -> bool #compile_time {
    info := cast(*Type_Info) T;

    while info.type == .VARIANT info = (cast(*Type_Info_Variant) info).variant_of;
    return info.type == .INTEGER || info.type == .ENUM;
}
