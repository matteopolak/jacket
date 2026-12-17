#import "Basic";

main :: () {
    a: [..] int;
    for 1..6 array_add(*a, it);

    for < *a {
        if it.* % 2 == 0 remove it;
    }

    assert(a.count == 3 && a[0] == 1 && a[1] == 5 && a[2] == 3);
    print("ok\n");
}
// Cites: [@jblow-stream-2023-02-18-compiler-q-people, 1:41:21], [@jblow-2022-12-21-programming-language-q-december-2022, 1:33:23]
