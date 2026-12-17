// `Type.field.Constant`: a field named through its struct type reaches its type's constants.
#import "Basic";

Map :: struct(K: Type) {
    Load_Factor :: 70;
    Entry :: struct {
        key: K;
        hash: u32;
    }
}

Anim :: struct {
    joints: Map(int);
    count: int;
}

main :: () {
    if Anim.joints.Load_Factor != 70 exit(1);
    if size_of(Anim.joints.Entry) != 16 exit(2);
    print("ok\n");
}

// test.unsupported_modes: ["wasm-interp", "wasm-native"]
// test.required_capabilities: ["native Basic.exit assertion/termination path"]
// Cites: [@jblow-stream-2019-09-04-learning-adts-clojure-transpiled-wasm-aws, 1:41:25], [@jblow-2016-03-17-demo-structs-parameters, 0:53:11]
