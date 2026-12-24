// test: skip_on(mode = .INTERP, reason = "the interpreter checks a sample of each case class: float-conformance-sample.jai")
// Ours: the second half of the `float64` vectors of float-conformance.jai print as their shortest digits and read back.
#load "float-conformance/corpus.jai";

main :: () {
    run_shortest(EVERYTHING, .{ width = "64", part = 1, parts = 2 });
    report();
}

//= stdout
//| ok
