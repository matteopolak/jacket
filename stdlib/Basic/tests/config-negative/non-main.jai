// test: compile_fail
#import "Non_Main_Basic_Parameters";

main :: () {
    run();
}

//= stderr
//| modules/Non_Main_Basic_Parameters/module.jai:2:1: error[module-program-parameters]: PROGRAM parameters may only be supplied by the main program of this workspace
//|     #import "Basic"()(ENABLE_ASSERT = false);
//|     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
//|
