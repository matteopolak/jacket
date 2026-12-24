#load "../../Bindings_Generator/declaration-emission.jai";
#load "binding-canonical-cpp-bridge.jai";

#scope_module
#import "Basic";

BE_Traversal :: #import "internal/developer-tools/emission-state";

binding_declaration :: (builder: *String_Builder, declaration: *Declaration, scope: *Declaration, flags: Print_Decl_Flags, alignment: int, existing: *[..] *Declaration, explicit_alignment: int) -> bool {
    generator := gp_current_generator();
    if !generator return false;

    conditional := declaration.size_condition_type != null;
    if conditional {
        append_indentation(builder);
        append(builder, "#if size_of(");
        print_type_to_builder(builder, declaration.size_condition_type, scope);
        append(builder, ") == 0 {\n");
        generator.tab_depth += 1;
    }

    defer if conditional generator.tab_depth -= 1;
    ge_set_comment_subject(declaration.name);
    comment := declaration.comment;
    if declaration.kind == .FUNCTION comment = ge_with_parameter_comments(comment, cast(*Function) declaration);

    append_prefix_comment(builder, comment, false);
    ge_set_comment_subject("");
    if !(flags & .NO_INDENT) append_indentation(builder);

    if declaration.kind == .FUNCTION print_function(builder, cast(*Function) declaration, scope, declaration.foreign_name);
    else if declaration.kind == .ENUM print_enum(builder, cast(*Enum) declaration);
    else if declaration.kind == .TYPEDEF print_typedef(builder, cast(*Typedef) declaration);
    else if declaration.kind == .STRUCT {
        // The methods of a category or class extension are written in its class.
        category := cast(*Struct) declaration;
        merged := (category.flags & .OBJC_CATEGORY) != 0 && category.parent != null && (category.parent.decl_flags & .OMIT_FROM_OUTPUT) == 0;

        if !merged print_struct(builder, category, existing, explicit_alignment);
    } else if declaration.kind == .NAMESPACE print_namespace(builder, cast(*Namespace) declaration);
    else if declaration.kind == .MACRO_DEFINITION {
        if !declaration.expression || declaration.expression.kind != .LITERAL return false;

        literal := cast(*Literal) declaration.expression;

        if literal.literal_kind != .MACRO {
            // An evaluated constant standing in for an inexpressible spelling.
            if declaration.macro_value_result != .KEEP || !declaration.type return false;

            print_to_builder(builder, "% :: ", declaration.output_name);
            // An integer that fits in 63 bits is untyped, so it converts to any integer type as in C, unless it is
            // unsigned with its type's top bit set: that value needs the type's width, and its bits read best in hexadecimal.
            if gme_unsigned_top_bit(literal, declaration.type) print_literal_to_builder(builder, literal, declaration.type, scope, print_integers_as_hex = true);
            else if literal.literal_kind == .INTEGER print_to_builder(builder, "%", literal.int_value);
            else if literal.literal_kind == .UNSIGNED_INTEGER && literal.uint_value <= 0x7fffffffffffffff print_to_builder(builder, "%", literal.uint_value);
            else print_literal_to_builder(builder, literal, declaration.type, scope);

            append(builder, ";");
        } else {
            if declaration.macro_value_result == .NEEDS_CHECKING check_macro_value(declaration);
            if declaration.macro_value_result != .KEEP return false;

            text := string_from_macro_value(literal.macro_value, name = declaration.name);

            defer free(text);
            if !text return false;

            print_to_builder(builder, "% :: %;", declaration.output_name, text);
        }

        append_postfix_comment(builder, declaration.comment);
        append(builder, "\n");
    } else if declaration.kind == .BITFIELD {
        group := cast(*Bitfield) declaration;

        if group.flags & .LAYOUT_UNIT {
            if group.flags & .GENERATE_HELPERS && !array_find(generator.pending_bitfields, group) {
                session := context._bindings_generator_session;
                if session Generator_Session.append_owned(session, *generator.pending_bitfields, group);
                else array_add(*generator.pending_bitfields, group);
            }

            if !binding_bitfield_unit(builder, group, scope, flags, alignment, explicit_alignment) return false;
        } else {
            unwrapped := maybe_unwrap_bitfield_declaration(declaration);

            if unwrapped != declaration return binding_declaration(builder, unwrapped, scope, flags | .NO_INDENT, alignment, existing, explicit_alignment);

            if group.flags & .GENERATE_HELPERS && !array_find(generator.pending_bitfields, group) {
                session := context._bindings_generator_session;
                if session Generator_Session.append_owned(session, *generator.pending_bitfields, group);
                else array_add(*generator.pending_bitfields, group);
            }

            if !binding_ordinary_declaration(builder, declaration, scope, flags, alignment, explicit_alignment) return false;
        }
    } else if declaration.kind == .DECLARATION {
        if !binding_ordinary_declaration(builder, declaration, scope, flags, alignment, explicit_alignment) return false;
    } else {
        log_error("Bindings_Generator: unsupported declaration kind %\n", declaration.kind);
        return false;
    }

    if conditional {
        for 0..generator.tab_depth - 2 append(builder, TAB_STRING);
        append(builder, "}\n");
    }

    return !builder.failed;
}

