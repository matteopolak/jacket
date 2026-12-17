// A parser that keeps its own copy of the syntax tree reads these members by name, and prints the flags from tables of
// their values, so both have to match.
#import "Basic";
#import "Compiler";

Mirror_Query :: struct {
    using,except(expression_to_query) query: Code_Expression_Query;
}

// A `#run` mirror brings in every member of the record and adds the expression it keeps itself.
Mirror_Run :: struct {
    using run: Code_Directive_Run;
    expression: *Code_Node;
}

value_of :: ($T: Type, name: string) -> s64 {
    info := type_info(T).(*Type_Info_Enum);
    for info.names if it == name return info.values[it_index];
    return -1;
}

flags_of_quoted :: () -> string {
    root := compiler_get_nodes(#code (13 + 29));
    header := compiler_get_nodes(#code () #compile_time {}).(*Code_Procedure_Header);
    proc_type := compiler_get_nodes(#code x: (int) -> int).(*Code_Declaration).type_inst.type_valued_expression.(*Code_Procedure_Header);
    return tprint("% % %", root.node_flags, header.procedure_flags, proc_type.procedure_flags);
}

main :: () {
    print("%\n", #run flags_of_quoted());
    // The record has no `expression` of its own for the mirror's to clash with.
    for type_info(Code_Directive_Run).members assert(it.name != "expression", "Code_Directive_Run.%", it.name);

    run_mirror: Mirror_Run;

    assert(run_mirror.expression == null && run_mirror.procedure == null);
    mirror: Mirror_Query;
    mirror.query_kind = .CODE_OF;
    assert(type_of(Mirror_Query.query_kind) == type_of(Code_Expression_Query.query_kind));
    print("% %\n", mirror.query_kind, type_of(Code_Type_Query.query_kind).INITIALIZER_OF);

    import: Code_Directive_Import;
    import.import_type = .PATH_TO_DIRECTORY;
    import.flags |= .UNSHARED;
    library: Code_Directive_Library;
    library.library_flags |= .LINK_ALWAYS;
    call: Code_Procedure_Call;
    call.flags |= .IS_MODULE_PARAMETERS;
    assert(call.context_modification == null && type_of(call.context_modification.modification_expressions) == [] *Code_Node);
    poke: Code_Directive_Poke_Name;

    assert(poke.module_struct == null);
    binary: Code_Binary_Operator;
    binary.flags |= .SHIFT_MARKED_AS_SMALL;
    print("% % % % %\n", import.import_type, import.flags, library.library_flags, call.flags, binary.flags);

    print("% % % %\n",
        value_of(Code_Node.Node_Flags, "IS_PARENTHESIZED"),
        value_of(Code_Node.Node_Flags, "STATEMENT_IS_DEFERRED"),
        value_of(Code_Node.Node_Flags, "NO_ARRAY_BOUNDS_CHECK"),
        value_of(type_of(Code_Ident.flags), "IS_RHS_OF_DOT_DEREFERENCE"));
    print("% % % %\n",
        value_of(Procedure_Flags, "COMPILE_TIME_ONLY"),
        value_of(Procedure_Flags, "DEBUG_DUMP"),
        value_of(Procedure_Flags, "TYPE_ONLY"),
        value_of(Procedure_Flags, "QUICK_IN_BLOCK_FORM"));
    print("% % %\n",
        value_of(type_of(Code_Declaration.flags), "ELSEWHERE"),
        value_of(type_of(Code_Directive_Run.flags), "STALLABLE"),
        value_of(type_of(Code_Cast.cast_flags), "VERY_FORCE"));
}

// Cites: [@evocn/graphics, modules/ctags/module.jai:66], [@acoto87/jai-modules, meta/module.jai:140], [@electro593/just-an-idea, server/src/modules/Ast_Visitor.jai:294]
//= stdout
//| IS_PARENTHESIZED COMPILE_TIME_ONLY | SYNTACTICALLY_MARKED_AS_COMPILE_TIME TYPE_ONLY
//| CODE_OF INITIALIZER_OF
//| PATH_TO_DIRECTORY UNSHARED LINK_ALWAYS IS_MODULE_PARAMETERS SHIFT_MARKED_AS_SMALL
//| 16 8 2 2
//| 2 16 64 2048
//| 262144 2 256
