O :: #import "Objective_C";
E :: #import "internal/bindings/objc-encoding";
#import "Basic";

main :: () {
    builder: String_Builder;
    defer free_buffers(*builder);
    E.encode(*builder, type_info(Any), type_info(O.Class), type_info(O.id), type_info(O.Selector));
}
