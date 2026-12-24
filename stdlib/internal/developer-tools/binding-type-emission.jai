// Appends the Jai source for the enum `_enum` to `builder`, and counts it.
//
// With the options' `c_enum_emulation`, the declaration starts with `using`. When the output name is not a
// valid identifier, no options are active or the body cannot be written, an error is logged, `builder.failed`
// is set and nothing is appended.
// Sources: [@jblow-stream-2019-01-29-compiler-bug-fixin-yo6vytkxboe, 1:42:38]
print_enum :: (builder: *String_Builder, _enum: *Enum) {
    fragment: String_Builder;

    defer free_buffers(*fragment);
    options := gp_current_options();
    valid := _enum != null && options != null;

    if valid valid = looks_like_valid_identifier(_enum.output_name);

    if valid && options.c_enum_emulation && options.c_enum_integers {
        valid = binding_enum_integers(*fragment, _enum);
    } else if valid {
        if options.c_enum_emulation append(*fragment, "using ");

        print_to_builder(*fragment, "% :: ", _enum.output_name);
        valid = binding_enum_body(*fragment, _enum);
        append(*fragment, "\n");

        if valid && options.enum_values_as_constants valid = binding_enum_constants(*fragment, _enum, false);
        if valid && options.enum_values_as_constants && binding_enum_constants_are_typed(_enum) valid = binding_enum_integer_operators(*fragment, _enum);
    }

    // The enum's own message says what failed; the generic one would only repeat it.
    if !valid && _enum {
        log_error("Bindings_Generator: cannot write the enum `%`\n", _enum.output_name);
        if builder builder.failed = true;
        return;
    }

    commit_type_fragment(builder, *fragment, valid);
    if valid && builder && !builder.failed gp_current_generator().counts.enums += 1;
}

// Appends the Jai spelling of the type `ty` to `builder`, with names relative to `current_scope`.
//
// `existing_declarations` is used when a name has to be made unique. On failure an error is logged,
// `builder.failed` is set and nothing is appended.
// Sources: [@jblow-stream-2026-06-19-compilerrrrr, 0:14:24], [@jblow-stream-2025-07-14-compiler-game-programming, 2:22:00], [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by-kuemxj1hb4, 2:45:50]
print_type_to_builder :: (builder: *String_Builder, ty: *CType, current_scope: *Declaration, flags: Print_Decl_Flags = 0, existing_declarations: *[..] *Declaration = null) {
    fragment: String_Builder;
    defer free_buffers(*fragment);
    commit_type_fragment(builder, *fragment, jai_model_type(*fragment, ty, current_scope, flags, 0, existing_declarations));
}

// Returns the Jai spelling of the type `ty`, with names relative to `current_scope`.
//
// Returns an empty string when the type cannot be written, after logging an error. The caller frees the
// result.
// Sources: [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 0:55:55], [@jblow-stream-2022-07-18-line-must-be-drawn-here, 0:42:28], [@jblow-stream-2022-01-12-dangerous-nights-crew, 1:57:01]
type_to_string :: (ty: *CType, current_scope: *Declaration, flags: Print_Decl_Flags = 0) -> string {
    builder: String_Builder;

    defer free_buffers(*builder);
    print_type_to_builder(*builder, ty, current_scope, flags);
    if builder.failed return "";

    return builder_to_string(*builder);
}

#scope_module

#load "binding-bitfields.jai";

#load "binding-declaration-emission.jai";

// Appends the template arguments `params` to `builder` as `(a, b)`.
//
// Each argument is written for the type of the template parameter at the same position in `type_params`.
// Writes nothing for empty `params`. On failure an error is logged and `builder.failed` is set.
append_template_instantiation_params :: (builder: *String_Builder, params: [] *Expression, type_params: [] *Declaration, current_scope: *Declaration) {
    if params.count == 0 return;

    fragment: String_Builder;

    defer free_buffers(*fragment);
    valid := binding_template_arguments(*fragment, params, type_params, current_scope, 0);

    commit_type_fragment(builder, *fragment, valid);
}

