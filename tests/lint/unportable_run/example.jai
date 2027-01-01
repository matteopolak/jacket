libc :: #library,system "libc";
strtol :: (text: *u8, end: **u8, base: s32) -> s64 #foreign libc;

to_number :: (text: string) -> s64 {
    return strtol(text.data, null, 10);
}

VERSION :: #run to_number("48");

main :: () {
    #assert VERSION == VERSION;
}
