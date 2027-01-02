// Run with jacket bench --path benchmarks/stdlib.
#import "Extensions/Testing";
#import "Basic";
#load "../../../stdlib/Extensions/Text/search.jai";

TEXT_BYTES :: 8 * 1024 * 1024;

scalar_find :: (text: string, byte: u8, start: int) -> int {
    for i: start..text.count - 1 if text[i] == byte return i;
    return -1;
}

byte_search_case :: (b: *Bench, operation: int) {
    text := alloc_string(TEXT_BYTES);

    defer free(text);
    state: u32 = 7;

    for *text {
        state = state * 1664525 + 1013904223;
        it.* = cast(u8) (#char "a" + (state >> 24) % 26);
    }

    finder := make_finder("xyzqzx");

    if operation == 2 || operation == 5 || operation == 7 || operation == 9 || operation == 11 {
        assert(CPU != .X64 || cpu_features().avx2, "wide benchmark requires AVX2");
    }

    set_bytes(b, text.count);

    for b {
        input := black_box(text);
        offset := black_box(it % 7);
        result: int;

        if operation == {
            case 0; result = scalar_find(input, #char "Q", offset);
            case 1; result = find_byte_narrow(input, #char "Q", offset);
            case 2; result = find_byte_wide(input, #char "Q", offset);
            case 3; result = find(input, #char "Q", offset);
            case 4; result = find_three_narrow(input, #char "Q", #char "X", #char "Z", offset);
            case 5; result = find_three_wide(input, #char "Q", #char "X", #char "Z", offset);
            case 6; result = find_last_byte_narrow(input, #char "Q", text.count - offset);
            case 7; result = find_last_byte_wide(input, #char "Q", text.count - offset);
            case 8; result = count_byte_narrow(input, #char "a");
            case 9; result = count_byte_wide(input, #char "a");
            case 10; result = find_finder_narrow(*finder, input, offset);
            case 11; result = find_finder_wide(*finder, input, offset);
        }

        black_box(result);
    }
}

find_scalar :: (b: *Bench) {
    byte_search_case(b, 0);
} @Bench

find_narrow :: (b: *Bench) {
    byte_search_case(b, 1);
} @Bench

find_wide :: (b: *Bench) {
    byte_search_case(b, 2);
} @Bench

find_picked :: (b: *Bench) {
    byte_search_case(b, 3);
} @Bench

three_narrow :: (b: *Bench) {
    byte_search_case(b, 4);
} @Bench

three_wide :: (b: *Bench) {
    byte_search_case(b, 5);
} @Bench

last_narrow :: (b: *Bench) {
    byte_search_case(b, 6);
} @Bench

last_wide :: (b: *Bench) {
    byte_search_case(b, 7);
} @Bench

count_narrow :: (b: *Bench) {
    byte_search_case(b, 8);
} @Bench

count_wide :: (b: *Bench) {
    byte_search_case(b, 9);
} @Bench

substring_narrow :: (b: *Bench) {
    byte_search_case(b, 10);
} @Bench

substring_wide :: (b: *Bench) {
    byte_search_case(b, 11);
} @Bench