// Appends the Jai source for the typedef `def` to `builder`, as `Name :: type;`.
//
// An `.ISA` or `.DISTINCT` typedef is written with `#type,isa` or `#type,distinct`, followed by `#from(...)` when
// it has `from` types, and a procedure type with `#type`. When the output name is not a valid identifier, both
// flags are set, a typedef with neither has `from` types or the type cannot be written, an error is logged,
// `builder.failed` is set and nothing is appended.
print_typedef :: (builder: *String_Builder, def: *Typedef) {
    fragment: String_Builder;

    defer free_buffers(*fragment);
    valid := def != null;
    if valid valid = looks_like_valid_identifier(def.output_name) && (def.flags & (.ISA | .DISTINCT)) != (.ISA | .DISTINCT);
    if valid && def.from.count valid = (def.flags & (.ISA | .DISTINCT)) != 0;

    if valid {
        print_to_builder(*fragment, "% :: ", def.output_name);
        if def.flags & .ISA append(*fragment, "#type,isa ");
        if def.flags & .DISTINCT append(*fragment, "#type,distinct ");
        if !(def.flags & (.ISA | .DISTINCT)) && writes_procedure_type(def.type) append(*fragment, "#type ");

        valid = jai_model_type(*fragment, def.type, def.parent, 0, 0);

        if def.from.count {
            append(*fragment, " #from(");

            for def.from {
                if it_index append(*fragment, ", ");
                append(*fragment, it);
            }

            append(*fragment, ")");
        }

        append(*fragment, ";\n");
    }

    commit_type_fragment(builder, *fragment, valid);
}

// Whether `type` is written as a procedure type: a function, or a pointer to one, which Jai spells the
// same way. A constant naming such a type needs `#type`.
writes_procedure_type :: (type: *CType) -> bool {
    if !type || type.hardcoded_jai_string return false;
    if type.type_of_function return true;
    if !type.pointer_to return false;

    pointee := strip_type(type.pointer_to, typedefs = true);

    return pointee != null && pointee.type_of_function != null;
}

// Appends the Jai source for the enum `_enum` without its name, starting at `enum` or `enum_flags`, and
// counts it.
//
// On failure an error is logged, `builder.failed` is set and nothing is appended.
print_enum_body :: (builder: *String_Builder, _enum: *Enum) {
    fragment: String_Builder;

    defer free_buffers(*fragment);
    valid := binding_enum_body(*fragment, _enum);

    commit_type_fragment(builder, *fragment, valid);
    if valid && builder && !builder.failed gp_current_generator().counts.enums += 1;
}

// Appends the C++ spelling of the type `ty` to `builder`, with names relative to `current_scope`.
//
// On failure an error is logged, `builder.failed` is set and nothing is appended.
append_cpp_type :: (builder: *String_Builder, ty: *CType, current_scope: *Declaration, flags: Print_Decl_Flags = 0) {
    fragment: String_Builder;
    defer free_buffers(*fragment);
    commit_type_fragment(builder, *fragment, cpp_declarator(*fragment, ty, current_scope, "", flags, 0, false, true));
}

// Appends ` const` to `builder` when `flags` has `.C_TYPE_DETAILS` and `ty` is const, and ` &` when `ty` is a
// reference.
//
// A null `ty` logs an error and sets `builder.failed`.
append_cpp_type_modifiers :: (builder: *String_Builder, ty: *CType, flags: Print_Decl_Flags) {
    if !ty {
        fail_type_emission(builder);
        return;
    }

    if flags & .C_TYPE_DETAILS && ty.flags & .CONST append(builder, " const");
    if ty.flags & .REFERENCE append(builder, " &");
}

// Appends the Jai spelling of the function type `type` to `builder`, with its calling convention directives.
//
// With `func`, the arguments come from the options' `get_func_args_for_printing` in the
// `.FOREIGN_FUNC_DECLARATION` mode. On failure an error is logged, `builder.failed` is set and nothing is
// appended.
print_function_type_to_builder :: (builder: *String_Builder, type: *Function_Type, current_scope: *Declaration, func: *Function = null, flags: Print_Decl_Flags = 0) {
    fragment: String_Builder;

    defer free_buffers(*fragment);
    valid := type != null;
    view: Function_Type;

    if valid view = type.*;

    if valid && func {
        options := gp_current_options();

        valid = options != null && options.get_func_args_for_printing != null;
        if valid {
            selected := options.get_func_args_for_printing(func, type, .FOREIGN_FUNC_DECLARATION);
            valid = selected.count >= 0 && (selected.count == 0 || selected.data != null);
            view.arguments.count = selected.count;
            view.arguments.data = selected.data;
        }
    }

    if valid valid = jai_model_function(*fragment, *view, current_scope, flags, 0);
    if valid && !binding_valist_is_opaque(*view) && !gm_signature_holds_vector(*view) append_calling_convention_directives(*fragment, *view, false);

    commit_type_fragment(builder, *fragment, valid);
}

