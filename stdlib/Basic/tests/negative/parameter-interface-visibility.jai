// test: compile_fail
B :: #import "Basic";

Leaked :: B.Memory_Debugger_Interface;
main :: () {}

//= stderr
//| parameter-interface-visibility.jai:4:13: error[unknown-module-member]: module `Basic` has no exported member `Memory_Debugger_Interface`
//|     Leaked :: B.Memory_Debugger_Interface;
//|                 ^^^^^^^^^^^^^^^^^^^^^^^^^
//| help: `Memory_Debugger_Interface` is declared in `Basic` but is not exported: it is private to the module
//|
