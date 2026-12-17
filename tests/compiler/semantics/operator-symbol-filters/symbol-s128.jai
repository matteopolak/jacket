Basic :: #import "Basic";

using,only(.["-"]) Basic;

main :: () {
    result := operator -(Basic.S128.{ 7, 0 }, Basic.S128.{ 2, 0 });
    Basic.assert(result.low == 5 && result.high == 0);
}
// Cites: [@jblow-stream-2025-03-19-macrodata-refinement, 0:54:10], [@jblow-stream-2022-10-21-finishing-documenting-compiler-stuff-starbucks, 1:53:27]
