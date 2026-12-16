// test: compile_fail
A :: #import "Basic"()(ENABLE_ASSERT = false);
B :: #import "Basic"()(ENABLE_ASSERT = true);

main :: () {}

//= stderr
//| competing-main.jai:3:1: error[module-parameter-invalid]: module parameter `ENABLE_ASSERT` is set here after the module already used another value
//|     B :: #import "Basic"()(ENABLE_ASSERT = true);
//|     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
//|
