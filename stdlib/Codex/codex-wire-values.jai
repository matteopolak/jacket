// Appends the raw bytes of the scalar `x` (integer, float, bool or enum) to `builder`.
// Sources: [@jblow-stream-2019-01-29-game-engine-programming-undo-optimization-saving, 1:40:36], [@valigo-2025-11-07-jai-you-dont-need-python, 0:27:50]
put :: (builder: *String_Builder, x: $T) #modify {
    k := type_info(T).type;
    return k == .INTEGER || k == .FLOAT || k == .BOOL || k == .ENUM, "Codex put requires a scalar";
} {
    append(builder, cast(*u8) *x, size_of(T));
}

// Reads a scalar from the front of `s` into `x` and advances `s` past it. Asserts that `s` holds at least
// `size_of(T)` bytes.
// Sources: [@jblow-stream-2022-07-07-bananas-resurrections, 2:10:43]
get :: (s: *string, x: *$T) #modify {
    k := type_info(T).type;
    return k == .INTEGER || k == .FLOAT || k == .BOOL || k == .ENUM, "Codex get requires a scalar";
} {
    assert(s != null && x != null && s.count >= size_of(T), "Codex: short scalar input");
    memcpy(x, s.data, size_of(T));
    s.data += size_of(T);
    s.count -= size_of(T);
}

// Appends the length of `x` as an `s64`, then its bytes.
// Sources: [@jblow-stream-2019-01-29-game-engine-programming-undo-optimization-saving, 1:40:36], [@valigo-2025-11-07-jai-you-dont-need-python, 0:27:50]
put :: (builder: *String_Builder, x: string) {
    put(builder, x.count);
    append(builder, x);
}

// Reads a string written by `put` from the front of `s` into a newly allocated copy in `result` and advances
// `s`.
//
// Sets `error` and leaves `result` untouched when `s` is too short, the length is negative or past the end
// of `s`, or allocation fails.
// Sources: [@jblow-stream-2022-07-07-bananas-resurrections, 2:10:43]
get :: (s: *string, result: *string, error: *bool) {
    assert(s != null && result != null && error != null);
    count: s64;

    if s.count < size_of(s64) {
        error.* = true;
        return;
    }

    get(s, *count);

    if count < 0 || count > s.count {
        error.* = true;
        return;
    }

    data := cast(*u8) alloc(count);
    if !data && count > 0 {
        error.* = true;
        return;
    }

    memcpy(data, s.data, count);
    result.* = .{ count, data };
    s.data += count;
    s.count -= count;
}

// Appends the length of `s` as a `count_type`, then its bytes, then a zero byte when `zero_terminated` is
// set.
//
// The length is truncated to `count_type`; it must fit.
// Sources: [@valigo-2025-11-05-systems-programming-linux-jai-test-runner, 2:25:19]
put_short_string :: (builder: *String_Builder, s: string, $count_type: Type, $zero_terminated := false) {
    #assert count_type == s8 || count_type == u8 || count_type == s16 || count_type == u16 || count_type == s32 || count_type == u32;
    count := cast(count_type) s.count;

    put(builder, count);
    append(builder, s);
    #if zero_terminated append(builder, cast(u8) 0);
}

// Reads a string written by [put_short_string] from the front of `input` and advances `input` past it.
//
// Returns a copy when `allocate` is set, otherwise a slice of `input`. Sets `error` and returns an empty
// string when the input is too short, or when `zero_terminated` is set and the terminator is missing.
// Sources: [@valigo-2025-11-05-systems-programming-linux-jai-test-runner, 2:25:19]
get_short_string :: (input: *string, $count_type: Type, error: *bool, $allocate := true, $zero_terminated := false) -> string {
    #assert count_type == s8 || count_type == u8 || count_type == s16 || count_type == u16 || count_type == s32 || count_type == u32;
    assert(input != null && error != null);

    if input.count < size_of(count_type) {
        error.* = true;
        return .{};
    }

    count: count_type;

    get(input, *count);
    size := cast(s64) count;
    if size < 0 || size > input.count {
        error.* = true;
        return .{};
    }

    #if zero_terminated {
        if size == input.count || input.data[size] != 0 {
            error.* = true;
            return .{};
        }
    }

    result: string = .{ size, input.data };

    #if allocate {
        data := cast(*u8) alloc(size + (ifx zero_terminated then 1 else 0));
        if !data && (size > 0 || zero_terminated) {
            error.* = true;
            return .{};
        }

        memcpy(data, input.data, size);
        #if zero_terminated data[size] = 0;
        result.data = data;
    }

    input.data += size;
    input.count -= size;

    #if zero_terminated {
        input.data += 1;
        input.count -= 1;
    }

    return result;
}

#scope_file
#import "Basic";
