#import "Basic";
C :: #import "Context_Probe";

main :: () {
    assert(!context.independent_profiler_probe);
    C.set();
    assert(context.independent_profiler_probe);
    print("ok\n");
}
// Cites: [@jblow-stream-2020-07-23-compiler-lets-documenting-2, 0:46:10], [@valigo-2025-10-19-test-runner-from-scratch-advanced, 2:43:50]
