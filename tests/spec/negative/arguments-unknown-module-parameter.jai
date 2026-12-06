// An argument whose name is no module parameter is an error.
#import "Basic";
Probe :: #import "Param_Probe"(NO_SUCH_PARAMETER = true);

main :: () {
    print("%\n", Probe.loud());
}
