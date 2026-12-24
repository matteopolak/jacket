// test: skip_on(mode = .INTERP, reason = "the interpreter checks a sample of each case class: float-conformance-sample.jai")
// Ours: float parsing and shortest printing give the bits and digits of two published corpora.
// This test parses, and prints the `float` vectors. The `float64` vectors, most of the work, are printed by
// float-conformance-float64-first.jai and float-conformance-float64-second.jai, half each, so that no one test
// takes long on an emulated target.
// Float parsing against Nigel Tao's parse-number-fxx-test-data corpus, and shortest printing against exact
// vectors (the `float-conformance` folder of the output directory, made by tools/conformance/float/fetch.py).
//
// Every line of the small corpus files is parsed as `float` and as `float64` and must give the listed bits.
// The large files are there after `python3 tools/conformance/float/fetch.py --full`; the test reads every 64th
// line of them, or every line when JACKET_FLOAT_FULL is set. `shortest.txt` lists float and float64 bit patterns
// with the digits of the shortest decimal that reads back as them: printing in `.SHORTEST` mode must give
// those digits and exponent, and parsing the text must give the bits back. The interpreted run checks a sample
// of these lines instead (float-conformance-sample.jai).
#load "float-conformance/corpus.jai";

main :: () {
    full := has_environment_variable("JACKET_FLOAT_FULL");

    run_parse(EVERYTHING, ifx full then 1 else 64, EVERYTHING);
    run_shortest(EVERYTHING, .{ width = "32" });
    report();
}

//= stdout
//| ok
