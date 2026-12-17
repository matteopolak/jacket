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

add :: (a: s64, b: s64) -> s64 {
    return a + b;
}

#scope_file

hidden :: 3;