// Returns whether `value` is larger than the greatest signed integer of the size of `target_type`.
//
// Typedefs and enums are looked through; a missing size counts as 8 bytes, and a 16-byte type is never
// exceeded. Asserts on a size other than 1, 2, 4, 8 or 16.
exceeds_signed_int_value :: (value: u64, target_type: *CType) -> bool {
    type := strip_type(target_type, typedefs = true, enums = true);
    bytes: s64 = 8;

    if type bytes = type.size;

    // Every input value is u64, so it fits the represented signed128-bit type.
    if bytes == 16 return false;

    assert(bytes == 1 || bytes == 2 || bytes == 4 || bytes == 8, "unsupported signed integer width");
    maximum := ((cast(u64) 1) << (bytes * 8 - 1)) - 1;

    return value > maximum;
}

// Returns `type` after following typedefs, enum underlying types and pointers, as far as the flags allow.
//
// Stops at the first type that is none of the enabled kinds. Returns null for a null type, and with an error
// logged for a cyclic chain.
strip_type :: (type: *CType, typedefs := false, enums := false, pointers := false) -> *CType {
    seen: [..] *CType;

    defer array_free(seen);

    while type {
        next: *CType;
        if typedefs && type.type_of_typedef next = type.type_of_typedef.type;
        else if enums && type.type_of_enum next = type.type_of_enum.type;
        else if pointers && type.pointer_to next = type.pointer_to;
        else return type;

        if array_find(seen, type) {
            log_error("Bindings_Generator: cyclic type stripping model\n");
            return null;
        }

        array_add(*seen, type);
        type = next;
    }

    return null;
}

#scope_module
#import "Basic";

binding_template_arguments :: (builder: *String_Builder, params: [] *Expression, formals: [] *Declaration, scope: *Declaration, depth: int) -> bool {
    if params.count < 0 || (params.count && !params.data) || formals.count < 0 || (formals.count && !formals.data) return false;
    if !params.count return true;
    if !BE_Traversal.enter(.TEMPLATE_ARGUMENTS, params.data) return false;

    defer BE_Traversal.leave();

    append(builder, "(");

    for expression, index: params {
        if index append(builder, ", ");

        target: *CType;
        if index < formals.count && formals[index] target = formals[index].type;

        enum_printed := false;
        if !jai_target_expression_fragment(builder, expression, target, scope, false, *enum_printed, depth + 1) return false;
    }

    append(builder, ")");

    return !builder.failed;
}

binding_enum_body :: (builder: *String_Builder, enumeration: *Enum) -> bool {
    generator := gp_current_generator();
    if !enumeration || !generator return false;

    integer := strip_type(enumeration.type, typedefs = true, enums = true);
    if enumeration.type && (!integer || !integer.number_flags || integer.number_flags & .FLOAT || integer.pointer_to) return false;

    append(builder, ifx enumeration.flags & .IS_ENUM_FLAGS then "enum_flags" else "enum");

    if enumeration.type {
        append(builder, " ");
        if !jai_model_type(builder, enumeration.type, enumeration.parent, 0, 0) return false;
    }

    append(builder, " {\n");
    generator.tab_depth += 1;
    defer generator.tab_depth -= 1;
    names: [..] string;

    defer array_free(names);

    previous: *Declaration;

    for value: enumeration.enumerates {
        if !value return false;
        if value.decl_flags & .OMIT_FROM_OUTPUT || !value.output_name continue;
        if !looks_like_valid_identifier(value.output_name) || array_find(names, value.output_name) return false;

        array_add(*names, value.output_name);

        if enumeration.flags & .MIMIC_SPACING && previous && previous.location.file == value.location.file && binding_blank_line_between(value.location.file, previous.location.line, value.location.line) append(builder, "\n");

        comment := binding_value_comment(value, previous);

        previous = value;

        ge_set_comment_subject(value.name, enumeration);
        append_prefix_comment(builder, comment, false);
        ge_set_comment_subject("");
        append_indentation(builder);
        print_to_builder(builder, "% :: ", value.output_name);
        enum_printed := false;

        if !value.expression return false;

        if value.expression.kind == .LITERAL {
            // A value that needs the top bit of the enum's type reads best as its bits.
            literal := cast(*Literal) value.expression;
            hex := (enumeration.flags & .VALUES_IN_HEX) != 0 || gme_unsigned_top_bit(literal, strip_type(enumeration.type, typedefs = true, enums = true));
            if !jai_literal_fragment(builder, literal, enumeration.type, cast(*Declaration) enumeration, hex, *enum_printed) return false;
        } else if !jai_expression_fragment(builder, value.expression, cast(*Declaration) enumeration, (enumeration.flags & .VALUES_IN_HEX) != 0, *enum_printed, 0) return false;

        append(builder, ";");
        append_postfix_comment(builder, comment);
        append(builder, "\n");

        if enumeration.flags & .ALIAS_ORIGINAL_NAMES && value.name && value.name != value.output_name {
            reserved := false;
            for name: RESERVED_NAMES if name == value.name reserved = true;
            for name: RESERVED_TYPE_NAMES if name == value.name reserved = true;

            if !reserved {
                if !looks_like_valid_identifier(value.name) || array_find(names, value.name) return false;
                array_add(*names, value.name);
                append_indentation(builder);
                print_to_builder(builder, "% :: %;\n", value.name, value.output_name);
            }
        }

        for alias: generator.enum_value_aliases if alias.value == value && alias.name != value.output_name {
            if !looks_like_valid_identifier(alias.name) || array_find(names, alias.name) continue;
            array_add(*names, alias.name);
            append_indentation(builder);
            print_to_builder(builder, "% :: %;\n", alias.name, value.output_name);
        }
    }

    for 0..generator.tab_depth - 2 append(builder, TAB_STRING);

    append(builder, "}");

    return !builder.failed;
}

