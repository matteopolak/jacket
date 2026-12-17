#import "Basic";
C :: #import "Compiler";

main :: () {
    assert(C.Operator_Type.POINTER_DEREFERENCE == .PREFIX_DEREFERENCE);
    assert(cast(u32) C.Operator_Type.POINTER_DEREFERENCE == 168);
    print("ok\n");
}
// Cites: [@acoto87/jai-modules, meta/module.jai:157]
