#import "Basic";

main :: () {
    names := string.["a", "b", "c"];
    for names {
        for 0..2 print("% %\n", it, it_index);
    }

    for v, i: 10..12 print("% %\n", v, i);
}
