// test: skip_on(.WASM, reason = "needs the Http server and router, which are not built for wasm")
// Extensions/Http and Extensions/Testing in one program: `expect_equal` is one declaration, its
// failures can be captured, and outside a runner they are counted.
#import "Basic";
#import "String";
#import "Extensions/Http";
#import "Extensions/Testing";

Point :: struct {
    x: int;
    y: int;
}

passing :: () {
    a := Point.{ 1, 2 };
    b := Point.{ 1, 2 };
    small: u8 = 7;
    large: s64 = 7;

    assert(expect_equal(2 + 2, 4));
    assert(expect_equal("abc", "abc", "the name"));
    assert(expect_equal(Client_Error_Kind.NONE, .NONE));
    assert(expect_equal(small, 7));
    assert(expect_equal(small, large));
    assert(expect_equal(a, b));
    assert(expect_equal(s32.[1, 2], s32.[1, 2]));
}

// The same failures wherever they are counted: four of them.
failing :: () {
    small: u8 = 7;
    large: s64 = 8;

    assert(!expect_equal(1, 2, "numbers"));
    assert(!expect_equal(small, large));
    assert(!expect_equal(Point.{ 1, 2 }, Point.{ 1, 3 }));
    assert(!expect_equal(s32.[1], s32.[2]));
}

main :: () {
    // Captured: the message and the count.
    begin_failure_capture();
    passing();
    failing();
    text, count := end_failure_capture();

    assert(count == 4, "% captured", count);
    assert(find_index_from_left(text, "numbers: got:") >= 0, "%", text);

    // With no runner, the failures are printed and counted.
    passing();
    failing();
    assert(test_failure_count() == 4, "% counted", test_failure_count());

    print("ok\n");
}

//= stdout
//| ok
