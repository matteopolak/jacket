// test: only(.X64)
// Same imports/runtime/output, without invoking the public spin hint.
#import "Basic";
Options :: #import "internal/machine-options";

#assert size_of(Options.Words) == 44;

main :: () {
    print("ok\n");
}

//= exit 0
