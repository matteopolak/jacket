// test: compile_fail
Broken :: struct {}

B :: #import "Basic"()(MEMORY_DEBUGGER = true, REPLACEMENT_INTERFACE = Broken);

main :: () {
    memory := B.alloc(8);
    B.free(memory);
}

//= stderr
//| $STDLIB/Basic/module.jai:24:28: error[interface-constraint]: Broken does not satisfy interface Memory_Debugger_Interface: missing member `check_alloc`
//|         REPLACEMENT_INTERFACE: $I/interface Memory_Debugger_Interface = Memory_Debugger_Interface,
//|                                ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
//|
