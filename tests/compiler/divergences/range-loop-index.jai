// A loop over a range binds `it_index`, counting from 0, and accepts a second name for it, as a loop
// over an array does. Inside a range nested in another loop, `it_index` is the range's own.

#import "Basic";

main :: () {
    named: [..] int;
    for v, i: 10..12 array_add(*named, i);

    print("for v, i: 10..12 gives i = % (want [0, 1, 2])\n", named);

    inner: [..] int;
    words := string.["a", "b"];

    for words {
        for 5..6 array_add(*inner, it_index); // the range's index, not the outer loop's
    }

    print("it_index in a nested range = % (want [0, 1, 0, 1])\n", inner);

    assert(named.count == 3 && named[0] == 0 && named[1] == 1 && named[2] == 2);
    assert(inner.count == 4 && inner[0] == 0 && inner[1] == 1 && inner[2] == 0 && inner[3] == 1);
    print("ok\n");
}
