O :: #import "Objective_C";
E :: #import "internal/bindings/objc-encoding";
#import "Basic";

Malformed :: struct {
    isa: u64;
}

main :: () {
    builder: String_Builder;
    defer free_buffers(*builder);
    E.encode(*builder, type_info(Malformed), type_info(O.Class), type_info(O.id), type_info(O.Selector));
}
