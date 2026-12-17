// A scalar module argument takes the parameter's written type (`SAMPLES: s32`).
#import "Basic";
#import "Typed_Param"(SAMPLES = 0);

main :: () {
    assert(samples() == 0);
}
// Cites: [@jblow-stream-2019-01-29-libraries-discussion, 1:48:45], [@jblow-stream-2021-03-29-compiler-thread-stuff, 4:27:11]
