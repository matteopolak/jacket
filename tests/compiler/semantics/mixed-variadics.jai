trace: int;
tail: [2] int = .[2, 3];
empty: [0] int;
empty_view: [] int;
texts: [1] string = .["bc"];

mark :: (n: int) -> int {
    trace = trace * 10 + n;
    return n;
}

spread :: () -> [] int {
    trace = trace * 10 + 2;
    return tail;
}

encode :: (items: ..int) -> int {
    result: int;
    for items result = result * 10 + it;
    return result;
}

generic :: (items: ..$T) -> T {
    result: T;
    for items result = result * 10 + it;
    return result;
}

defaults :: (bias: int = 5, items: ..int, suffix: int = 7) -> int {
    return bias * 10000 + encode(..items) * 10 + suffix;
}

expanded :: (items: ..int) -> int #expand {
    return encode(..items);
}

verify_strings :: (items: ..string) -> bool {
    return items.count == 1 && items[0].count == 2 && items[0][0] == #char "b" && items[0][1] == #char "c";
}

#program_export "variadic_check"
check :: () -> s32 #c_call {
    push_context {
        if encode(..tail) != 23 return 1;
        if encode(..empty) != 0 return 2;
        if generic(..tail) != 23 return 3;
        if defaults(items = ..tail, suffix = 9) != 50239 return 4;
        if expanded(..tail) != 23 return 5;

        trace = 0;
        if encode(..spread()) != 23 || trace != 2 return 6;
        if encode(..empty_view) != 0 return 7;
        if !verify_strings(..texts) return 8;
    }

    return 0;
}
// Cites: [@jblow-stream-2019-09-04-compiler-pro-gramming-bwmv4sox3re, 1:24:14], [@jblow-stream-2021-04-28-compilerino, 2:20:30]
