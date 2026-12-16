// test: compile_fail
#import "Basic";

main :: () {
    value := portable_float(1.0, 102, 6);
}

//= stderr
//| private-formatter.jai:5:14: error[unknown-identifier]: unknown identifier `portable_float`
//|         value := portable_float(1.0, 102, 6);
//|                  ^^^^^^^^^^^^^^
//|
