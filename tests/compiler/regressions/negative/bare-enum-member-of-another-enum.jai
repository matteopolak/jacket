// A bare name that is a member of an enum other than the one wanted is an unknown identifier,
// and the help names the enum that has it.
Cursor :: enum u8 {
    ARROW;
    IBEAM;
}

Mode :: enum u8 {
    FAST;
    SLOW;
}

take :: (c: Cursor) -> Cursor {
    return c;
}

main :: () {
    mode := Mode.SLOW;
    if mode == .FAST return;
    take(FAST);
}
// Ours: the jaic help text that names the enum holding an unknown bare member
