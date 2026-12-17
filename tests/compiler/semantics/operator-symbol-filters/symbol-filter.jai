Basic :: #import "Basic";

using,only(.["-"]) Basic;

main :: () {
    a := Basic.seconds_to_apollo(7);
    b := Basic.seconds_to_apollo(2);
    elapsed := operator -(a, b);
    Basic.assert(elapsed.low == 5000000000000000 && elapsed.high == 0);
}
// Cites: [@jblow-stream-2025-03-19-macrodata-refinement, 0:54:10], [@jblow-stream-2022-10-21-finishing-documenting-compiler-stuff-starbucks, 1:53:27]
