method_encoding :: (procedure: *Type_Info_Procedure, class_info: *Type_Info,
                    id_info: *Type_Info, selector_info: *Type_Info) -> string {
    Encoding.require(procedure != null && procedure.return_types.count <= 1,
                     "Objective-C function encoding requires at most one return");
    builder: Basic.String_Builder;

    defer Basic.free_buffers(*builder);
    if procedure.return_types.count == 0 Basic.append(*builder, "v");
    else Encoding.encode(*builder, procedure.return_types[0], class_info, id_info, selector_info);

    for argument: procedure.argument_types Encoding.encode(*builder, argument, class_info, id_info, selector_info);

    Encoding.require(!builder.failed, "Objective-C method encoding allocation failed");

    return Basic.builder_to_string(*builder);
}

#scope_file
Basic :: #import "Basic";
Encoding :: #import "internal/bindings/objc-encoding";