// The comment of the enum value `value`, which follows `previous`. libclang gives a comment before a value to every
// later value that only commas separate from it, so a comment that starts before `previous` belongs to another value.
binding_value_comment :: (value: *Declaration, previous: *Declaration) -> Notes.Note {
    if previous && previous.location.file == value.location.file && value.comment.location.line && value.comment.location.line <= previous.location.line return .{};
    return value.comment;
}

// Whether a line between the lines `first` and `last` of the header `file` holds only white space. Lines of a
// comment between them are not blank.
binding_blank_line_between :: (file: *void, first: u32, last: u32) -> bool {
    generator := gp_current_generator();
    if !generator || !generator.translation_unit || !file || last <= first + 1 return false;

    size: u64;
    data := clang_getFileContents(generator.translation_unit, file, *size);

    if !data return false;

    line, offset: u32;

    clang_getFileLocation(clang_getLocation(generator.translation_unit, file, first + 1, 1), null, *line, null, *offset);
    if line != first + 1 return false;

    blank := true;

    for index: offset..cast(s64) size - 1 {
        byte := data[index];

        if byte == #char "\n" {
            if blank return true;
            line += 1;
            if line >= last return false;
            blank = true;
        } else if byte != #char " " && byte != #char "\t" && byte != #char "\r" blank = false;
    }

    return false;
}

// Writes `enumeration` as C reads it: the name is its integer type, and each member is an untyped integer constant.
binding_enum_integers :: (builder: *String_Builder, enumeration: *Enum) -> bool {
    integer := strip_type(enumeration.type, typedefs = true, enums = true);
    if !integer || !integer.number_flags || integer.number_flags & .FLOAT || integer.pointer_to return false;

    print_to_builder(builder, "% :: ", enumeration.output_name);
    if !jai_model_type(builder, enumeration.type, enumeration.parent, 0, 0) return false;

    append(builder, ";\n");

    return binding_enum_constants(builder, enumeration, true);
}

// Writes each member of `enumeration` as an untyped integer constant: under its output name when `output_names`, as
// the enum's own members are named, and under its C name otherwise. A member that a macro of the same name declares
// is left to the macro.
// Writes the operators that let a variable of the enum's integer type combine with the typed constants of `enumeration`, as C
// code does with the integer a function returns: `flags & SDL_WINDOW_OPENGL`. The integer comes first, as the compiler's own
// rule for enums takes `SDL_WINDOW_OPENGL & flags` otherwise.
binding_enum_integer_operators :: (builder: *String_Builder, enumeration: *Enum) -> bool {
    if !enumeration.type return true;

    integer: String_Builder;

    defer free_buffers(*integer);

    if !jai_model_type(*integer, enumeration.type, enumeration.parent, 0, 0) return false;

    type := builder_to_string(*integer);

    defer free(type);

    name := enumeration.output_name;

    print_to_builder(builder, "operator & :: inline (a: %, b: %) -> % { return a & cast(%) b; }\n", type, name, type, type);
    print_to_builder(builder, "operator | :: inline (a: %, b: %) -> % { return a | cast(%) b; }\n", type, name, type, type);
    print_to_builder(builder, "operator == :: inline (a: %, b: %) -> bool { return a == cast(%) b; }\n", type, name, type);
    print_to_builder(builder, "operator != :: inline (a: %, b: %) -> bool { return a != cast(%) b; }\n", type, name, type);

    return true;
}