binding_ordinary_declaration :: (builder: *String_Builder, declaration: *Declaration, scope: *Declaration, flags: Print_Decl_Flags, alignment: int, explicit_alignment: int) -> bool {
    if !declaration.type || !looks_like_valid_identifier(declaration.output_name) return false;

    type := declaration.type;

    if declaration.decl_flags & .POINTER_TO_VALUE && !(flags & .KEEP_POINTER_TO_VALUE) {
        type = find_underlying_type(type);
        if !type || !type.pointer_to return false;
        type = type.pointer_to;
    }

    if !binding_value_type_supported(type) {
        log_error("Bindings_Generator: incomplete native record cannot be emitted by value\n");
        return false;
    }

    place := ifx scope && scope.kind == .STRUCT then gm_overlay_place(cast(*Struct) scope, declaration) else null;

    if place print_to_builder(builder, "#overlay (%) ", place.output_name);
    if declaration.decl_flags & .QUALIFIER_AS append(builder, "#as ");

    if declaration.decl_flags & .QUALIFIER_USING {
        append(builder, "using");
        if declaration.using_except.count print_to_builder(builder, ",except(%)", declaration.using_except);
        append(builder, " ");
    }

    append(builder, declaration.output_name);
    for 0..alignment - declaration.output_name.count - 1 append(builder, " ");

    initializer := declaration.expression != null && !(flags & .NO_ARGUMENT_DEFAULTS);
    inferred := initializer && can_omit_type(declaration, flags, type);
    constant := (declaration.decl_flags & .IS_CONST) != 0 && !(flags & .IN_FUNCTION_ARGS);

    if inferred append(builder, ifx constant then " :: " else " := ");
    else {
        append(builder, ": ");
        if type.type_of_function && scope && scope.kind == .STRUCT && (cast(*Struct) scope).flags & .IS_VTABLE append(builder, "#type ");
        print_type_to_builder(builder, type, scope, flags, null);
        if initializer append(builder, ifx constant then " : " else " = ");
    }

    if initializer {
        value: String_Builder;

        defer free_buffers(*value);
        // A zero default of a pointer is written `null`, as in a function type.
        normalized := declaration.*;

        maybe_convert_expression_zero_to_null(*normalized);

        defer if normalized.expression != declaration.expression free(normalized.expression);
        enum_printed := print_expression_to_builder(*value, normalized.expression, type, scope);

        if value.failed return false;

        text := builder_to_string(*value);

        defer free(text);

        if declaration.decl_flags & .NEEDS_DEFAULT_ARGUMENT_CAST && !enum_printed {
            append(builder, "cast(");
            print_type_to_builder(builder, type, scope, flags, null);
            print_to_builder(builder, ") (%)", text);
        } else append(builder, text);
    }

    if declaration.foreign_name && (!initializer || constant) {
        append(builder, " ");
        append_elsewhere(builder, declaration, declaration.output_name, declaration.foreign_name);
    }

    field_alignment := ifx explicit_alignment > 0 then explicit_alignment else declaration.explicit_field_alignment;
    // Basic's wide integers are limb records. Their Jai natural alignment can
    // differ from the SDK integer they represent, so retain that native field
    // alignment explicitly rather than relying on the replacement type layout.
    if field_alignment == 0 && declaration.field_alignment > 0 && scope && scope.kind == .STRUCT {
        base := strip_type(type, typedefs = true, enums = true);
        if binding_wide_integer_type(base) {
            natural := ifx base.number_flags & .SIGNED then align_of(S128) else align_of(U128);
            if declaration.field_alignment != natural field_alignment = declaration.field_alignment;
        }
    }

    if field_alignment == 0 && declaration.field_alignment > 0 && scope && scope.kind == .STRUCT && gm_is_extended_float_storage(type) {
        field_alignment = declaration.field_alignment;
    }

    if field_alignment > 0 print_to_builder(builder, " #align %", field_alignment);
    if declaration.bitfield_width > 0 print_to_builder(builder, " /* % bits */", declaration.bitfield_width);

    if !(flags & .NO_SEMICOLON) {
        append(builder, ";");
        append_postfix_comment(builder, declaration.comment);
        append(builder, "\n");
    }

    return !builder.failed;
}

binding_function :: (builder: *String_Builder, function: *Function, scope: *Declaration, foreign_name: string) -> bool {
    if !binding_function_declaration(builder, function, scope, foreign_name) return false;

    return binding_string_pair_overload(builder, function, scope);
}

// Whether `type` is a pointer to `const` characters.
binding_is_text_pointer :: (type: *CType) -> bool {
    pointer := find_underlying_type(type);
    if !pointer || !pointer.pointer_to || (pointer.flags & .REFERENCE) return false;
    if !(pointer.pointer_to.flags & .CONST) return false;

    character := strip_type(pointer.pointer_to, typedefs = true);

    return character != null && character.number_flags != 0 && !(character.number_flags & .FLOAT) && character.size == 1;
}

// The index of the first of two adjacent arguments that give a text as its bounds, `text_begin` and `text_end` or `text` and
// `text_end`, both pointers to `const` characters; -1 when there are none. `base` is the name of the text.
binding_text_pair :: (arguments: [] *Declaration) -> index: s64, base: string {
    if arguments.count < 2 return -1, "";

    for 0..arguments.count - 2 {
        first, second := arguments[it], arguments[it + 1];
        if !first || !second || !binding_is_text_pointer(first.type) || !binding_is_text_pointer(second.type) continue;

        base := first.output_name;
        if ends_with(base, "_begin") base = slice(base, 0, base.count - "_begin".count);

        if base.count && second.output_name == tprint("%_end", base) return it, base;
    }

    return -1, "";
}

// With the options' `string_pair_overloads`, writes after `function` a procedure of the same name that takes the text of a
// pair of pointers as a `string` and passes the bounds of the string.
binding_string_pair_overload :: (builder: *String_Builder, function: *Function, scope: *Declaration) -> bool {
    options := gp_current_options();
    if !options || !options.string_pair_overloads || !options.get_func_args_for_printing return true;

    type := function.type.type_of_function;
    if type.flags & (.OBJC_METHOD | .OBJC_CLASS_METHOD | .VARIADIC) || function.flags & .VIRTUAL || function.decl_flags & .NEEDS_PRINTF_WRAPPER return true;

    mode := ifx function.decl_flags & .NEEDS_ARGUMENT_WRAPPER then Arg_Print_Mode.OUTER_WRAPPER else .FOREIGN_FUNC_DECLARATION;
    arguments: [..] *Declaration;

    defer array_free(arguments);
    if !binding_copy_argument_view(options.get_func_args_for_printing(function, type, mode), *arguments) return false;

    pair, base := binding_text_pair(arguments);
    if pair < 0 return true;

    print_to_builder(builder, "% :: (", function.output_name);

    written := false;

    for argument, index: arguments {
        if index == pair + 1 continue;
        if written append(builder, ", ");

        written = true;
        exposed := argument.*;

        // A default of `0` for a pointer is `null`.
        if exposed.expression maybe_convert_expression_zero_to_null(*exposed);

        defer if exposed.expression != argument.expression free(exposed.expression);

        if index == pair {
            exposed.output_name = base;
            exposed.type = gp_current_generator().type_def_jai_string;
            exposed.expression = null;
            exposed.decl_flags &= ~Declaration_Flags.POINTER_TO_VALUE;
        } else {
            underlying := find_underlying_type(exposed.type);

            if underlying && (underlying.flags & .REFERENCE) != 0 && underlying.pointer_to && (underlying.pointer_to.flags & .CONST) != 0 exposed.decl_flags |= .POINTER_TO_VALUE;
        }

        if !binding_ordinary_declaration(builder, *exposed, scope, .IN_FUNCTION_ARGS | .NO_SEMICOLON | .NO_INDENT, 0, 0) return false;
    }

    append(builder, ") -> ");
    print_type_to_builder(builder, type.return_type, scope, .IN_FUNCTION_RETURN);
    append(builder, " {\n ");
    if !is_void_type(type.return_type) append(builder, "return ");

    print_to_builder(builder, "%(", function.output_name);

    written = false;

    for argument, index: arguments {
        if index == pair + 1 continue;
        if written append(builder, ", ");

        written = true;

        if index == pair print_to_builder(builder, "%.data, %.data + %.count", base, base, base);
        else append(builder, argument.output_name);
    }

    append(builder, ");\n}\n");

    return !builder.failed;
}

