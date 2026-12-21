// A unit for the import round trip: constants of each scalar kind, a type and a procedure.
#scope_export

LIMIT :: 64;
GREETING :: "hello";
ENABLED :: true;
NEGATIVE: s32 : -5;
RATIO :: 0.75;

// `using` is part of the statement, though its span starts after it; the note comes after the `;`.
using Inner :: #import "Inner";

Both :: INNER + 1;
Marked :: 2; @Marker

Color :: enum u8 {
    RED;
    GREEN;
}

using Shape :: enum u8 {
    ROUND :: 3;
    // The value of one member reads another.
    SQUARE :: ROUND + 4; @Marker
}

Point :: struct {
    x, y: s32;
}

libc :: #library,system "libc";
origin: Point #elsewhere libc;
corner: *Point #elsewhere libc "jacket_corner";

add :: (a: s64, b: s64) -> s64 {
    return a + b;
}

#scope_file

hidden :: 3;
