#import "Basic";

Isolated :: #import,file "../modules/Spec_Imports_Isolated.jai";

program_global := 4;

main :: () {
    print("%\n", Isolated.reads_program_global());
}
