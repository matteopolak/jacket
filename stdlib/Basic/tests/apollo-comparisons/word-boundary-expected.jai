// S128 comparisons checked against Python's integer order. The cases are written by
// tools/stdlib_conformance/word_boundary.py, which `jacket test` runs into the output directory
// before building this file, and inserted here: every pair of sixteen edge values, then random pairs.
B :: #import "Basic";
Env_Output :: #import "Extensions/Environment";
Env_Output_File :: #import "File";

using,only(.["<", ">", ">=", "=="]) B;

#insert #run Env_Output_File.read_entire_file(Env_Output.output_path("word-boundary-conformance/expected.jai"));

verify :: (a: B.S128, b: B.S128, comparison: s32, az: bool, bz: bool) {
    B.assert((a < b) == (comparison < 0));
    B.assert(!(a > b) == (comparison <= 0));
    B.assert((a > b) == (comparison > 0));
    B.assert((a >= b) == (comparison >= 0));
    B.assert((a == b) == (comparison == 0));
    B.assert((a != b) == (comparison != 0));
    B.assert((a == B.S128.{}) == az && (b == B.S128.{}) == bz);
}

main :: () {
    word_boundary_cases();
}

//= exit 0
