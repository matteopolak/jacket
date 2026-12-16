// test: compile_fail
// A module parameter that does not satisfy its interface is rejected even when nothing uses it.
Broken :: struct {}

M :: #import "interface-parameter-module"(HOOKS = Broken);

main :: () {
    _ := M.touch();
}

//= stderr
//| modules/interface-parameter-module/module.jai:1:27: error[interface-constraint]: Broken does not satisfy interface Required: missing member `run`
//|     #module_parameters(HOOKS: $I/interface Required = Required) {
//|                               ^^^^^^^^^^^^^^^^^^^^^
//|
