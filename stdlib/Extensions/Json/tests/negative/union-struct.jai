// test: compile_fail("Json: Bits: Bits: unions cannot be coded")
#import "Basic";
#import "Extensions/Json";

Bits :: union {
    whole: u32;
    half: [2] u16;
}

main :: () {
    value: Bits;

    text := to_json(value);
    defer free(text);
    print("%\n", text);
}
