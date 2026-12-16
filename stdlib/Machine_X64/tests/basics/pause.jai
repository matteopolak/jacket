// test: only(.X64)
// Reviewed pause macro; native opcode comparison is performed by the runner.
#import "Basic";
M :: #import "Machine_X64";
Options :: #import "internal/machine-options";

#assert size_of(Options.Words) == 44;

main :: () {
    for 0..255 M.pause();
    print("ok\n");
}

//= exit 0
