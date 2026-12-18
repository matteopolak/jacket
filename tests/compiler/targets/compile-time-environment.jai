// Ours: compile-time code of a target whose memory is not the host's reads the compiler's environment, as native compile-time code does.
#import "Basic";
#import "Extensions/System";

#run assert(environment_variable("JAIC_COMPILE_TIME_ENVIRONMENT_TEST") == "visible", "the variable is not set at compile time");

main :: () {}
