// Every expression written once is evaluated once, in the order written.
// Ours: that jaic runs each written operand once.
#import "Basic";

calls: [..] string;
bytes: [4] u8 = .[1, 2, 3, 4];

base :: () -> *u8 {
    array_add(*calls, "base");
    return bytes.data;
}

offset :: () -> int {
    array_add(*calls, "offset");
    return 2;
}

integer_plus_pointer :: () {
    p := offset() + base();

    assert(p.* == 3);
    assert(calls.count == 2 && calls[0] == "offset" && calls[1] == "base");
    array_reset(*calls);
}

main :: () {
    integer_plus_pointer();
    print("ok\n");
}
