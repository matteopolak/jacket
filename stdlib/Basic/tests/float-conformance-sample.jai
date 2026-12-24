// test: only(mode = .INTERP)
// Ours: the interpreted run of the float corpora checks lines of every case class, not every line.
// The interpreter runs a line of the corpus a few hundred times slower than a native build, so this run checks a
// deterministic sample that keeps every case the whole corpus has (float-conformance.jai checks every line natively).
// A line belongs to a class, and a class keeps its first 8 lines and then one line in 64 (the large files one in 2048,
// the shortest vectors one in 16):
//
// - Parsing: whether the line's `float` bits are zero or subnormal, normal or infinite, the same for its `float64`
//   bits, how many significant digits its text has (up to 15, which the fast path reads; 16 to 19; more, which only the
//   exact big-integer path reads) and whether it has an exponent.
// - Shortest printing: the width, where the exponent lies (zero or subnormal, the lower, middle or upper third of the
//   normal range, infinite) and how many digits the shortest form has (1, 2 to 8, 9 to 15, more).
//
// The classes are the paths of the code under test, so each path is exercised wherever the corpus reaches it, and the
// first lines of a class are the ones the corpus lists first, the edge cases. JACKET_FLOAT_FULL checks every line.
#load "float-conformance/corpus.jai";

main :: () {
    if has_environment_variable("JACKET_FLOAT_FULL") {
        run_parse(EVERYTHING, 1, EVERYTHING);
        run_shortest(EVERYTHING, .{});
    } else {
        run_parse(.{ first = 8, every = 64 }, 1, .{ first = 8, every = 2048 });
        run_shortest(.{ first = 8, every = 16 }, .{});
    }

    report();
}

//= stdout
//| ok
