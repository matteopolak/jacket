// The help for a bare enum member names its enum, whether or not anything else in the program uses that enum.
Mode :: enum u8 {
    FAST;
    SLOW;
}

pick :: () -> int {
    return FAST;
}

main :: () {
    if pick() == 1 return;
}
// Ours: the jaic help text that names the enum holding an unknown bare member
