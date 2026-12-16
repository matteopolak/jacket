// test: compile_fail
B :: #import "Basic"()(FOUNDATIONS_UNDECLARED_PARAMETER = true);

main :: () {
    B.print("an undeclared parameter must be rejected\n");
}

//= stderr
//| unknown-parameter.jai:2:24: error[module-parameter-invalid]: argument `FOUNDATIONS_UNDECLARED_PARAMETER` is not a parameter of this module
//|     B :: #import "Basic"()(FOUNDATIONS_UNDECLARED_PARAMETER = true);
//|                            ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
//|