// Whether a by-value `type` crosses a wrapper as a pointer to the value.
binding_passed_by_address :: (type: *CType) -> bool {
    value := strip_type(type, typedefs = true);
    if !value || value.pointer_to return false;

    return value.type_of_struct != null || (value.flags & .VECTOR) != 0;
}

// A function that passes a value `#foreign` cannot: the symbol is a C++ wrapper that takes pointers, and the procedure
// of the function's name passes them. See `binding_value_wrappers`.
binding_value_wrapper :: (builder: *String_Builder, function: *Function, scope: *Declaration) -> bool {
    type := function.type.type_of_function;
    options := gp_current_options();

    if !options || !options.get_func_args_for_printing return false;

    outer: [..] *Declaration;

    defer array_free(outer);
    if !binding_copy_argument_view(options.get_func_args_for_printing(function, type, .OUTER_WRAPPER), *outer) return false;

    by_address := binding_passed_by_address(type.return_type);
    label := gm_value_wrapper_symbol(function);
    pointers: [..] Declaration;
    pointer_types: [..] CType;

    defer array_free(pointers);
    defer array_free(pointer_types);
    array_reserve(*pointers, outer.count + 1);
    array_reserve(*pointer_types, outer.count + 1);

    address_of :: (value: *CType, pointers: *[..] Declaration, types: *[..] CType, name: string) -> *Declaration {
        array_add(types, .{ pointer_to = value, size = gp_current_generator().pointer_size, alignment = gp_current_generator().pointer_size });
        array_add(pointers, .{ kind = .DECLARATION, name = name, output_name = name, type = *(types.*)[types.count - 1] });

        return *(pointers.*)[pointers.count - 1];
    }

    print_to_builder(builder, "% :: (", label);

    written := false;
    result_name := "result__";

    for argument: outer if argument.output_name == result_name result_name = "result__2";

    if by_address {
        result := address_of(type.return_type, *pointers, *pointer_types, result_name);
        if !binding_ordinary_declaration(builder, result, scope, .IN_FUNCTION_ARGS | .NO_SEMICOLON | .NO_INDENT, 0, 0) return false;
        written = true;
    }

    for argument: outer {
        if written append(builder, ", ");

        written = true;

        exposed := argument.*;
        exposed.expression = null;

        passed := *exposed;
        if binding_passed_by_address(argument.type) passed = address_of(argument.type, *pointers, *pointer_types, argument.output_name);

        if !binding_ordinary_declaration(builder, passed, scope, .IN_FUNCTION_ARGS | .NO_SEMICOLON | .NO_INDENT, 0, 0) return false;
    }

    void := is_void_type(type.return_type);

    append(builder, ")");

    if !by_address && !void {
        append(builder, " -> ");
        print_type_to_builder(builder, type.return_type, scope, .IN_FUNCTION_RETURN);
    }

    append(builder, " #c_call ");
    append_elsewhere(builder, cast(*Declaration) function, label, label);
    append(builder, ";\n");

    print_to_builder(builder, "% :: (", function.output_name);

    for argument, index: outer {
        if index append(builder, ", ");

        exposed := argument.*;
        underlying := find_underlying_type(exposed.type);

        if underlying && (underlying.flags & .REFERENCE) != 0 && underlying.pointer_to && (underlying.pointer_to.flags & .CONST) != 0 exposed.decl_flags |= .POINTER_TO_VALUE;

        if !binding_ordinary_declaration(builder, *exposed, scope, .IN_FUNCTION_ARGS | .NO_SEMICOLON | .NO_INDENT, 0, 0) return false;
    }

    append(builder, ")");

    if !void {
        append(builder, " -> ");
        print_type_to_builder(builder, type.return_type, scope, .IN_FUNCTION_RETURN);
    }

    append(builder, " #c_call {\n");

    if by_address {
        print_to_builder(builder, " %: ", result_name);
        print_type_to_builder(builder, type.return_type, scope, .IN_FUNCTION_RETURN);
        append(builder, " = ---;\n");
    }

    append(builder, ifx !void && !by_address then " return " else " ");
    print_to_builder(builder, "%(", label);
    if by_address print_to_builder(builder, "*%", result_name);

    for argument, index: outer {
        if index || by_address append(builder, ", ");

        underlying := find_underlying_type(argument.type);
        const_reference := underlying && (underlying.flags & .REFERENCE) != 0 && underlying.pointer_to && (underlying.pointer_to.flags & .CONST) != 0;

        if const_reference || (argument.decl_flags & .POINTER_TO_VALUE) != 0 || binding_passed_by_address(argument.type) append(builder, "*");

        append(builder, argument.output_name);
    }

    append(builder, ");\n");
    if by_address print_to_builder(builder, " return %;\n", result_name);

    append(builder, "}\n");

    return !builder.failed;
}

