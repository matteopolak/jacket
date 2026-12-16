// test: compile_fail
// An import argument that names no parameter of the module is rejected.
M :: #import "no-parameter-module"(EXTRA = true);

main :: () {
    _ := M.touch();
}

//= stderr
//| module-undeclared-parameter.jai:3:1: error[module-parameter-invalid]: argument `EXTRA` is not a parameter of this module
//|     M :: #import "no-parameter-module"(EXTRA = true);
//|     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
//|
