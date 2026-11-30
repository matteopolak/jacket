first_char :: (s: string) -> *u8 {
    buffer: [16] u8;
    buffer[0] = s[0];
    return *buffer[0];
}