binding_enum_constants_are_typed :: (enumeration: *Enum) -> bool {
    options := gp_current_options();
    if !options return false;

    for options.typed_enum_constants if it == enumeration.name || it == enumeration.output_name return true;

    return false;
}

binding_enum_constants :: (builder: *String_Builder, enumeration: *Enum, output_names: bool) -> bool {
    hex := (enumeration.flags & .VALUES_IN_HEX) != 0;
    previous: *Declaration;

    for value: enumeration.enumerates {
        if !value || !value.expression return false;
        if value.decl_flags & .OMIT_FROM_OUTPUT || !value.output_name continue;

        name := ifx output_names then value.output_name else value.name;
        if !looks_like_valid_identifier(name) return false;

        // A constant of an enum named by `typed_enum_constants` has the enum's type.
        if !output_names && binding_enum_constants_are_typed(enumeration) {
            if binding_macro_declares(name) continue;

            print_to_builder(builder, "% :: %.%;\n", name, enumeration.output_name, value.output_name);
            continue;
        }

        // A macro of the same name, such as `#define MPO_PORT MPO_PORT`, already declares the constant.
        if binding_macro_declares(name) continue;

        // Beside the enum's own members, which carry the comments, a constant is written bare.
        comment := ifx output_names then binding_value_comment(value, previous) else Notes.Note.{};

        previous = value;

        ge_set_comment_subject(value.name, enumeration);
        append_prefix_comment(builder, comment, false);
        ge_set_comment_subject("");
        print_to_builder(builder, "% :: ", name);

        if value.expression.kind == .LITERAL {
            literal := cast(*Literal) value.expression;
            if literal.literal_kind == .INTEGER {
                if hex && literal.int_value >= 0 print_to_builder(builder, "0x%", FormatInt.{ value = literal.int_value, base = 16 });
                else print_to_builder(builder, "%", literal.int_value);
            } else if literal.literal_kind == .UNSIGNED_INTEGER {
                if hex print_to_builder(builder, "0x%", FormatInt.{ value = literal.uint_value, base = 16 });
                else print_to_builder(builder, "%", literal.uint_value);
            } else return false;
        } else {
            enum_printed := false;
            if !jai_expression_fragment(builder, value.expression, cast(*Declaration) enumeration, hex, *enum_printed, 0) return false;
        }

        append(builder, ";");
        append_postfix_comment(builder, comment);
        append(builder, "\n");
    }

    return !builder.failed;
}

// Returns whether a macro written at file scope has the output name `name`.
binding_macro_declares :: (name: string) -> bool {
    generator := gp_current_generator();
    if !generator return false;

    for member: generator.global_scope.members {
        if member && member.kind == .MACRO_DEFINITION && !(member.decl_flags & .OMIT_FROM_OUTPUT) && member.output_name == name return true;
    }

    return false;
}

fail_type_emission :: (builder: *String_Builder, location := #caller_location) {
    log_error("Bindings_Generator: unsupported or malformed type emission model (%:%)\n", location.fully_pathed_filename, location.line_number);
    if builder builder.failed = true;
}

commit_type_fragment :: (destination: *String_Builder, fragment: *String_Builder, valid: bool, location := #caller_location) {
    if !destination || !valid || fragment.failed {
        fail_type_emission(destination, location);
        return;
    }

    text := builder_to_string(fragment);

    defer free(text);
    append(destination, text);
}

cpp_type :: (builder: *String_Builder, type: *CType, scope: *Declaration, depth := 0, omit_top_cv := false) -> bool {
    return cpp_declarator(builder, type, scope, "", 0, depth, omit_top_cv);
}

