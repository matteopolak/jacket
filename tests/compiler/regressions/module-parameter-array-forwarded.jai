// A module forwards its `[$N] T` parameter, still at its `.[]` default, as an import argument.
#import "Basic";
#import "Array_Param_Forward";

main :: () {
    assert(forwarded_count() == 0);
}
// Cites: [@jblow-stream-2019-01-29-libraries-discussion, 1:48:45], [@jblow-stream-2021-03-29-compiler-thread-stuff, 4:27:11]
