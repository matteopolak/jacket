// `use_after_free` sees these too: each is reported once, by the rule that offers the fix.
#import "Basic";

name_of :: (first: string) -> string {
    name := copy_string(first);
    defer free(name);
    return name;
}

cast_of :: () -> *u8 {
    block := alloc(16);
    defer free(block);
    return cast(*u8) block;
}

main :: () {
    name_of("a");
    cast_of();
}
