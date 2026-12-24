// test: warns("no bytecode debugger")
#import "Basic";
C :: #import "Compiler";

// A build asking for the interactive bytecode debugger warns and builds normally.
#run { // jailint: allow(metaprogram-warning) the warning is what is tested
    w := C.compiler_create_workspace("debugger option");
    options := C.get_build_options(w);
    options.output_type = .NO_OUTPUT;
    options.interactive_bytecode_debugger = true;
    C.set_build_options(options, w);
    C.set_build_options_dc(.{ do_output = true, interactive_bytecode_debugger = true });
}

main :: () {
    print("ok\n");
}

// Ours: jaic's warning for the bytecode debugger option
//= stdout
//| ok
