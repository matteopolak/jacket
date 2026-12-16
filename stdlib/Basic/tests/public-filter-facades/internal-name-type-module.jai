Basic :: #import "Basic";

using,only(.["operator-"]) Basic;

main :: () {
    result := Basic.seconds_to_apollo(7) - Basic.seconds_to_apollo(2);
    // The filter selects nothing, but `-` is declared beside `Apollo_Time`, so it applies.
    Basic.assert(result.low == 5000000000000000);
    Basic.print("ok\n");
}

//= stdout
//| ok