binding_function_declaration :: (builder: *String_Builder, function: *Function, scope: *Declaration, foreign_name: string) -> bool {
    if !looks_like_valid_identifier(function.output_name) return false;

    if gm_needs_value_wrapper(function) {
        // A function that no wrapper can be written for was left out; a virtual method stays in the table.
        if !function.library || function.decl_flags & (.PRIVATE | .PROTECTED) || gm_value_wrapper_refusal(function) return true;

        return binding_value_wrapper(builder, function, scope);
    }

    if function.flags & .VIRTUAL && !binding_prints_virtual_function(function) return true;

    type := function.type.type_of_function;
    if type.flags & (.OBJC_METHOD | .OBJC_CLASS_METHOD) {
        return binding_objc_function(builder, function, scope);
    }

    formatting := (function.decl_flags & .NEEDS_PRINTF_WRAPPER) != 0;
    // The C function takes the format itself, rather than a bridge taking the formatted text.
    direct := formatting && (function.decl_flags & .PRINTF_TO_C_FUNCTION) != 0;
    wrapper := formatting || (function.decl_flags & .NEEDS_ARGUMENT_WRAPPER) != 0;

    if wrapper && !formatting && (type.flags & .VARIADIC) != 0 {
        log_error("Bindings_Generator: cannot automatically wrap non-formatting variadic arguments\n");
        return false;
    }

    foreign_label := function.output_name;
    if function.flags & .VIRTUAL foreign_label = tprint("virtual_%", foreign_label);
    if formatting foreign_label = tprint("%_CFormat", foreign_label);

    if !wrapper {
        print_to_builder(builder, "% :: ", foreign_label);
        print_function_type_to_builder(builder, type, scope, function);
        append(builder, " ");
        append_elsewhere(builder, cast(*Declaration) function, foreign_label, foreign_name);
        append(builder, ";\n");

        return !builder.failed;
    }

    options := gp_current_options();
    if !options || !options.get_func_args_for_printing return false;

    foreign_args, outer, inner: [..] *Declaration;

    defer array_free(foreign_args);
    defer array_free(outer);
    defer array_free(inner);
    // Callbacks can reuse their slice storage on the next invocation. Preserve
    // each selected pointer sequence before requesting another printing mode.
    if !binding_copy_argument_view(options.get_func_args_for_printing(function, type, .FOREIGN_FUNC_DECLARATION), *foreign_args) return false;
    if !binding_copy_argument_view(options.get_func_args_for_printing(function, type, .OUTER_WRAPPER), *outer) return false;
    if !binding_copy_argument_view(options.get_func_args_for_printing(function, type, .INNER_WRAPPER_CALL), *inner) return false;
    if formatting && (!outer.count || inner.count != foreign_args.count || inner.count < 1 || inner[inner.count - 1].output_name != outer[outer.count - 1].output_name) return false;

    foreign_type := type.*;
    foreign_type.arguments.count = foreign_args.count;
    foreign_type.arguments.data = foreign_args.data;
    transformed: [..] *Declaration;

    defer array_free(transformed);
    count_decl, data_decl: Declaration;
    data_type: CType;

    if formatting && !direct {
        for index: 0..foreign_args.count - 2 array_add(*transformed, foreign_args[index]);

        count_decl.kind = .DECLARATION;
        count_decl.output_name = "message_count";
        count_decl.type = gp_current_generator().type_def_s64;
        data_type.pointer_to = gp_current_generator().type_def_char;
        data_type.size = gp_current_generator().pointer_size;
        data_type.alignment = data_type.size;
        data_decl.kind = .DECLARATION;
        data_decl.output_name = "message_data";
        data_decl.type = *data_type;
        avoid_name_clash(*transformed, *count_decl, false);
        avoid_name_clash(*transformed, *data_decl, false);
        foreign_type.arguments.count = transformed.count;
        foreign_type.arguments.data = transformed.data;
        foreign_type.flags &= ~Function_Type.Flags.VARIADIC;
    }

    print_to_builder(builder, "% :: ", foreign_label);
    if !jai_model_function(builder, *foreign_type, scope, .NO_ARGUMENT_DEFAULTS | .KEEP_POINTER_TO_VALUE, 0) return false;

    append_calling_convention_directives(builder, *foreign_type, false);
    append(builder, " ");
    append_elsewhere(builder, cast(*Declaration) function, foreign_label, foreign_name);
    append(builder, ";\n");
    print_to_builder(builder, "% :: (", function.output_name);

    for argument, index: outer {
        if index append(builder, ", ");

        exposed := argument.*;
        underlying := find_underlying_type(exposed.type);

        if underlying && (underlying.flags & .REFERENCE) != 0 && underlying.pointer_to && (underlying.pointer_to.flags & .CONST) != 0 exposed.decl_flags |= .POINTER_TO_VALUE;

        if formatting && index == outer.count - 1 {
            exposed.type = gp_current_generator().type_def_jai_string;
            exposed.expression = null;
            exposed.decl_flags &= ~Declaration_Flags.POINTER_TO_VALUE;
        }

        if !binding_ordinary_declaration(builder, *exposed, scope, .IN_FUNCTION_ARGS | .NO_SEMICOLON | .NO_INDENT, 0, 0) return false;
    }

    if formatting append(builder, ", __args: ..Any");

    append(builder, ") -> ");
    print_type_to_builder(builder, type.return_type, scope, .IN_FUNCTION_RETURN);
    append(builder, " {\n");

    if formatting {
        print_to_builder(builder, " message := sprint(%, ..__args);\n defer free(message);\n", outer[outer.count - 1].output_name);
        gp_current_generator().generated_printf_wrapper = true;
    }

    if !is_void_type(type.return_type) append(builder, " return ");
    else append(builder, " ");

    print_to_builder(builder, "%(", foreign_label);
    limit := inner.count - ifx formatting then 1 else 0;
    for index: 0..limit - 1 {
        if index append(builder, ", ");

        argument := inner[index];
        named := false;

        for exposed: outer if exposed.output_name == argument.output_name named = true;
        if !named return false;

        underlying := find_underlying_type(argument.type);
        address := (argument.decl_flags & .POINTER_TO_VALUE) != 0 || (underlying && (underlying.flags & .REFERENCE) != 0 && underlying.pointer_to && (underlying.pointer_to.flags & .CONST) != 0);

        if address append(builder, "*");

        append(builder, argument.output_name);
    }

    if direct {
        if limit append(builder, ", ");
        append(builder, "\"%.*s\", cast(s32) message.count, message.data");
    } else if formatting {
        if limit append(builder, ", ");
        append(builder, "message.count, cast(");
        print_type_to_builder(builder, *data_type, scope);
        append(builder, ") message.data");
    }

    append(builder, ");\n}\n");

    return !builder.failed;
}

