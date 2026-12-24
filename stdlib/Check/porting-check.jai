#import "internal/developer-tools/porting-check-options";

// Returns whether the checks skip `node`: always for a null node, and for code from an imported module
// when `options.skip_imports` is set.
// Sources: [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 1:37:03], [@jblow-stream-delivering-value-people, 1:21:52], [@jblow-stream-2020-12-03-programming-compiler-bugs-then-maybe-game, 3:45:09]
should_skip :: (node: *Code_Node, options: Porting_Check_Options) -> bool {
    if !node return true;
    if !options.skip_imports || !node.enclosing_load || !node.enclosing_load.enclosing_import return false;
    return node.enclosing_load.enclosing_import.module_type != .MAIN_PROGRAM;
}

// Returns whether the type of `node` is a fixed-size array. A null node gives false.
// Sources: [@jblow-stream-delivering-value-people, 1:21:36]
is_of_fixed_array_type :: (node: *Code_Node) -> bool {
    if !node return false;
    type := porting_base_type(node.type);
    return type != null && type.type == .ARRAY && (cast(*Type_Info_Array) type).array_type == .FIXED;
}

// Reports porting mistakes in the procedure bodies of a `.TYPECHECKED` message: a fixed array used as a
// pointer in an assignment or a call, and two small integers added without an intermediate cast.
// `options` turns each check on or off.
//
// Other message kinds are ignored. A second overload checks one typechecked procedure body.
// Sources: [@jblow-stream-2021-03-22-metaprogram-stuff, 0:22:06], [@jblow-stream-delivering-value-people, 1:27:33], [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one, 0:41:43]
check_c_porting :: (message: *Message, options: Porting_Check_Options) {
    if !message || message.kind != .TYPECHECKED return;
    for tc: (cast(*Message_Typechecked) message).procedure_bodies check_c_porting(tc, options);
}

// Checks one typechecked procedure body with `options`.
// Sources: [@jblow-stream-2021-03-22-metaprogram-stuff, 0:22:06], [@jblow-stream-delivering-value-people, 1:27:33], [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one, 0:41:43]
check_c_porting :: (tc: Typechecked(Code_Procedure_Body), options: Porting_Check_Options) {
    for node: tc.subexpressions {
        if should_skip(node, options) continue;

        if node.kind == .BINARY_OPERATOR {
            binary := cast(*Code_Binary_Operator) node;
            if options.arrays_in_assignments && binary.operator_type == cast(Operator_Type) #char "=" {
                if porting_pointer(binary.left) && porting_implicit_array(binary.right) porting_error(node, "fixed array used as a pointer in assignment");
            }

            if options.small_integer_sums && binary.operator_type == cast(Operator_Type) #char "+" {
                // Inspect operand types: an explicit intermediate cast widens an
                // operand before addition. The result node need not be typed to
                // recognize an addition that still has two small operands. A literal
                // operand has a known value, so `x + 1` is not a sum of two unknowns,
                // and an explicit cast that widens its operand is the intermediate cast.
                if porting_small_integer(binary.left) && porting_small_integer(binary.right)
                    && !porting_known_or_widened(binary.left) && !porting_known_or_widened(binary.right)
                    porting_error(node, "small integer addition requires an explicit intermediate integer cast for C promotion semantics");
            }
        }

        if options.arrays_in_calls && node.kind == .PROCEDURE_CALL {
            call := cast(*Code_Procedure_Call) node;
            if !call.resolved_procedure_expression continue;

            type := porting_base_type(call.resolved_procedure_expression.type);
            if !type || type.type != .PROCEDURE continue;

            procedure := cast(*Type_Info_Procedure) type;

            for argument, index: call.arguments_sorted {
                if index >= procedure.argument_types.count break;
                expected := porting_base_type(procedure.argument_types[index]);
                if expected && expected.type == .POINTER && porting_implicit_array(argument)
                    porting_error(argument, "fixed array used as a pointer in a procedure call");
            }
        }
    }
}

// The plugin's `message` callback. For messages of the plugin's own workspace it runs [check_c_porting]
// with the default options and, when `CHECK_BINDINGS` is on, [verify_elsewhere_binding] on every
// procedure header of a `.TYPECHECKED` message.
// Sources: [@jblow-stream-2022-07-18-line-must-be-drawn-here, 0:34:01], [@petengine/petengine, build/build.jai:189], [@lucasmeijer/once-campfire-jai, build.jai:135]
do_error_checking :: (p: *Metaprogram_Plugin, message: *Message) {
    if p && message && message.workspace != p.workspace return;

    check_c_porting(message, Porting_Check_Options.{});

    #if CHECK_BINDINGS {
        if !message || message.kind != .TYPECHECKED return;

        options := get_build_options(message.workspace);

        defer array_free(options.import_path);
        for header: (cast(*Message_Typechecked) message).procedure_headers
            verify_elsewhere_binding(header.expression, options.os_target, options.cpu_target);
    }
}

