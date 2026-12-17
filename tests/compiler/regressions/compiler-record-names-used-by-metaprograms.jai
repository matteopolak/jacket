// Names that metaprograms read: `SKIP_ALL`, a node's `location`, `Code_Node.Location`, `DEBUG_DUMP`, the
// members of a literal's `values` and `shorten_filenames_in_error_messages`.
#import "Basic";
#import "Compiler";

traced :: () #dump {}

plain :: () {}

report :: (place: Code_Node.Location) -> s32 {
    return place.l0;
}

#run {
    flags: Intercept_Flags = .SKIP_ALL;

    assert(flags == (.SKIP_EXPRESSIONS_WITHOUT_NOTES | .SKIP_DECLARATIONS | .SKIP_PROCEDURE_HEADERS | .SKIP_PROCEDURE_BODIES | .SKIP_STRUCTS | .SKIP_OTHERS));

    options: Build_Options;

    assert(!options.shorten_filenames_in_error_messages);
    options.shorten_filenames_in_error_messages = true;
}

#run {
    root := compiler_get_nodes(#code {
        traced();
        plain();
        point :: Point.{ 1, 2 };
    });
    block := cast(*Code_Block) root;
    call := cast(*Code_Procedure_Call) block.statements[0];

    assert(call.location.l0 == call.l0);
    assert(call.location.enclosing_load == call.enclosing_load);
    assert(report(call.location) == call.l0);
    assert(call.node_flags & .CREATED_BY_DESUGARING == 0);

    traced_header := cast(*Code_Procedure_Header) (cast(*Code_Ident) call.procedure_expression).resolved_declaration.expression;
    plain_call := cast(*Code_Procedure_Call) block.statements[1];
    plain_header := cast(*Code_Procedure_Header) (cast(*Code_Ident) plain_call.procedure_expression).resolved_declaration.expression;

    assert(traced_header.procedure_flags & .DEBUG_DUMP != 0);
    assert(plain_header.procedure_flags & .DEBUG_DUMP == 0);

    declaration := cast(*Code_Declaration) block.statements[2];
    literal := cast(*Code_Literal) declaration.expression;

    assert(literal.value_type == .STRUCT);
    assert(literal.values.struct_literal_info != null);
    assert(literal.values.struct_literal_info.arguments.count == 2);
}

Point :: struct {
    x: int;
    y: int;
}

main :: () {}

#run {
    root := compiler_get_nodes(#code {
        value := 1;
    });
    declaration := cast(*Code_Declaration) (cast(*Code_Block) root).statements[0];

    assert(declaration.entry.name == "value");
}

Meters :: #type,distinct float;
Height :: #type,isa float;

only_at_compile_time :: () #compile_time {}

#run {
    distinct := cast(*Type_Info_Variant) type_info(Meters);
    isa := cast(*Type_Info_Variant) type_info(Height);

    assert(distinct.variant_flags & .DISTINCT != 0);
    assert(distinct.variant_flags & .ISA == 0);
    assert(isa.variant_flags & .ISA != 0);

    header := cast(*Code_Procedure_Header) (cast(*Code_Ident) (cast(*Code_Procedure_Call) (cast(*Code_Block) compiler_get_nodes(#code {
        only_at_compile_time();
    })).statements[0]).procedure_expression).resolved_declaration.expression;

    assert(header.procedure_flags & .COMPILE_TIME_ONLY != 0);
}
// Cites: [@jblow-stream-2021-03-25-shipping-bugsnax-may-be-involved, 0:59:22], [@acoto87/jai-modules, meta/module.jai:100]
