#import "Basic";
Owner :: #import "context-import-late-owner";

#run {
    assert(size_of(#Context) > 0);
}

read :: () -> *void {
    return Owner.read_original();
}

main :: () {
    assert(read() == null);
    print("ok\n");
}
// Cites: [@jblow-stream-2022-01-14-dangerous-threads-crew-starring-casey-white, 0:59:26], [@jblow-stream-2020-07-23-compiler-lets-documenting-2, 0:46:10]