#scope_file
#import "Basic";
#import "Compiler";

porting_base_type :: (type: *Type_Info) -> *Type_Info {
    while type && type.type == .VARIANT type = (cast(*Type_Info_Variant) type).variant_of;
    return type;
}

porting_pointer :: (node: *Code_Node) -> bool {
    if !node return false;
    type := porting_base_type(node.type);
    return type != null && type.type == .POINTER;
}

porting_small_integer :: (node: *Code_Node) -> bool {
    if !node return false;
    type := porting_base_type(node.type);
    return type != null && type.type == .INTEGER && type.runtime_size > 0 && type.runtime_size < 4;
}

// Whether `node` is a literal, or an explicit cast of a literal or of a smaller integer: an operand whose value is known
// or that the program already widened.
porting_known_or_widened :: (node: *Code_Node) -> bool {
    if node.kind == .LITERAL return true;
    if node.kind != .CAST return false;

    cast_node := cast(*Code_Cast) node;
    if (cast_node.cast_flags & .IS_IMPLICIT) != 0 || !cast_node.expression return false;
    if cast_node.expression.kind == .LITERAL return true;

    from := porting_base_type(cast_node.expression.type);
    to := porting_base_type(node.type);

    return from != null && to != null && from.type == .INTEGER && to.runtime_size > from.runtime_size;
}

// The type `node` has before any implicit conversion, or null where the node doesn't say.
porting_declared_type :: (node: *Code_Node) -> *Type_Info {
    if node.kind == .IDENT {
        declaration := (cast(*Code_Ident) node).resolved_declaration;
        return ifx declaration then porting_base_type(declaration.type) else null;
    }

    if node.kind == .PROCEDURE_CALL {
        callee := (cast(*Code_Procedure_Call) node).resolved_procedure_expression;
        type := ifx callee then porting_base_type(callee.type) else null;

        if !type || type.type != .PROCEDURE return null;

        returns := (cast(*Type_Info_Procedure) type).return_types;

        return ifx returns.count > 0 then porting_base_type(returns[0]) else null;
    }

    if node.kind != .BINARY_OPERATOR return null;

    binary := cast(*Code_Binary_Operator) node;
    owner := porting_base_type(binary.left.type);

    if !owner return null;

    if binary.operator_type == .ARRAY_SUBSCRIPT {
        if owner.type != .ARRAY return null;
        return porting_base_type((cast(*Type_Info_Array) owner).element_type);
    }

    if binary.operator_type != cast(Operator_Type) #char "." || binary.right.kind != .IDENT return null;
    if owner.type == .POINTER owner = porting_base_type((cast(*Type_Info_Pointer) owner).pointer_to);
    if !owner || owner.type != .STRUCT return null;

    return porting_member_type(cast(*Type_Info_Struct) owner, (cast(*Code_Ident) binary.right).name);
}

// The type of the member `name`, also looking through `using` and unnamed members.
porting_member_type :: (info: *Type_Info_Struct, name: string) -> *Type_Info {
    for info.members {
        if it.name == name return porting_base_type(it.type);
        if !(it.flags & .USING) && it.name continue;

        inner := porting_base_type(it.type);
        if !inner || inner.type != .STRUCT continue;

        found := porting_member_type(cast(*Type_Info_Struct) inner, name);
        if found return found;
    }

    return null;
}

porting_implicit_array :: (node: *Code_Node) -> bool {
    if !node return false;
    if is_of_fixed_array_type(node) return true;

    // A converted array carries the pointer type itself, with no cast around it, so compare with the type it
    // was declared as.
    if porting_pointer(node) {
        declared := porting_declared_type(node);
        if declared && declared.type == .ARRAY && (cast(*Type_Info_Array) declared).array_type == .FIXED return true;
    }

    if node.kind != .CAST return false;

    cast_node := cast(*Code_Cast) node;

    return (cast_node.cast_flags & .IS_IMPLICIT) != 0 && is_of_fixed_array_type(cast_node.expression);
}

porting_error :: (node: *Code_Node, text: string) {
    loc: Source_Code_Location;

    if node && node.enclosing_load {
        loc.fully_pathed_filename = node.enclosing_load.fully_pathed_filename;
        loc.line_number = node.l0;
        loc.character_number = node.c0;
    }

    compiler_report(tprint("Check: %", text), loc = loc, mode = .ERROR_CONTINUABLE);
}
