// An import argument that is already typed, like `#code main`, is taken as it is. Converting it
// ran code, which built the context before the module's last import was declared.
#import "Basic";
#import "Code_Param_Context"(ENTRY = #code main);

main :: () {
    assert(context.worker.thread == null);
    assert(bump() == 1);
    assert(bump() == 2);
}

// test.unsupported_modes: ["wasm-interp", "wasm-native"]
// test.required_capabilities: ["native threads"]
// Ours: the order in which jaic builds Context and evaluates import arguments
