// The return list after an arrow ends where its last type ends, whatever the type is written
// with, so the comma after it separates the list around it.
arrays :: (
    a: () -> [4] int,
    b: () -> [..] *u8,
    c: () -> [2][3] int,
    d: () -> [2] (int),
    n: int,
) {}

polymorphic :: (
    make: () -> $T/interface Shape,
    other: () -> Table(string, int).Entry,
    n: int,
) {}

// A later item with a block of its own would read as another return value, so one each.
structs :: (
    a: () -> struct {
        x: int;
    },
    n: int,
) {}

enums :: (
    a: () -> enum u8 {
        A;
    },
    n: int,
) {}

unions :: (
    a: () -> union {
        y: int;
    },
    n: int,
) {}

directives :: (
    a: () -> #type,distinct u32,
    b: () -> #type,isa s32 #from(s32, u32),
    c: () -> #this,
    n: int,
) {}

procedures :: (
    a: () -> #type (int) -> int,
    b: () -> inline (x: int) -> int,
    n: int,
) {}
