#import "Basic";
C :: #import "Command_Line";

Options :: struct {
    zeta: bool; @"last option"
    alpha: s64; @"?configuration comment"
}

main :: () {
    C.show_help(Options, C.Default_Argument_Flags | .DOUBLE_DASH_REQUIRED, .["help"]);
    print("ok\n");
}

// Cites: [@chowdhury-dsp/wdf_compiler, compiler/wdf_compiler.jai:24], [@jai-toolbox/mwe_periodic_loop, src/main.jai:29]
//= stdout
//| configuration comment
//|   --alpha\x20
//|   --zeta  last option\x20
//|   help: --help
//| ok