binding_objc_local_name :: (arguments: [] *Declaration, prefix: string) -> string {
    for index: 0..arguments.count {
        candidate := sprint("%_%", prefix, index);
        occupied := false;

        for argument: arguments if argument.output_name == candidate occupied = true;
        if !occupied return candidate;

        free(candidate);
    }

    assert(false, "Bindings_Generator: finite argument name set must leave a fresh local");

    return "";
}

binding_objc_function :: (builder: *String_Builder, function: *Function, scope: *Declaration) -> bool {
    signature := function.type.type_of_function;
    generator := gp_current_generator();
    class_method := (signature.flags & .OBJC_CLASS_METHOD) != 0;
    first_argument := ifx class_method then 0 else 1;

    // An instance method takes its receiver as the first argument; a class method is sent to the class object, found by name.
    owner := scope;

    if owner && owner.kind == .STRUCT && ((cast(*Struct) owner).flags & .OBJC_CATEGORY) != 0 && owner.parent owner = owner.parent;

    if !generator || !binding_argument_view_valid(signature.arguments) || (class_method && (!owner || !owner.name.count)) || (!class_method && !signature.arguments.count) {
        log_error("Bindings_Generator: Objective-C wrapper requires a represented receiver argument\n");
        return false;
    }

    if signature.flags & .VARIADIC {
        log_error("Bindings_Generator: variadic Objective-C wrapper is unsupported\n");
        return false;
    }

    runtime_name := binding_objc_local_name(signature.arguments, "__objc_runtime");
    send_name := binding_objc_local_name(signature.arguments, "__objc_send");
    call_name := binding_objc_local_name(signature.arguments, "__objc_call");
    selector_arg_name := binding_objc_local_name(signature.arguments, "__objc_selector");
    register_name := binding_objc_local_name(signature.arguments, "__objc_register");
    class_name := binding_objc_local_name(signature.arguments, "__objc_class");
    receiver_name := binding_objc_local_name(signature.arguments, "__objc_receiver");

    defer {
        free(runtime_name);
        free(send_name);
        free(call_name);
        free(selector_arg_name);
        free(register_name);
        free(class_name);
        free(receiver_name);
    }

    outer := signature.*;
    outer.flags &= ~(Function_Type.Flags.OBJC_METHOD | .OBJC_CLASS_METHOD | .INLINE);
    print_to_builder(builder, "% :: ", function.output_name);
    if !jai_model_function(builder, *outer, scope, 0, 0) return false;

    print_to_builder(builder, " {\n % :: #library,system \"objc\";\n ", runtime_name);
    result := strip_type(signature.return_type, typedefs = true);
    send := tprint("% :: () #foreign % \"objc_msgSend\";", send_name, runtime_name);

    // On x64 a record of more than 16 bytes is returned through a pointer to it, which another entry of the runtime takes.
    // arm64 has the one entry for every result.
    if result && result.type_of_struct && result.size > 16 print_to_builder(builder, "#if CPU == .X64 { % :: () #foreign % \"objc_msgSend_stret\"; } else { % }", send_name, runtime_name, send);
    else append(builder, send);

    print_to_builder(builder, "\n % :: (name: *u8) -> *void #foreign % ", register_name, runtime_name);
    emit_model_quoted(builder, "sel_registerName");

    if class_method {
        print_to_builder(builder, ";\n % :: (name: *u8) -> *void #foreign % ", class_name, runtime_name);
        emit_model_quoted(builder, "objc_getClass");
    }

    print_to_builder(builder, ";\n % := cast(", call_name);
    arguments: [..] *Declaration;

    defer array_free(arguments);
    receiver := Declaration.{ output_name = receiver_name, type = generator.type_def_ptr_void };
    selector_arg := Declaration.{ output_name = selector_arg_name, type = generator.type_def_ptr_void };

    if class_method array_add(*arguments, *receiver);
    else array_add(*arguments, signature.arguments[0]);

    array_add(*arguments, *selector_arg);
    for index: first_argument..signature.arguments.count - 1 array_add(*arguments, signature.arguments[index]);

    inner := outer;
    inner.arguments.count = arguments.count;
    inner.arguments.data = arguments.data;
    if !jai_model_function(builder, *inner, scope, .NO_ARGUMENT_DEFAULTS, 0) return false;

    print_to_builder(builder, " #c_call) %;\n ", send_name);
    if !is_void_type(signature.return_type) append(builder, "return ");

    if class_method {
        print_to_builder(builder, "%(%(", call_name, class_name);
        emit_model_quoted(builder, owner.name);
        append(builder, ")");
    } else print_to_builder(builder, "%(%", call_name, signature.arguments[0].output_name);

    print_to_builder(builder, ", %(", register_name);
    emit_model_quoted(builder, function.foreign_name);
    append(builder, ")");
    for index: first_argument..signature.arguments.count - 1 print_to_builder(builder, ", %", signature.arguments[index].output_name);

    append(builder, ");\n}\n");

    return !builder.failed;
}

binding_argument_view_valid :: (arguments: [] *Declaration) -> bool {
    if arguments.count < 0 || (arguments.count && !arguments.data) return false;
    for argument: arguments if !argument || !argument.type || !looks_like_valid_identifier(argument.output_name) return false;
    return true;
}

binding_copy_argument_view :: (source: [] *Declaration, destination: *[..] *Declaration) -> bool {
    if !binding_argument_view_valid(source) return false;
    for argument: source array_add(destination, argument);
    return true;
}

// The vtable record of `record`, then the wrappers and accessor that go with it.
binding_vtable_output :: (builder: *String_Builder, record: *Struct, info: Struct_Extra_Info, existing: [] *Declaration, used: *[..] Helper_Name) -> bool {
    options := gp_current_options();
    if !options || !record || !record.type || !info.vtable_struct return false;

    print_struct(builder, info.vtable_struct, null);
    if builder.failed return false;

    if options.generate_c_style_api_for_vtable && !binding_vtable_wrappers(builder, record, info, existing, used) return false;
    if options.generate_vtable_helpers && !binding_vtable_helpers(builder, record, info) return false;

    return !builder.failed;
}

