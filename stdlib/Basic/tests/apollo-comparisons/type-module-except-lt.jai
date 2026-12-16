B :: #import "Basic";

using,except(.["<"]) B;

main :: () {
    a := B.seconds_to_apollo(1);
    b := B.seconds_to_apollo(2);

    // `<` is not in scope by name, but it is declared beside `Apollo_Time`, so it applies.
    B.assert(a < b);
    B.print("ok\n");
}

//= stdout
//| ok