cpp_declarator :: (builder: *String_Builder, type: *CType, scope: *Declaration, name: string, flags: Print_Decl_Flags, depth: int, omit_cv: bool, public_shape := false, source_identity: *CType = null) -> bool {
    if !type || type.hardcoded_jai_string return false;

    identity := ifx source_identity then source_identity else type;
    if !BE_Traversal.enter(.CPP_TYPE, identity) return false;

    defer BE_Traversal.leave();

    if type.pointer_to {
        if public_shape && type.flags & .INSERTED return cpp_declarator(builder, type.pointer_to, scope, name, flags, depth + 1, false, true);

        modifier := ifx type.flags & .REFERENCE && !(public_shape && flags & .IN_FUNCTION_RETURN) then "&" else "*";

        if !omit_cv && !(type.flags & .REFERENCE) {
            if type.flags & .CONST modifier = tprint("% const ", modifier);
            if type.flags & .VOLATILE modifier = tprint("% volatile ", modifier);
        }

        declarator := tprint("%%", modifier, name);
        if (!public_shape && type.pointer_to.array_element_type) || type.pointer_to.type_of_function declarator = tprint("(%)", declarator);

        return cpp_declarator(builder, type.pointer_to, scope, declarator, flags, depth + 1, false, public_shape);
    }

    if type.flags & .REFERENCE return false;

    if type.array_element_type {
        if public_shape {
            declarator := tprint("*%", name);
            if type.array_element_type.type_of_function declarator = tprint("(%)", declarator);

            element := type.array_element_type.*;
            if !omit_cv element.flags |= type.flags & (CType.Flags.CONST | .VOLATILE);

            return cpp_declarator(builder, *element, scope, declarator, flags, depth + 1, false, true, type.array_element_type);
        }

        if type.array_element_count < -1 return false;
        if type.array_element_count < 0 && type.array_element_count_expression return false;

        declarator := ifx type.array_element_count < 0 then tprint("%[]", name) else tprint("%[%]", name, type.array_element_count);
        element := type.array_element_type.*;

        if !omit_cv element.flags |= type.flags & (CType.Flags.CONST | .VOLATILE);

        return cpp_declarator(builder, *element, scope, declarator, flags, depth + 1, false, false, type.array_element_type);
    }

    if type.type_of_function {
        function := type.type_of_function;
        if function.flags & (.CPP_METHOD | .CONSTRUCTOR | .DESTRUCTOR | .OBJC_METHOD | .OBJC_CLASS_METHOD) return false;
        if !function.return_type || function.return_type.array_element_type || function.return_type.type_of_function return false;

        parameters: String_Builder;

        defer free_buffers(*parameters);

        for argument, index: function.arguments {
            if !argument return false;
            if index > 0 append(*parameters, ", ");
            if !cpp_declarator(*parameters, argument.type, scope, "", (flags & ~Print_Decl_Flags.IN_FUNCTION_RETURN) | .IN_FUNCTION_ARGS, depth + 1, false, public_shape) return false;
        }

        if function.flags & .VARIADIC {
            if function.arguments.count append(*parameters, ", ");
            append(*parameters, "...");
        }

        text := builder_to_string(*parameters);

        defer free(text);
        declarator := tprint("%(%)", name, text);

        return cpp_declarator(builder, function.return_type, scope, declarator, (flags & ~Print_Decl_Flags.IN_FUNCTION_ARGS) | .IN_FUNCTION_RETURN, depth + 1, false, public_shape);
    }

    if flags & .NO_PATH && (type.type_of_struct || type.type_of_enum || type.type_of_typedef) {
        declaration: *Declaration;
        if type.type_of_struct declaration = cast(*Declaration) type.type_of_struct;
        if type.type_of_enum declaration = cast(*Declaration) type.type_of_enum;
        if type.type_of_typedef declaration = cast(*Declaration) type.type_of_typedef;
        if !cpp_identifier(declaration.name) return false;

        if !omit_cv {
            if type.flags & .CONST append(builder, "const ");
            if type.flags & .VOLATILE append(builder, "volatile ");
        }

        append(builder, declaration.name);
    } else if !cpp_scalar_type(builder, type, scope, omit_cv) return false;

    if name {
        append(builder, " ");
        append(builder, name);
    }

    return !builder.failed;
}

jai_named_type :: (builder: *String_Builder, declaration: *Declaration, scope: *Declaration, flags: Print_Decl_Flags) -> bool {
    if !declaration || !looks_like_valid_identifier(declaration.output_name) return false;

    parents: [..] *Declaration;

    defer array_free(parents);
    parent := declaration.parent;
    while parent && parent != scope && !(flags & .NO_PATH) {
        if array_find(parents, parent) return false;
        array_add(*parents, parent);
        parent = parent.parent;
    }

    for index: 0..parents.count - 1 {
        member := parents[parents.count - 1 - index];
        if !member.output_name continue;
        if member.kind == .NAMESPACE && (cast(*Namespace) member).flags & .FLATTEN continue;
        if member.kind != .STRUCT && member.kind != .NAMESPACE continue;
        if !looks_like_valid_identifier(member.output_name) return false;

        append(builder, member.output_name);
        append(builder, ".");
    }

    append(builder, declaration.output_name);

    return true;
}

