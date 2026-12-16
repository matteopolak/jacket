// test: compile_fail
B :: #import "Basic";

main :: () {
    value := B.Interface_Definition;
}

//= stderr
//| interface-import-visibility.jai:5:16: error[unknown-module-member]: module `Basic` has no exported member `Interface_Definition`
//|         value := B.Interface_Definition;
//|                    ^^^^^^^^^^^^^^^^^^^^
//| help: `Interface_Definition` is declared in `Basic` but is not exported: it is private to the module
//|