binding_vtable_helpers :: (builder: *String_Builder, record: *Struct, info: Struct_Extra_Info) -> bool {
    pointer := info.vtable_pointer_declaration;
    if !pointer || !looks_like_valid_identifier(pointer.output_name) || !pointer.type return false;

    append_indentation(builder);
    append(builder, "vtable :: (obj: *");
    if !jai_model_type(builder, record.type, cast(*Declaration) record, 0, 0) return false;

    append(builder, ") -> ");
    if !jai_model_type(builder, pointer.type, cast(*Declaration) record, 0, 0) return false;

    print_to_builder(builder, " { return obj.%; }\n", pointer.output_name);

    return !builder.failed;
}

// A wrapper for each method the record adds to its vtable: `Record_method(this, ...)` calls through the table.
// Because a record holds its parent as a base, a wrapper of a parent takes a derived pointer without help. A record
// that repeats its parent's fields instead gets one more wrapper per inherited method, under the parent's name. So
// does every record for an ancestor the output leaves out, such as a COM interface's `IUnknown` from another
// module, whose wrappers are not in this file: `IUnknown_Release(device)` works with only this module imported.
binding_vtable_wrappers :: (builder: *String_Builder, record: *Struct, info: Struct_Extra_Info, existing: [] *Declaration, used: *[..] Helper_Name) -> bool {
    pointer := info.vtable_pointer_declaration;
    if !pointer || !looks_like_valid_identifier(pointer.output_name) || !looks_like_valid_identifier(record.output_name) return false;

    receiver := type_to_string(*(CType.{ type_of_struct = record }), null);

    defer free(receiver);
    if !receiver.count return false;

    owner := record;
    owner_info := info;
    place := gm_overlay_place(record, pointer);
    holds_parent := place != null && place.type != null && place.type.type_of_struct == info.vtable_parent;

    for 0..255 {
        if !owner || !owner_info.vtable_struct return !builder.failed;

        if owner == record || !holds_parent || (owner.decl_flags & .OMIT_FROM_OUTPUT) {
            for slot: owner_info.vtable_struct.declarations {
                if !slot || !slot.type || (slot.decl_flags & .QUALIFIER_USING) != 0 || !slot.type.type_of_function continue; // Omitted and destructor slots have no callable helper.
                if !looks_like_valid_identifier(owner.output_name) continue;

                if !binding_vtable_wrapper(builder, record, receiver, pointer, slot, owner, existing, used) return false;
            }
        }

        if !owner_info.vtable_parent || !owner_info.vtable_parent_info return !builder.failed;

        owner = owner_info.vtable_parent;
        owner_info = owner_info.vtable_parent_info.*;
    }

    return !builder.failed;
}

binding_vtable_wrapper :: (builder: *String_Builder, record: *Struct, receiver: string, pointer: *Declaration, slot: *Declaration, owner: *Struct, existing: [] *Declaration, used: *[..] Helper_Name) -> bool {
    signature := slot.type.type_of_function;

    if signature.flags & .VARIADIC {
        log_error("Bindings_Generator: variadic vtable slot wrapper is unsupported\n");
        return true;
    }

    if !signature.arguments.count || !binding_argument_view_valid(signature.arguments) return false;

    method := slot.output_name;
    if method.count > 1 && method[0] == #char "_" && looks_like_valid_identifier(slice(method, 1, method.count - 1)) method = slice(method, 1, method.count - 1);

    base := tprint("%_%", owner.output_name, method);
    name := base;

    for suffix: 1..existing.count + used.count + 1 {
        taken := false;
        for declaration: existing if declaration && declaration.output_name == name taken = true;
        for entry: used.* if entry.name == name && entry.scope == record taken = true;
        if !taken break;

        name = tprint("%_%", base, suffix);
    }

    array_add(used, .{ copy_string(name), record });
    print_to_builder(builder, "% :: inline (this: *%", name, receiver);

    for argument, index: signature.arguments {
        if index == 0 continue;

        print_to_builder(builder, ", %: ", argument.output_name);
        if !jai_model_type(builder, argument.type, null, 0, 0) return false;
    }

    append(builder, ") -> ");
    if !jai_model_type(builder, signature.return_type, null, 0, 0) return false;

    append(builder, " { ");
    if !is_void_type(signature.return_type) append(builder, "return ");

    print_to_builder(builder, "this.%.%(", pointer.output_name, slot.output_name);

    first := signature.arguments[0].type;

    if first && first.pointer_to && first.pointer_to.type_of_struct == record append(builder, "this");
    else {
        append(builder, "cast(");
        if !jai_model_type(builder, first, null, 0, 0) return false;
        append(builder, ") this");
    }

    for argument, index: signature.arguments {
        if index == 0 continue;

        print_to_builder(builder, ", %", argument.output_name);
    }

    append(builder, "); }\n");

    return !builder.failed;
}

// A type name/typedef may identify an opaque record, but native value storage
// requires its layout. Actual pointers stop this walk before the pointee.
binding_value_type_supported :: (type: *CType) -> bool {
    seen: [..] *CType;

    defer array_free(seen);

    while type {
        if seen.count >= 128 || array_find(seen, type) return false;

        array_add(*seen, type);

        if type.type_of_typedef {
            type = type.type_of_typedef.type;
            continue;
        }

        if type.pointer_to return true;

        if type.array_element_type {
            type = type.array_element_type;
            continue;
        }

        if !type.type_of_struct return true;
        // An instance of a template is laid out by its fields; the template it is made from has no size, and neither does
        // an instance C++ has not needed yet.
        if type.template_instantiation_params.count > 0 return true;
        if type.size == cast(s64) CXTypeLayoutError.Incomplete || type.alignment == cast(s64) CXTypeLayoutError.Incomplete return false;

        canonical := type.type_of_struct.type;

        return !canonical || (canonical.size != cast(s64) CXTypeLayoutError.Incomplete && canonical.alignment != cast(s64) CXTypeLayoutError.Incomplete);
    }

    return false;
}