binding_wide_integer_type :: (type: *CType) -> bool {
    return type != null && type.size == 16 && !type.pointer_to && !type.array_element_type && !type.type_of_struct && !type.type_of_enum && !type.type_of_typedef && !type.type_of_function && !type.type_of_declaration &&
           !(type.number_flags & .FLOAT) && !(type.flags & (.VOID | .BOOL)) &&
           (!type.hardcoded_jai_string || type.hardcoded_jai_string == "S128" || type.hardcoded_jai_string == "U128");
}

// Notes that the output names a 128-bit integer, so that it imports `Basic`.
binding_wide_integer_written :: () {
    generator := gp_current_generator();
    if generator generator.int128_was_written = true;
}

jai_model_type :: (builder: *String_Builder, type: *CType, scope: *Declaration, flags: Print_Decl_Flags, depth: int, existing: *[..] *Declaration = null) -> bool {
    if !type return false;
    if !BE_Traversal.enter(.JAI_TYPE, type) return false;

    defer BE_Traversal.leave();

    if type.hardcoded_jai_string {
        if type.hardcoded_jai_string == "S128" || type.hardcoded_jai_string == "U128" binding_wide_integer_written();

        append(builder, type.hardcoded_jai_string);
        return true;
    }

    // An omitted naming alias lends its spelling to the record or enum it names,
    // so references print that declaration's (possibly renamed) output name.
    if type.type_of_typedef {
        alias := type.type_of_typedef;
        target := alias.type;

        if alias.unwrap && target return jai_model_type(builder, target, scope, flags, depth + 1, existing);

        if alias.decl_flags & .OMIT_FROM_OUTPUT && target && (target.type_of_struct || target.type_of_enum) {
            nominal := ifx target.type_of_struct then cast(*Declaration) target.type_of_struct else cast(*Declaration) target.type_of_enum;
            if nominal.name == alias.name return jai_model_type(builder, target, scope, flags, depth + 1, existing);
        }
    }

    if type.type_of_struct || type.type_of_enum || type.type_of_typedef || type.type_of_declaration {
        declaration := query_named_declaration(type);

        if type.type_of_struct && (!declaration.output_name || type.type_of_struct.flags & .IS_ANON_INLINE_TYPE) return binding_struct_body(builder, type.type_of_struct, existing, 0);
        if type.type_of_enum && !declaration.output_name return binding_enum_body(builder, type.type_of_enum);

        if flags & .NO_PATH {
            name := get_type_name(type);
            if !looks_like_valid_identifier(name) return false;

            append(builder, name);

            if type.template_instantiation_params.count {
                formals: [] *Declaration;
                if type.type_of_struct formals = type.type_of_struct.template_type_params;
                return binding_template_arguments(builder, type.template_instantiation_params, formals, scope, depth + 1);
            }

            return true;
        }

        if !jai_named_type(builder, declaration, scope, flags) return false;

        formals: [] *Declaration;
        if type.type_of_struct formals = type.type_of_struct.template_type_params;

        return binding_template_arguments(builder, type.template_instantiation_params, formals, scope, depth + 1);
    }

    if type.pointer_to {
        // A Jai procedure type is already a pointer, so a pointer to a C function type, also one named by a
        // typedef (`stbi_write_func *`), is written as the procedure type itself.
        pointee := strip_type(type.pointer_to, typedefs = true);
        if !pointee || !pointee.type_of_function append(builder, "*");

        return jai_model_type(builder, type.pointer_to, scope, flags, depth + 1, existing);
    }

    if type.array_element_type {
        if type.array_element_count_expression {
            append(builder, "[");
            enum_printed := false;
            if !jai_expression_fragment(builder, type.array_element_count_expression, scope, false, *enum_printed, depth + 1) return false;
            append(builder, "] ");
        } else if type.array_element_count < 0 append(builder, "*");
        else print_to_builder(builder, "[%] ", type.array_element_count);

        return jai_model_type(builder, type.array_element_type, scope, flags, depth + 1, existing);
    }

    if type.type_of_function {
        if !jai_model_function(builder, type.type_of_function, scope, flags, depth + 1) return false;
        if !binding_valist_is_opaque(type.type_of_function) append_calling_convention_directives(builder, type.type_of_function, false);
        return true;
    }

    if type.flags & .VOID append(builder, "void");
    else if type.flags & .BOOL append(builder, "bool");
    else {
        bits := type.size * 8;

        if binding_wide_integer_type(type) {
            binding_wide_integer_written();
            append(builder, ifx type.number_flags & .SIGNED then "S128" else "U128");
            return !builder.failed;
        }

        if !type.number_flags || (bits != 8 && bits != 16 && bits != 32 && bits != 64) return false;
        if type.number_flags & .FLOAT && bits != 32 && bits != 64 return false;

        prefix := ifx type.number_flags & .FLOAT then "float" else ifx type.number_flags & .SIGNED then "s" else "u";

        print_to_builder(builder, "%%", prefix, bits);
    }

    return !builder.failed;
}

