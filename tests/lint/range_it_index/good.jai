#import "Basic";

main :: () {
    names := string.["a", "b", "c"];
    for name, i: names {
        for 0..2 print("% %\n", it, i);
    }

    for 10..12 print("% %\n", it, it - 10);

    for 0..2 {
        for names print("%\n", it_index); // the inner loop's own index
    }

    for it_index: 0..2 print("%\n", it_index); // names the value
}
