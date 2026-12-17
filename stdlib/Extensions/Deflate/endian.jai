#scope_module

BIG_ENDIAN :: ARCHITECTURE == .S390X || ARCHITECTURE == .POWERPC64;

// The bytes of `word` in the opposite order.
swap_bytes32 :: inline (word: u32) -> u32 {
    return (word << 24) | ((word & 0xFF00) << 8) | ((word >> 8) & 0xFF00) | (word >> 24);
}

swap_bytes64 :: inline (word: u64) -> u64 {
    return ((cast(u64) swap_bytes32(cast,trunc(u32) word)) << 32) | swap_bytes32(cast,trunc(u32) (word >> 32));
}

// The 32-bit word whose little-endian bytes are the four at `p`.
load_le32 :: inline (p: *u8) -> u32 {
    word := (cast(*u32) p).*;

    #if BIG_ENDIAN return swap_bytes32(word);
    else return word;
}

// The 64-bit word whose little-endian bytes are the eight at `p`.
load_le64 :: inline (p: *u8) -> u64 {
    word := (cast(*u64) p).*;

    #if BIG_ENDIAN return swap_bytes64(word);
    else return word;
}

// Writes `word` as four little-endian bytes at `p`.
store_le32 :: inline (p: *u8, word: u32) {
    #if BIG_ENDIAN {
        (cast(*u32) p).* = swap_bytes32(word);
    } else {
        (cast(*u32) p).* = word;
    }
}
