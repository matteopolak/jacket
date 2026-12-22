// A procedure type that is returned keeps the directives after it, with their operands, so the
// comma after them separates the list around it.
foreign :: (
    a: () -> () -> int #foreign libc "abs",
    b: () -> () -> int #elsewhere kernel32 "Beep",
    c: () -> () -> int #elsewhere,
    n: int,
) {}

named :: (
    a: () -> () -> int #compiler "name",
    b: () -> () -> int #intrinsic "trap",
    c: () -> () -> int #deprecated "old",
    n: int,
) {}

exported :: (
    a: () -> () -> int #program_export "run",
    b: () -> () -> int #target_features "avx2",
    n: int,
) {}

checked :: (
    a: () -> () -> int #modify {
        return true;
    },
    n: int,
) {}

expression :: (
    a: () -> () -> int #modify check(int),
    n: int,
) {}

combined :: (
    a: () -> () -> int inline,
    b: () -> () -> int #c_call #no_context,
    n: int,
) {}
