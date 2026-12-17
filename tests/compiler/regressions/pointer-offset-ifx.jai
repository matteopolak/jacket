#import "Basic";

main :: () {
    s := "abcdef";
    t := s.data;
    multi := true;

    t += ifx multi then 3 else 1;
    assert(t.* == #char "d");
    p := t - (ifx multi then 2 else 1);

    assert(p.* == #char "b");
    q: *u8 = s.data;

    assert(p - q == 1);
    print("ok\n");
}
// Cites: [@jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship, 7:01:19], [@jblow-stream-2021-05-15-bugsnax-from-mailbag, 1:50:34]
