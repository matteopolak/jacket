// `run_cases` refuses `--only` with a name no case has, rather than running nothing and passing.
//
// test: args("--only", "nope")
#import "Basic";
#import "Extensions/Fuzz";

main :: () {
    cases := Case.[.{ name = "length", run = (r: *Rng) {
        assert(gen(r, string).count >= 0);
    } }];

    exit(run_cases(cases));
}

//= stdout
//| no case named nope
//= exit 2