binding_native_incomplete_record :: (record: *Struct, explicit_alignment: int) -> bool {
    if !record || !record.type || record.type.type_of_struct != record || explicit_alignment != 0 return false;
    if record.type.size != cast(s64) CXTypeLayoutError.Incomplete || record.type.alignment != cast(s64) CXTypeLayoutError.Incomplete return false;
    if record.declarations.count != 0 || record.parents.count != 0 || record.virtual_functions.count != 0 || record.overlays.count != 0 || record.primary_field != null return false;
    if record.template_type_params.count != 0 || record.decl_flags & .TEMPLATE return false;
    if record.flags & (.IS_VTABLE | .IS_RAW | .OBJC_INTERFACE | .OBJC_PROTOCOL | .OBJC_CATEGORY | .HAS_CONSTRUCTOR | .HAS_COPY_CONSTRUCTOR | .HAS_MOVE_CONSTRUCTOR | .HAS_DESTRUCTOR) return false;

    generator := gp_current_generator();
    if !generator || !generator.translation_unit || !gm_current_session() return false;

    entries := generator.declarations_by_cursor.entries;
    if entries.count <= 0 || !entries.data return false;
    if entries.count > 0x7fffffffffffffff / size_of(type_of(entries[0])) return false;

    found := false;
    canonical: CXCursor;

    for entry: entries {
        if entry.hash < GM_Table.FIRST_VALID_HASH || entry.value != cast(*Declaration) record continue;

        cursor := entry.key;
        if cursor.kind != .StructDecl && cursor.kind != .UnionDecl && cursor.kind != .ClassDecl return false;
        if (cursor.kind == .UnionDecl) != ((record.flags & .IS_UNION) != 0) return false;
        if clang_Cursor_getTranslationUnit(cursor) != generator.translation_unit return false;
        if clang_isCursorDefinition(cursor) != 0 || clang_Cursor_isNull(clang_getCursorDefinition(cursor)) == 0 return false;

        native := clang_getCursorType(cursor);
        if clang_Type_getSizeOf(native) != cast(s64) CXTypeLayoutError.Incomplete || clang_Type_getAlignOf(native) != cast(s64) CXTypeLayoutError.Incomplete return false;

        key := clang_getCanonicalCursor(cursor);
        if found && clang_equalCursors(key, canonical) == 0 return false;

        canonical = key;
        found = true;
    }

    return found;
}

// The name of the anonymous member being written, so one nested in it is named after it and every name in a record is distinct.
binding_anonymous_path: string;

binding_anonymous_member :: (builder: *String_Builder, record: *Struct, existing: *[..] *Declaration, index: int, alignment: int) -> bool {
    append_indentation(builder);

    outer := binding_anonymous_path;
    name := ifx outer.count then tprint("%_%", outer, index) else tprint("anonymous_%", index);

    print_to_builder(builder, "using %: ", name);
    binding_anonymous_path = name;

    defer binding_anonymous_path = outer;
    if !binding_struct_body(builder, record, existing, 0) return false;

    // The record's own alignment, when it is more than this member's, is written on the member: it takes no more room.
    if alignment > record.type.alignment print_to_builder(builder, " #align %", alignment);

    append(builder, ";\n");

    return !builder.failed;
}

// The methods written in the body of an Objective-C class: its own, with those of its categories and class
// extensions. `storage` holds them when there are any.
binding_objc_members :: (record: *Struct, storage: *[..] *Declaration) -> [] *Declaration {
    generator := gp_current_generator();
    if !generator return record.declarations;

    for member: generator.global_scope.members {
        if !member || member.kind != .STRUCT || member.parent != cast(*Declaration) record || (member.decl_flags & .OMIT_FROM_OUTPUT) != 0 continue;
        if ((cast(*Struct) member).flags & .OBJC_CATEGORY) == 0 continue;

        for method: (cast(*Struct) member).declarations array_add(storage, method);
    }

    if !storage.count return record.declarations;

    for method: record.declarations array_add(storage, method);

    return storage.*;
}

// A class or protocol that inherits holds its parent first, so that the parent's methods are found through it.
binding_objc_parents :: (builder: *String_Builder, record: *Struct) {
    for parent: record.parents {
        if !parent || !parent.type || !parent.type.type_of_struct continue;

        // A protocol of another library, such as `NSCopying`, is not written here, and a class is found by name.
        base := parent.type.type_of_struct;
        if (base.flags & .OBJC_PROTOCOL) != 0 && (base.decl_flags & .OMIT_FROM_OUTPUT) != 0 continue;

        append_indentation(builder);
        lowered := to_lower_copy(parent.output_name);

        defer free(lowered);
        print_to_builder(builder, "using #as %: %;\n", lowered, parent.output_name);
    }
}

