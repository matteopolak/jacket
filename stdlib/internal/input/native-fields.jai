// The unsigned low 16 bits of a packed native value, such as the hit test in the low word of WM_SETCURSOR's lParam.
low_word :: (packed: u64) -> u32 {
    return cast(u32) (packed & 0xffff);
}

// Decode a two's-complement native field before performing checked narrowing.
// Masking discards unrelated modifier/pointer bits; subtraction stays in s32.
signed_word :: (packed: u64) -> s32 {
    value := cast(s32) (packed & 0xffff);
    if value >= 0x8000 value -= 0x10000;
    return value;
}

high_signed_word :: (packed: u64) -> s32 {
    return signed_word(packed >> 16);
}
