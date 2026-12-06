#import "Basic";

Counter :: #import,dir "../modules/Spec_Imports_Counter"(NO_SUCH = 1);

main :: () {
    print("%\n", Counter.count);
}