binding_struct_body :: (builder: *String_Builder, record: *Struct, existing: *[..] *Declaration, explicit_alignment: int) -> bool {
    generator := gp_current_generator();
    if !generator || !record || !record.type return false;

    if !BE_Traversal.enter(.DECLARATION_BODY, record) return false;

    defer BE_Traversal.leave();

    fields: [] *Declaration;
    objc_members: [..] *Declaration;

    defer array_free(objc_members);
    alignment := record.type.alignment;
    extra_info: *Struct_Extra_Info;

    generic := record.template_type_params.count > 0 || (record.decl_flags & .TEMPLATE) != 0;

    if generic {
        // A generic declaration has no single native layout to pad or validate.
        fields = record.declarations;
        alignment = 0;
    } else if record.flags & (.IS_VTABLE | .OBJC_INTERFACE | .OBJC_PROTOCOL | .OBJC_CATEGORY) {
        // The layout of an Objective-C object belongs to the runtime; the record holds the class's methods only.
        fields = record.declarations;
        alignment = 0;

        if record.flags & .OBJC_INTERFACE fields = binding_objc_members(record, *objc_members);
    } else {
        info, _generated := find_or_create_extra_info(record.type, cast(*Declaration) record);
        if info == *struct_extra_info_unknown && binding_native_incomplete_record(record, explicit_alignment) {
            append(builder, "struct");
            append_type_info_directives(builder, cast(*Declaration) record);
            append(builder, " {} // Native incomplete type; pointers only.");
            return !builder.failed;
        }

        if !info || info == *struct_extra_info_unknown {
            log_error("Bindings_Generator: record printing requires canonical supported layout metadata\n");
            return false;
        }

        copied := info.*;

        extra_info = info;

        fields = copied.modified_declarations;
        alignment = copied.struct_alignment;
    }

    append(builder, ifx record.flags & .IS_UNION then "union" else "struct");

    if generic {
        append(builder, "(");

        for parameter, index: record.template_type_params {
            if !parameter return false;
            if index > 0 append(builder, ", ");
            print_declaration_to_builder(builder, parameter, cast(*Declaration) record, .IN_FUNCTION_ARGS | .NO_INDENT | .NO_SEMICOLON);
            if builder.failed return false;
        }

        append(builder, ")");
    }

    append_type_info_directives(builder, cast(*Declaration) record);
    if extra_info && extra_info.explicit_layout append(builder, " #no_padding");
    if explicit_alignment > 0 alignment = explicit_alignment;

    // Arm passes a record by the alignment of its members, so one that C aligns as a whole is aligned as a whole
    // here too. The first data member of any other carries the record's alignment.
    pending_alignment := alignment;

    if alignment > 0 && array_find(gm_current_session().aligned_as_a_whole, cast(*void) record) {
        print_to_builder(builder, " #align %", alignment);
        pending_alignment = 0;
    }

    append(builder, " {\n");
    generator.tab_depth += 1;
    defer generator.tab_depth -= 1;

    if record.flags & (.OBJC_INTERFACE | .OBJC_PROTOCOL) binding_objc_parents(builder, record);

    anonymous_members := 0;
    noted_virtual_functions := false;

    for field: fields {
        if !field return false;
        if field.decl_flags & .OMIT_FROM_OUTPUT continue;

        // An unnamed tag used by a containing field is emitted with that field's
        // type, rather than as a second declaration with no usable identifier.
        if field.kind == .STRUCT && (!field.output_name || (cast(*Struct) field).flags & .IS_ANON_INLINE_TYPE) {
            represented := false;
            for member: fields if member && member.kind == .DECLARATION && try_find_struct_in_type(member.type) == cast(*Struct) field represented = true;
            if represented continue;

            // A C11 anonymous member (`union { ... };` inside a record) has no field of its
            // own. It becomes a `using` member so that its fields stay reachable directly.
            if !field.output_name {
                if !binding_anonymous_member(builder, cast(*Struct) field, existing, anonymous_members, pending_alignment) return false;

                anonymous_members += 1;
                // The record's alignment belongs to its first member in layout order, which this was: the anonymous record carries it.
                pending_alignment = 0;
                continue;
            }
        }

        // A virtual method nothing defines prints nothing, so it must not leave its indentation behind.
        if field.kind == .FUNCTION && (cast(*Function) field).flags & .VIRTUAL && !(cast(*Function) field).library continue;

        if !noted_virtual_functions && field.kind == .FUNCTION && binding_prints_virtual_function(cast(*Function) field) {
            noted_virtual_functions = true;
            binding_virtual_functions_note(builder);
        }

        member_alignment := 0;

        if pending_alignment > 0 && binding_carries_alignment(record, field) {
            member_alignment = max(pending_alignment, binding_member_alignment(field));
            pending_alignment = 0;
        } else if alignment > 0 && field.kind == .DECLARATION && field.field_alignment > alignment && binding_carries_alignment(record, field) {
            // A packed record is less aligned than its members; every member that is more aligned has to say so,
            // or the record takes the greatest of their alignments.
            member_alignment = alignment;
        }

        // A packed record can also be more aligned than its members and still hold one where its type does not fall.
        if field.kind == .DECLARATION && alignment > 0 && field.bit_offset_in_parent > 0 && binding_carries_alignment(record, field) {
            offset := field.bit_offset_in_parent / 8;

            if field.field_alignment > 0 && offset % field.field_alignment != 0 member_alignment = min(offset & -offset, alignment);
        }

        // A non-virtual member function has no part in the record's layout, so one that cannot be written
        // is left out. A virtual one holds a table slot, so the record cannot be written without it.
        if field.kind == .FUNCTION && (cast(*Function) field).flags & .VIRTUAL == 0 {
            member: String_Builder;

            defer free_buffers(*member);
            print_declaration_to_builder(*member, field, cast(*Declaration) record, existing_declarations = existing, explicit_alignment = member_alignment);

            if member.failed {
                log("Bindings_Generator: warning: skipped the member function `%` of `%`, which cannot be written\n", field.name, record.name);
                continue;
            }

            append(builder, builder_to_string(*member));
            continue;
        }

        print_declaration_to_builder(builder, field, cast(*Declaration) record, existing_declarations = existing, explicit_alignment = member_alignment);
        if builder.failed return false;
    }

    for 0..generator.tab_depth - 2 append(builder, TAB_STRING);

    append(builder, "}");

    return !builder.failed;
}

// Does `field` print as a data member that can hold the alignment of its record?
binding_carries_alignment :: (record: *Struct, field: *Declaration) -> bool {
    if field.kind == .BITFIELD return (cast(*Bitfield) field).flags & .LAYOUT_UNIT != 0;
    if field.kind != .DECLARATION return false;
    if field.decl_flags & (.IS_CONST | .IS_METADATA) || field.storage_class == .Static || field.bitfield_width > 0 || field.size_condition_type return false;

    return gm_overlay_place(record, field) == null;
}

binding_member_alignment :: (field: *Declaration) -> int {
    if field.kind == .BITFIELD return (cast(*Bitfield) field).explicit_field_alignment;

    return field.explicit_field_alignment;
}

// A virtual method is declared in its record only when a library defines it; otherwise it is called through the vtable. A
// library need not define a private one or a pure virtual one, but it does define a pure virtual destructor.
binding_prints_virtual_function :: (function: *Function) -> bool {
    if function != null && (function.decl_flags & .PRIVATE) != 0 return false;
    if function != null && (function.flags & .PURE_VIRTUAL) != 0 && function.name != "Destructor" return false;

    return function != null && (function.flags & .VIRTUAL) != 0 && function.library != null && (function.decl_flags & .OMIT_FROM_OUTPUT) == 0;
}

binding_virtual_functions_note :: (builder: *String_Builder) {
    lines := string.["Virtual functions:", "Normally you should call them via the vtable.", "But these bindings can be useful if you need to call the parent implementation in a sub-struct’s overwritten method", "or need to create a vtable yourself."];

    append(builder, "\n");

    for line: lines {
        append_indentation(builder);
        print_to_builder(builder, "// %\n", line);
    }
}
