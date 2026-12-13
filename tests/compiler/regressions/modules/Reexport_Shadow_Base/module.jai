target :: (a: s32) -> s32 {
    return 1;
}

target :: (text: string) -> s32 {
    return cast(s32) text.count;
}

untouched :: (a: s32) -> s32 {
    return a + 100;
}
