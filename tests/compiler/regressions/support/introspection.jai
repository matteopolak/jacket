// Builds a program from a string and keeps the syntax trees of its own code, for the introspection
// tests to query. Trees the compiler hands to a metaprogram stay valid (workspaces.md, "Threads and
// memory"), so they are read after the build.
Program :: struct {
    ok: bool;
    bodies: [..] Typechecked(Code_Procedure_Body);
    headers: [..] Typechecked(Code_Procedure_Header);
    declarations: [..] Typechecked(Code_Declaration);
    structs: [..] Typechecked(Code_Struct);
}

// Whether `node` was read from the added string and not from a module.
from_the_string :: (node: *Code_Node) -> bool {
    return node.enclosing_load && node.enclosing_load.from_a_string;
}

build_and_collect :: (name: string, source: string) -> Program {
    w := compiler_create_workspace(name);
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, w);
    compiler_begin_intercept(w);
    add_build_string(source, w);
    program: Program;

    while true {
        message := compiler_wait_for_message();

        if message.kind == .COMPLETE {
            program.ok = (cast(*Message_Complete) message).error_code == .NONE;
            break;
        }

        if message.kind != .TYPECHECKED continue;

        typechecked := cast(*Message_Typechecked) message;

        for typechecked.procedure_bodies if from_the_string(it.expression) array_add(*program.bodies, it);
        for typechecked.procedure_headers if from_the_string(it.expression) array_add(*program.headers, it);
        for typechecked.declarations if from_the_string(it.expression) array_add(*program.declarations, it);
        for typechecked.structs if from_the_string(it.expression) array_add(*program.structs, it);
    }

    compiler_end_intercept(w);

    return program;
}

body_named :: (program: Program, name: string) -> Typechecked(Code_Procedure_Body) {
    for program.bodies if it.expression.header.name == name return it;

    assert(false, "no body named %", name);

    return .{};
}

declaration_named :: (program: Program, name: string) -> *Code_Declaration {
    for program.declarations if it.expression.name == name return it.expression;

    assert(false, "no declaration named %", name);

    return null;
}

struct_named :: (program: Program, name: string) -> *Code_Struct {
    for program.structs {
        if it.expression.defined_type && it.expression.defined_type.name == name return it.expression;
    }

    assert(false, "no struct named %", name);

    return null;
}

// The declaration of the local `name`, wherever in the body it is.
local_named :: (body: Typechecked(Code_Procedure_Body), name: string) -> *Code_Declaration {
    for body.subexpressions {
        if it.kind != .DECLARATION continue;

        declaration := cast(*Code_Declaration) it;

        if declaration.name == name return declaration;
    }

    assert(false, "no local named %", name);

    return null;
}

// Every node of `kind` in the body, in the order the message lists them.
nodes_of_kind :: (body: Typechecked(Code_Procedure_Body), kind: Code_Node.Kind) -> [..] *Code_Node {
    found: [..] *Code_Node;

    for body.subexpressions if it.kind == kind array_add(*found, it);

    return found;
}

type_text :: (type: *Type_Info) -> string {
    if !type return "(no type)";

    builder: String_Builder;

    print_type_to_builder(*builder, type);

    return builder_to_string(*builder);
}

notes_text :: (notes: [] *Code_Note) -> string {
    builder: String_Builder;

    for notes {
        if it_index append(*builder, ",");

        append(*builder, it.text);
    }

    return builder_to_string(*builder);
}