jai_model_function :: (builder: *String_Builder, function: *Function_Type, scope: *Declaration, flags: Print_Decl_Flags, depth: int) -> bool {
    if !function return false;

    // A procedure type would pass a vector in other registers than C does, so its address is all that is written.
    if gm_signature_holds_vector(function) {
        append(builder, "*void /* passes a SIMD vector by value */");
        return true;
    }

    if !BE_Traversal.enter(.FUNCTION_TYPE, function) return false;

    defer BE_Traversal.leave();

    if binding_valist_is_opaque(function) {
        append(builder, "*void /* function containing va_list omitted by strip policy */");
        return true;
    }

    if function.arguments.count < 0 || function.arguments.count > 0x7fffffffffffffff / size_of(*Declaration) || (function.arguments.count > 0 && !function.arguments.data) return false;

    if !binding_value_type_supported(function.return_type) {
        log_error("Bindings_Generator: incomplete native record cannot be returned by value\n");
        return false;
    }

    for argument: function.arguments {
        if !argument || !binding_value_type_supported(argument.type) {
            log_error("Bindings_Generator: incomplete or malformed native argument cannot be emitted by value\n");
            return false;
        }
    }

    append(builder, "(");

    for argument, index: function.arguments {
        if !argument return false;
        if index > 0 append(builder, ", ");

        default_value := argument.expression != null && !(flags & .NO_ARGUMENT_DEFAULTS);
        normalized := argument.*;

        if default_value maybe_convert_expression_zero_to_null(*normalized);

        defer if normalized.expression != argument.expression free(normalized.expression);
        underlying := strip_type(argument.type, typedefs = true);
        omit_type := default_value && underlying && (underlying.flags & .BOOL) != 0;

        if argument.output_name {
            if !looks_like_valid_identifier(argument.output_name) return false;
            print_to_builder(builder, ifx omit_type then "% := " else "%: ", argument.output_name);
        }

        if omit_type && !argument.output_name return false;
        if !omit_type && !jai_model_type(builder, argument.type, scope, flags, depth + 1) return false;

        if default_value {
            if !argument.output_name return false;
            if !omit_type append(builder, " = ");

            enum_printed := false;

            if normalized.expression.kind == .LITERAL {
                if !jai_literal_fragment(builder, cast(*Literal) normalized.expression, argument.type, scope, false, *enum_printed) return false;
            } else if !jai_expression_fragment(builder, normalized.expression, scope, false, *enum_printed, depth + 1) return false;
        }
    }

    if function.flags & .VARIADIC {
        if !append_jai_variadic_tail(builder, function.arguments) return false;
    }

    append(builder, ") -> ");

    // A procedure type as the result would take the directives that follow the
    // declaration, so it is written in parentheses.
    result := function.return_type;
    returns_procedure := result != null && (result.type_of_function != null || (result.pointer_to != null && result.pointer_to.type_of_function != null));

    if !returns_procedure return jai_model_type(builder, function.return_type, scope, flags, depth + 1);

    append(builder, "(");
    if !jai_model_type(builder, function.return_type, scope, flags, depth + 1) return false;

    append(builder, ")");

    return !builder.failed;
}

binding_valist_is_opaque :: (function: *Function_Type) -> bool {
    options := gp_current_options();
    if !function || !options || !(options.strip_flags & .FUNCTIONS_WITH_VALIST) return false;
    for argument: function.arguments if argument && is_va_list(argument.type) return true;
    return false;
}

append_jai_variadic_tail :: (builder: *String_Builder, arguments: [] *Declaration) -> bool {
    for suffix: 0..arguments.count {
        name := tprint("varargs_%", suffix);
        clash := false;

        for argument: arguments if argument && argument.output_name == name clash = true;
        if clash continue;
        if arguments.count > 0 append(builder, ", ");

        print_to_builder(builder, "%: ..Any", name);

        return !builder.failed;
    }

    return false;
}
