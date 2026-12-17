// An untyped `.[...]` default gives a `[$N] T` module parameter its count.
#import "Basic";
#import "Array_Param";

main :: () {
    assert(name_count() == 0);
    assert(flag_sum() == 6);
}
// Cites: [@jblow-stream-2019-01-29-libraries-discussion, 1:48:45], [@jblow-stream-2021-03-29-compiler-thread-stuff, 4:27:11]
