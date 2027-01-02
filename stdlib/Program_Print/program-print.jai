#load "numbers.jai";
#load "attributes.jai";
#load "assembly.jai";

#scope_module
quoted :: (builder: *Basic.String_Builder, s: string) {
    Basic.append(builder, "\"");
    digits :: "0123456789abcdef";

    for c: s {
        if c == #char "\"" Basic.append(builder, "\\\"");
        else if c == #char "\\" Basic.append(builder, "\\\\");
        else if c == #char "\n" Basic.append(builder, "\\n");
        else if c == #char "\r" Basic.append(builder, "\\r");
        else if c == #char "\t" Basic.append(builder, "\\t");
        else if c < 32 || c >= 127 {
            Basic.append(builder, "\\x");
            Basic.append(builder, digits[c >> 4]);
            Basic.append(builder, digits[c & 15]);
        } else Basic.append(builder, c);
    }

    Basic.append(builder, "\"");
}

// Writes ` @text`, or ` @"text"` where the bare spelling would not read back as the same note.
note_text :: (builder: *Basic.String_Builder, text: string) {
    Basic.append(builder, " @");

    if reads_as_bare_note(text) Basic.append(builder, text);
    else quoted(builder, text);
}

// A bare note ends at a space or a closing bracket, unless a bracket it opened holds it, and
// may not start with a quote or hold an odd number of them.
reads_as_bare_note :: (text: string) -> bool {
    if !text.count || text[0] == #char "\"" return false;

    open: [32] u8;
    depth, quotes: int;
    in_string, escaped: bool;

    for c: text {
        if c == #char "\"" quotes += 1;
        if c == #char "\n" return false;

        if in_string {
            if escaped escaped = false;
            else if c == #char "\\" escaped = true;
            else if c == #char "\"" in_string = false;

            continue;
        }

        if c == #char " " || c == #char "\t" || c == #char "\r" {
            if !depth return false;
        } else if c == #char "\"" {
            if depth in_string = true;
        } else if c == #char "(" || c == #char "[" || c == #char "{" {
            if depth == open.count return false;

            open[depth] = ifx c == #char "(" then #char ")" else ifx c == #char "[" then #char "]" else #char "}";
            depth += 1;
        } else if c == #char ")" || c == #char "]" || c == #char "}" {
            if !depth return false;

            for < 0..depth - 1 if open[it] == c {
                depth = it;
                break;
            }
        }
    }

    return !depth && !(quotes & 1);
}

// Writes the notes of a record, then the space that keeps a following `;` or `,` out of the last one.
append_notes :: (builder: *Basic.String_Builder, notes: [] *C.Code_Note) {
    if !notes.count return;

    for note: notes note_text(builder, note.text);
    Basic.append(builder, " ");
}

// The notes of a declaration that its value does not print itself: a struct's and an enum's node
// list the ones written after its `}` too.
append_declaration_notes :: (builder: *Basic.String_Builder, decl: *C.Code_Declaration) {
    of_value: [] *C.Code_Note;

    if decl.expression {
        if decl.expression.kind == .STRUCT of_value = (cast(*C.Code_Struct) decl.expression).notes;
        else if decl.expression.kind == .ENUM of_value = (cast(*C.Code_Enum) decl.expression).notes;
    }

    left: [..] *C.Code_Note;

    defer Basic.array_free(left);

    for note: decl.notes {
        printed := false;

        for of_value if it.text == note.text printed = true;

        if !printed Basic.array_add(*left, note);
    }

    append_notes(builder, left);
}

using_prefix :: (builder: *Basic.String_Builder, node: *C.Code_Using, bodies: bool, depth: s64) -> bool {
    Basic.append(builder, "using");

    if node.no_parameters Basic.append(builder, ",no_parameters");

    if node.filter_type != .NONE {
        if node.filter_type == .ONLY Basic.append(builder, ",only(");
        else if node.filter_type == .EXCEPT Basic.append(builder, ",except(");
        else if node.filter_type == .MAP Basic.append(builder, ",map(");
        else return false;

        if node.filter_expression {
            if !print_node(builder, node.filter_expression, true, bodies, depth + 1) return false;
        } else {
            // Owned static name syntax is separate from the editable public kind.
            original_filter := syntax_int(node, .STATIC_FILTER);
            if !original_filter return false;
            // A name list and a mapping have different argument grammars.
            if (original_filter == 3) != (node.filter_type == .MAP) return false;

            Basic.append(builder, syntax_string(node, .FILTER_ARGUMENTS));
        }

        Basic.append(builder, ")");
    }

    Basic.append(builder, " ");

    return true;
}

// A named initializer is a member/index path, not a parenthesized value expression.
literal_target :: (builder: *Basic.String_Builder, node: *C.Code_Node, bodies: bool, depth: s64) -> bool {
    if !node || depth > 512 return false;
    if node.kind == .IDENT return print_node(builder, node, true, bodies, depth + 1);
    if node.kind != .BINARY_OPERATOR return false;

    n := cast(*C.Code_Binary_Operator) node;
    if cast(s32) n.operator_type == #char "." {
        if !n.right || n.right.kind != .IDENT return false;
        if !literal_target(builder, n.left, bodies, depth + 1) return false;
        Basic.append(builder, ".");
        return literal_target(builder, n.right, bodies, depth + 1);
    }

    if n.operator_type == .ARRAY_SUBSCRIPT {
        if !literal_target(builder, n.left, bodies, depth + 1) return false;

        Basic.append(builder, "[");
        if !print_node(builder, n.right, true, bodies, depth + 1) return false;

        Basic.append(builder, "]");

        return true;
    }

    return false;
}

// `,scope(s)` after `defer` that names the scope the statement runs at the end of.
scope_flag :: (builder: *Basic.String_Builder, node: *C.Code_Node, bodies: bool, depth: s64) -> bool {
    if !syntax_child(node, .SCOPE) return true;

    Basic.append(builder, ",scope");
    return scope_operand(builder, node, bodies, depth);
}

// `(s)`: the scope a deferred statement or context restoration belongs to, if it names one.
scope_operand :: (builder: *Basic.String_Builder, node: *C.Code_Node, bodies: bool, depth: s64) -> bool {
    scope := syntax_child(node, .SCOPE);
    if !scope return true;

    Basic.append(builder, "(");
    if !print_node(builder, scope, true, bodies, depth) return false;

    Basic.append(builder, ")");

    return true;
}

print_node :: (builder: *Basic.String_Builder, node: *C.Code_Node, skip: bool, bodies: bool, depth: s64) -> bool {
    if !expression_inner(builder, node, skip, bodies, depth) return false;

    notes := syntax_child(node, .STATEMENT_NOTES);
    if notes {
        if notes.kind != .COMMA_SEPARATED_ARGUMENTS return false;

        for arg: (cast(*C.Code_Comma_Separated_Arguments) notes).arguments {
            if !arg.node || arg.node.kind != .NOTE return false;
            note_text(builder, (cast(*C.Code_Note) arg.node).text);
        }

        Basic.append(builder, " ");
    }

    return true;
}

expression_inner :: (builder: *Basic.String_Builder, node: *C.Code_Node, skip: bool, bodies: bool, depth: s64) -> bool { // jailint: allow(cognitive_complexity)
    if !node || depth > 512 return false;
    if syntax_int(node, .INCOMPLETE) return false;

    original_kind := syntax_int(node, .ORIGINAL_KIND);
    if original_kind && original_kind != cast(int) node.kind return false;

    next := depth + 1;

    if node.kind == {
        case .IDENT;
            n := cast(*C.Code_Ident) node;
            if n.flags & .HAS_SCOPE_MODIFIER Basic.append(builder, "`");

            if n.flags & .DEFINES_POLYMORPH_VARIABLE {
                Basic.append(builder, "$");
                if syntax_int(node, .POLY_BAKED) Basic.append(builder, "$");
            }

            Basic.append(builder, n.name);
            restriction := syntax_child(node, .RESTRICTION);
            if restriction {
                Basic.append(builder, "/");
                if syntax_int(node, .INTERFACE) Basic.append(builder, "interface ");
                if !print_node(builder, restriction, false, bodies, next) return false;
            }

            return true;
        case .LITERAL;
            n := cast(*C.Code_Literal) node;
            if n.value_type == .NUMBER {
                if n.value_flags & .FLOAT return floating(builder, n);

                if n.value_flags & .HEX || n.value_flags & .BINARY {
                    magnitude := n._u64;

                    if n.value_flags & .MINUS_SIGN {
                        Basic.append(builder, "-");
                        if magnitude != 0 magnitude = (~magnitude) + 1;
                    }

                    base := 16;

                    if n.value_flags & .BINARY {
                        Basic.append(builder, "0b");
                        base = 2;
                    } else Basic.append(builder, "0x");

                    return Basic.print_to_builder(builder, "%", Basic.formatInt(magnitude, base = base));
                }

                if n.value_flags & .MINUS_SIGN return Basic.print_to_builder(builder, "%", n._s64);

                return Basic.print_to_builder(builder, "%", n._u64);
            }

            if n.value_type == .STRING {
                quoted(builder, n._string);
                return true;
            }

            if n.value_type == .BOOLEAN {
                if n._s64 Basic.append(builder, "true");
                else Basic.append(builder, "false");
                return true;
            }

            if n.value_type == .POINTER && n.pointer_literal_info && n.pointer_literal_info.pointer_literal_type == .CONSTANT_VALUE && !n.pointer_literal_info.data_pointer {
                Basic.append(builder, "null");
                return true;
            }

            if n.value_type == .ARRAY && n.array_literal_info {
                if n.array_literal_info.element_type && !print_node(builder, n.array_literal_info.element_type, true, bodies, next) return false;

                Basic.append(builder, ".[");

                for member, i: n.array_literal_info.array_members {
                    if i > 0 Basic.append(builder, ", ");
                    if !print_node(builder, member, true, bodies, next) return false;
                }

                Basic.append(builder, "]");

                return true;
            }

            if n.value_type == .STRUCT && n.struct_literal_info {
                if n.struct_literal_info.type_expression && !print_node(builder, n.struct_literal_info.type_expression, true, bodies, next) return false;

                Basic.append(builder, ".{");

                for member, i: n.struct_literal_info.arguments {
                    if i > 0 Basic.append(builder, ", ");

                    if member && member.kind == .BINARY_OPERATOR && cast(s32) (cast(*C.Code_Binary_Operator) member).operator_type == #char "=" {
                        assignment := cast(*C.Code_Binary_Operator) member;
                        if !literal_target(builder, assignment.left, bodies, next) return false;
                        Basic.append(builder, " = ");
                        if !print_node(builder, assignment.right, true, bodies, next) return false;
                    } else if !print_node(builder, member, true, bodies, next) return false;
                }

                Basic.append(builder, "}");

                return true;
            }

            if n.value_type == .UNINITIALIZED {
                Basic.append(builder, "---");
                return true;
            }

            return false;
        case .BINARY_OPERATOR;
            n := cast(*C.Code_Binary_Operator) node;
            if n.operator_type == .ARRAY_SUBSCRIPT {
                if !print_node(builder, n.left, false, bodies, next) return false;

                Basic.append(builder, "[");
                if !print_node(builder, n.right, true, bodies, next) return false;

                Basic.append(builder, "]");

                return true;
            }

            op := C.operator_to_string(n.operator_type);

            if op.count == 0 return false;
            if !skip Basic.append(builder, "(");

            // A null left operand is contextual dot syntax, e.g. take(.FIRST).
            // Other binary operators always require both operands.
            if n.left {
                if !print_node(builder, n.left, false, bodies, next) return false;
            } else if cast(s32) n.operator_type != #char "." return false;

            if cast(s32) n.operator_type == #char "." Basic.append(builder, ".");
            else {
                Basic.append(builder, " ");
                Basic.append(builder, op);
                if n.flags & .SHIFT_MARKED_AS_LOGICAL Basic.append(builder, ",logical");
                Basic.append(builder, " ");
            }

            if !print_node(builder, n.right, false, bodies, next) return false;
            if !skip Basic.append(builder, ")");

            return true;
        case .UNARY_OPERATOR;
            n := cast(*C.Code_Unary_Operator) node;
            if n.operator_type == .POSTFIX_DEREFERENCE {
                if !print_node(builder, n.subexpression, false, bodies, next) return false;
                Basic.append(builder, ".*");
                return true;
            }

            op := C.operator_to_string(n.operator_type);

            if op.count == 0 return false;
            if !skip Basic.append(builder, "(");

            Basic.append(builder, op);
            if !print_node(builder, n.subexpression, false, bodies, next) return false;
            if !skip Basic.append(builder, ")");

            return true;
        case .PROCEDURE_CALL;
            n := cast(*C.Code_Procedure_Call) node;
            hint := syntax_int(node, .CALL_HINT);

            if hint == 1 Basic.append(builder, "inline ");
            if hint == 2 Basic.append(builder, "no_inline ");
            if !print_node(builder, n.procedure_expression, false, bodies, next) return false;

            Basic.append(builder, "(");

            for arg, i: n.arguments_unsorted {
                if i > 0 Basic.append(builder, ", ");

                if arg.name {
                    Basic.append(builder, arg.name.name);
                    Basic.append(builder, " = ");
                }

                if arg.expression && arg.expression.node_flags & .EXPRESSION_IS_SPREAD Basic.append(builder, "..");
                if !print_node(builder, arg.expression, true, bodies, next) return false;
            }

            // What follows `,,` changes the context for this call; it is not an argument.
            changes := syntax_child(node, .CONTEXT_ARGUMENTS);
            if changes {
                names := syntax_string(node, .CONTEXT_NAMES);
                if !context_changes(builder, changes, names, bodies, next) return false;
            }

            Basic.append(builder, ")");

            return true;
        case .DECLARATION;
            return declaration(builder, cast(*C.Code_Declaration) node, true, null, true, bodies, next);
        case .COMPOUND_DECLARATION;
            n := cast(*C.Code_Compound_Declaration) node;

            return declaration(builder, n.declaration_properties, true, n, true, bodies, next);
        case .COMMA_SEPARATED_ARGUMENTS;
            n := cast(*C.Code_Comma_Separated_Arguments) node;
            for arg, i: n.arguments {
                if i Basic.append(builder, ", ");
                if !print_node(builder, arg.node, true, bodies, next) return false;
            }

            return true;
        case .DIRECTIVE_EXISTS;
            n := cast(*C.Code_Directive_Exists) node;

            Basic.append(builder, "#exists(");
            if !print_node(builder, n.query_expression, true, bodies, next) return false;

            if n.sync_expression {
                Basic.append(builder, ", ");
                if !print_node(builder, n.sync_expression, true, bodies, next) return false;
            }

            Basic.append(builder, ")");

            return true;
        case .BLOCK;
            n := cast(*C.Code_Block) node;
            if n.block_flags & .NO_ARRAY_BOUNDS_CHECK Basic.append(builder, "#no_abc ");
            if n.block_flags & .NO_ARITHMETIC_OVERFLOW_CHECK Basic.append(builder, "#no_aoc ");

            Basic.append(builder, "{\n");

            for statement: n.statements {
                Basic.append(builder, "    ");
                if !print_node(builder, statement, true, bodies, next) return false;
                Basic.append(builder, ";\n");
            }

            Basic.append(builder, "}");

            return true;
        case .PROCEDURE_HEADER;
            n := cast(*C.Code_Procedure_Header) node;
            block: *C.Code_Block;

            if n.body_or_null block = n.body_or_null.block;

            // A lambda's body runs as far as it can, so as an operand it needs its own parentheses.
            wrap := !skip && syntax_child(node, .LAMBDA_BODY);
            if wrap Basic.append(builder, "(");
            if !procedure(builder, n, block, bodies, next) return false;
            if wrap Basic.append(builder, ")");

            return true;
        case .DIRECTIVE_RUN;
            n := cast(*C.Code_Directive_Run) node;
            body := syntax_child(node, .RUN_BODY);

            if !body && !n.procedure return false;

            if n.flags & .ASSERTION Basic.append(builder, "#assert(");
            else {
                Basic.append(builder, "#run");
                Basic.append(builder, syntax_string(node, .FLAGS));
                Basic.append(builder, " ");
            }

            // Without the source body, `procedure` is a procedure to call.
            if !body {
                Basic.append(builder, "(");
                if !print_node(builder, n.procedure, true, bodies, next) return false;
                Basic.append(builder, ")()");
            } else if !print_node(builder, body, true, bodies, next) return false;

            if n.flags & .ASSERTION {
                message := syntax_child(node, .ASSERT_MESSAGE);
                args := syntax_child(node, .ASSERT_ARGS);

                if message {
                    Basic.append(builder, ", ");
                    if !print_node(builder, message, true, bodies, next) return false;
                }

                if args {
                    Basic.append(builder, ", ");
                    if !print_node(builder, args, true, bodies, next) return false;
                }

                Basic.append(builder, ")");
            }

            return true;
        case .DIRECTIVE_MODIFY;
            n := cast(*C.Code_Directive_Modify) node;

            Basic.append(builder, "#modify ");
            return print_node(builder, n.block, true, bodies, next);
        case .ENUM;
            n := cast(*C.Code_Enum) node;
            if n.is_flags Basic.append(builder, "enum_flags ");
            else Basic.append(builder, "enum ");
            if n.internal_type_inst && !print_node(builder, n.internal_type_inst, true, bodies, next) return false;
            if n.marked_as_complete Basic.append(builder, " #complete ");
            if n.marked_as_specified Basic.append(builder, " #specified ");
            if !n.block return false;

            if !enum_block(builder, n.block, bodies, next) return false;

            append_notes(builder, n.notes);

            return true;
        case .STRUCT;
            n := cast(*C.Code_Struct) node;
            if n.textual_flags & .UNION Basic.append(builder, "union ");
            else Basic.append(builder, "struct ");

            if n.textual_flags & .UNION_IS_TAGGED {
                tag := syntax_child(node, .UNION_TAG);
                if !tag || !print_node(builder, tag, true, bodies, next) return false;
                Basic.append(builder, " ");
            }

            if n.arguments_block {
                Basic.append(builder, "(");

                for argument, i: n.arguments_block.statements {
                    if i Basic.append(builder, ", ");
                    if !print_node(builder, argument, true, bodies, next) return false;
                }

                Basic.append(builder, ") ");
            }

            if n.textual_flags & .NO_PADDING Basic.append(builder, "#no_padding ");
            if n.textual_flags & .TYPE_INFO_NONE Basic.append(builder, "#type_info_none ");
            if n.textual_flags & .TYPE_INFO_NO_SIZE_COMPLAINT Basic.append(builder, "#type_info_no_size_complaint ");
            if n.textual_flags & .TYPE_INFO_PROCEDURES_ARE_VOID_POINTERS Basic.append(builder, "#type_info_procedures_are_void_pointers ");

            alignment := syntax_child(node, .ALIGNMENT);
            if n.alignment > 0 Basic.print_to_builder(builder, "#align % ", n.alignment);
            else if alignment {
                Basic.append(builder, "#align ");
                if !print_node(builder, alignment, false, bodies, next) return false;
                Basic.append(builder, " ");
            }

            if n.modify_directives.count > 1 return false;

            for modify: n.modify_directives {
                if !print_node(builder, modify, true, bodies, next) return false;
                Basic.append(builder, " ");
            }

            if !print_node(builder, n.block, true, bodies, next) return false;

            append_notes(builder, n.notes);

            return true;
        case .PROCEDURE_BODY;
            n := cast(*C.Code_Procedure_Body) node;

            return procedure(builder, n.header, n.block, bodies, next);
        case .RETURN;
            n := cast(*C.Code_Return) node;
            if n.return_flags & .IS_BACKTICKED Basic.append(builder, "`");

            Basic.append(builder, "return");
            if n.return_flags & .MACRO_CONSTANT Basic.append(builder, ",macro_constant");

            for arg, i: n.arguments_unsorted {
                if i == 0 Basic.append(builder, " ");
                else Basic.append(builder, ", ");

                if arg.name {
                    Basic.append(builder, arg.name.name);
                    Basic.append(builder, " = ");
                }

                if arg.expression && arg.expression.node_flags & .EXPRESSION_IS_SPREAD Basic.append(builder, "..");
                if !print_node(builder, arg.expression, true, bodies, next) return false;
            }

            return true;
        case .CONTEXT;
            Basic.append(builder, "context");
            return true;
        case .TYPE_INSTANTIATION;
            n := cast(*C.Code_Type_Instantiation) node;
            if n.inst_flags & .VARARGS Basic.append(builder, "..");
            if n.inst_flags & .TYPE_DIRECTIVE Basic.append(builder, "#type ");
            if n.inst_flags & .TYPE_DIRECTIVE_DISTINCT Basic.append(builder, "#type,distinct ");
            if n.inst_flags & .TYPE_DIRECTIVE_ISA Basic.append(builder, "#type,isa ");

            if n.pointer_to {
                Basic.append(builder, "*");
                return print_node(builder, n.pointer_to, true, bodies, next);
            }

            if n.array_element_type {
                Basic.append(builder, "[");
                if n.inst_flags & .RESIZABLE Basic.append(builder, "..");
                else if n.array_dimension && !print_node(builder, n.array_dimension, true, bodies, next) return false;

                Basic.append(builder, "] ");

                return print_node(builder, n.array_element_type, true, bodies, next);
            }

            if n.type_directive_target return print_node(builder, n.type_directive_target, true, bodies, next);
            if n.type_valued_expression return print_node(builder, n.type_valued_expression, true, bodies, next);

            return false;
        case .CAST;
            n := cast(*C.Code_Cast) node;

            if !skip Basic.append(builder, "(");

            implicit := n.cast_flags & .IS_AUTO;

            Basic.append(builder, ifx implicit then "xx" else "cast");
            if n.cast_flags & .NO_BOUNDS_CHECK Basic.append(builder, ",no_check");
            if n.cast_flags & .TRUNCATE Basic.append(builder, ",truncate");
            if n.cast_flags & .FORCE Basic.append(builder, ",force");

            if implicit Basic.append(builder, " ");
            else {
                Basic.append(builder, "(");
                if !print_node(builder, n.target_type, true, bodies, next) return false;

                Basic.append(builder, ") ");
            }

            if !print_node(builder, n.expression, false, bodies, next) return false;
            if !skip Basic.append(builder, ")");

            return true;
        case .DEFER;
            n := cast(*C.Code_Defer) node;
            if n.is_backticked Basic.append(builder, "`");

            Basic.append(builder, "defer");
            if !scope_flag(builder, node, bodies, next) return false;

            Basic.append(builder, " ");

            return print_node(builder, n.block, true, bodies, next);
        case .IF;
            n := cast(*C.Code_If) node;
            if n.if_flags & .IS_IFX {
                if !skip Basic.append(builder, "(");
                if n.if_flags & .IS_STATIC Basic.append(builder, "#ifx ");
                else Basic.append(builder, "ifx ");
                if !print_node(builder, n.condition, false, bodies, next) return false;

                if n.then_block {
                    Basic.append(builder, " then ");
                    if !value_block(builder, n.then_block, bodies, next) return false;
                }

                if n.else_block {
                    Basic.append(builder, " else ");
                    if !value_block(builder, n.else_block, bodies, next) return false;
                }

                if !skip Basic.append(builder, ")");

                return true;
            }

            if n.if_flags & .IS_STATIC Basic.append(builder, "#if ");
            else Basic.append(builder, "if ");
            if !print_node(builder, n.condition, true, bodies, next) return false;
            if n.if_flags & .IS_SWITCH_STATEMENT Basic.append(builder, " ==");
            if n.if_flags & .MARKED_AS_COMPLETE Basic.append(builder, " #complete");

            Basic.append(builder, " ");
            if !print_node(builder, n.then_block, true, bodies, next) return false;

            if n.else_block {
                Basic.append(builder, " else ");
                return print_node(builder, n.else_block, true, bodies, next);
            }

            return true;
        case .CASE;
            n := cast(*C.Code_Case) node;

            Basic.append(builder, "case");

            if n.condition {
                Basic.append(builder, " ");
                if !print_node(builder, n.condition, true, bodies, next) return false;
            }

            Basic.append(builder, ";\n");
            if n.then_block && !statements(builder, n.then_block, bodies, next) return false;
            if n.marked_as_fallthrough Basic.append(builder, "#through");

            return true;
        case .FOR;
            n := cast(*C.Code_For) node;

            Basic.append(builder, "for ");
            Basic.append(builder, syntax_string(node, .FLAGS));

            if n.want_replacement_for_expansion {
                Basic.append(builder, ":");
                if !print_node(builder, n.want_replacement_for_expansion, true, bodies, next) return false;
                Basic.append(builder, " ");
            }

            if n.want_pointer_expression {
                Basic.append(builder, "*=");
                if !print_node(builder, n.want_pointer_expression, false, bodies, next) return false;
                Basic.append(builder, " ");
            } else if n.for_flags & .POINTER Basic.append(builder, "* ");

            if n.want_reverse_expression {
                Basic.append(builder, "<=");
                if !print_node(builder, n.want_reverse_expression, false, bodies, next) return false;
                Basic.append(builder, " ");
            } else if n.for_flags & .REVERSE Basic.append(builder, "< ");

            if n.ident_it {
                if !print_node(builder, n.ident_it, true, bodies, next) return false;

                if n.ident_it_index {
                    Basic.append(builder, ", ");
                    if !print_node(builder, n.ident_it_index, true, bodies, next) return false;
                }

                Basic.append(builder, ": ");
            } else if n.ident_it_index return false;

            if !print_node(builder, n.iteration_expression, false, bodies, next) return false;

            if n.iteration_expression_right {
                Basic.append(builder, " .. ");
                if !print_node(builder, n.iteration_expression_right, false, bodies, next) return false;
            }

            Basic.append(builder, " ");

            return print_node(builder, n.block, true, bodies, next);
        case .WHILE;
            n := cast(*C.Code_While) node;

            Basic.append(builder, "while ");
            label := syntax_string(node, .LABEL);
            if label.count {
                bound := syntax_int(node, .BIND_LABEL);

                if !bound Basic.append(builder, ":");
                if syntax_int(node, .BACKTICK_LABEL) Basic.append(builder, "`");

                // A bound name is written by its declaration, which is the condition.
                if !bound {
                    Basic.append(builder, label);
                    Basic.append(builder, " ");
                }
            }

            if !print_node(builder, n.condition, true, bodies, next) return false;

            Basic.append(builder, " ");

            return print_node(builder, n.block, true, bodies, next);
        case .DIRECTIVE_CODE;
            n := cast(*C.Code_Directive_Code) node;
            if n.code_flags & .NULL {
                Basic.append(builder, "#code,null");
                return true;
            }

            Basic.append(builder, ifx n.code_flags & .TYPED then "#code,typed " else "#code ");

            return print_node(builder, n.expression, true, bodies, next);
        case .DIRECTIVE_BYTES;
            Basic.append(builder, "#bytes ");
            return print_node(builder, (cast(*C.Code_Directive_Bytes) node).expression, false, bodies, next);
        case .DIRECTIVE_THIS;
            Basic.append(builder, "#this");
            return true;
        case .DIRECTIVE_COMPILE_TIME;
            Basic.append(builder, "#compile_time");
            return true;
        case .DIRECTIVE_LOCATION;
            n := cast(*C.Code_Directive_Location) node;
            if syntax_int(node, .CALLER_CODE) Basic.append(builder, "#caller_code");
            else if n.is_caller_location Basic.append(builder, "#caller_location");
            else {
                Basic.append(builder, "#location");

                if n.expression {
                    Basic.append(builder, "(");
                    if !print_node(builder, n.expression, true, bodies, next) return false;
                    Basic.append(builder, ")");
                }
            }

            return true;
        case .DIRECTIVE_PROCEDURE_NAME;
            n := cast(*C.Code_Directive_Procedure_Name) node;

            Basic.append(builder, "#procedure_name");

            if n.argument {
                Basic.append(builder, "(");
                if !print_node(builder, n.argument, true, bodies, next) return false;
                Basic.append(builder, ")");
            }

            return true;
        case .DIRECTIVE_ADD_CONTEXT;
            Basic.append(builder, "#add_context ");
            return print_node(builder, (cast(*C.Code_Directive_Add_Context) node).expression, true, bodies, next);
        case .DIRECTIVE_PLACE;
            Basic.append(builder, "#place ");
            return print_node(builder, syntax_child(node, .OPERAND), true, bodies, next);
        case .DIRECTIVE_OVERLAY;
            n := cast(*C.Code_Directive_Overlay) node;

            Basic.append(builder, "#overlay(");
            if !print_node(builder, n.target_expression, true, bodies, next) return false;

            Basic.append(builder, ")");

            if n.declaration_or_using {
                Basic.append(builder, " ");
                return print_node(builder, n.declaration_or_using, true, bodies, next);
            }

            return true;
        case .DIRECTIVE_BAKE;
            n := cast(*C.Code_Directive_Bake) node;
            if n.bake_type == .CONSTANTS_BAKE Basic.append(builder, "#bake_constants ");
            else if n.bake_type == .PARAMETER_VALUE_BAKE Basic.append(builder, "#bake_arguments ");
            else if n.bake_type == .DYNAMIC_SPECIALIZE Basic.append(builder, "#dynamic_specialize ");
            else return false;

            return print_node(builder, n.procedure_call, true, bodies, next);
        case .DIRECTIVE_MODULE_PARAMETERS;
            n := cast(*C.Code_Directive_Module_Parameters) node;

            Basic.append(builder, "#module_parameters ");
            if !print_node(builder, n.module_parameters, true, bodies, next) return false;

            if n.program_parameters {
                Basic.append(builder, " ");
                if !print_node(builder, n.program_parameters, true, bodies, next) return false;
            }

            if n.common_code {
                Basic.append(builder, " ");
                return print_node(builder, n.common_code, true, bodies, next);
            }

            return true;
        case .PLACEHOLDER;
            name := syntax_string(node, .DIRECTIVE_NAME);
            if name.count == 0 return false;

            Basic.append(builder, "#");
            Basic.append(builder, name);
            Basic.append(builder, syntax_string(node, .FLAGS));
            args := syntax_child(node, .DIRECTIVE_ARGS);

            if args {
                Basic.append(builder, " ");
                return print_node(builder, args, true, bodies, next);
            }

            return true;
        case .ASM;
            return assembly(builder, node, next);
        case .DIRECTIVE_INSERT;
            n := cast(*C.Code_Directive_Insert) node;

            Basic.append(builder, "#insert");
            Basic.append(builder, syntax_string(node, .FLAGS));

            if n.scope_redirection {
                Basic.append(builder, ",scope(");
                if !print_node(builder, n.scope_redirection, true, bodies, next) return false;
                Basic.append(builder, ") ");
            }

            Basic.append(builder, " ");

            if n.break_replacement || n.continue_replacement || n.remove_replacement {
                Basic.append(builder, "(");
                separator := false;

                if n.break_replacement {
                    Basic.append(builder, "break = ");
                    if !print_node(builder, n.break_replacement, true, bodies, next) return false;
                    separator = true;
                }

                if n.continue_replacement {
                    if separator Basic.append(builder, ", ");
                    Basic.append(builder, "continue = ");
                    if !print_node(builder, n.continue_replacement, true, bodies, next) return false;
                    separator = true;
                }

                if n.remove_replacement {
                    if separator Basic.append(builder, ", ");
                    Basic.append(builder, "remove = ");
                    if !print_node(builder, n.remove_replacement, true, bodies, next) return false;
                }

                Basic.append(builder, ") ");
            }

            return print_node(builder, n.expression, true, bodies, next);
        case .PUSH_CONTEXT;
            n := cast(*C.Code_Push_Context) node;
            if n.push_context_flags & .IS_BACKTICKED Basic.append(builder, "`");

            Basic.append(builder, "push_context");

            if n.push_context_flags & .DEFER_POP {
                Basic.append(builder, ",defer_pop");
                if !scope_operand(builder, node, bodies, next) return false;
            }

            Basic.append(builder, " ");
            bare := syntax_int(node, .CONTEXT_BARE) && n.to_push == syntax_child(node, .ORIGINAL_CONTEXT);
            if n.to_push && !bare && !print_node(builder, n.to_push, false, bodies, next) return false;

            if n.push_context_flags & .DEFER_POP {
                // The block holds the statements that follow this one in the source.
                if n.block for statement: n.block.statements {
                    Basic.append(builder, ";\n");
                    if !print_node(builder, statement, true, bodies, next) return false;
                }
            } else if n.block {
                Basic.append(builder, " ");
                if !print_node(builder, n.block, true, bodies, next) return false;
            }

            return true;
        case .DIRECTIVE_LOAD;
            Basic.append(builder, "#load ");
            quoted(builder, (cast(*C.Code_Directive_Load) node).short_name);
            return true;
        case .DIRECTIVE_IMPORT;
            n := cast(*C.Code_Directive_Import) node;

            if syntax_int(node, .USING) {
                if !private_using(builder, node, bodies, next) return false;
            }

            alias := syntax_string(node, .ALIAS);
            if alias.count {
                Basic.append(builder, alias);
                Basic.append(builder, " :: ");
            }

            Basic.append(builder, "#import");
            kind := syntax_int(node, .IMPORT_KIND);
            if kind == 1 Basic.append(builder, ",file");
            if kind == 2 Basic.append(builder, ",dir");
            if kind == 3 Basic.append(builder, ",string");

            Basic.append(builder, syntax_string(node, .FLAGS));
            Basic.append(builder, " ");
            quoted(builder, n.name);

            calls: [2] *C.Code_Procedure_Call = .[n.module_parameters_call, n.program_parameters_call];

            if n.program_parameters_call && !n.module_parameters_call Basic.append(builder, "()");

            for call: calls {
                if !call continue;

                Basic.append(builder, "(");

                for arg, i: call.arguments_unsorted {
                    if i Basic.append(builder, ", ");

                    if arg.name {
                        Basic.append(builder, arg.name.name);
                        Basic.append(builder, " = ");
                    }

                    if !print_node(builder, arg.expression, true, bodies, next) return false;
                }

                Basic.append(builder, ")");
            }

            return true;
        case .DIRECTIVE_THROUGH;
            Basic.append(builder, "#through");
            return true;
        case .DIRECTIVE_SET_SCOPE;
            n := cast(*C.Code_Directive_Set_Scope) node;
            if n.scope_type == .EXPORT Basic.append(builder, "#scope_export");
            else if n.scope_type == .FILE Basic.append(builder, "#scope_file");
            else if n.scope_type == .INTERNAL Basic.append(builder, "#scope_module");
            else return false;

            return true;
        case .DIRECTIVE_GET_SCOPE;
            n := cast(*C.Code_Directive_Get_Scope) node;
            name: string;

            if n.get_scope_type == {
                case .CURRENT; name = "scope_current";
                case .IDENT; name = "scope_ident";
                case .ARGUMENTS; name = "scope_arguments";
                case .RETURNS; name = "scope_returns";
                case .CONSTANTS; name = "scope_constants";
                case .BODY; name = "scope_body";
                case .PARENT; name = "scope_parent";
                case .CALLER; name = "scope_caller";
                case .MAKE; name = "scope_make";
                case; return false;
            }

            Basic.append(builder, "#");
            Basic.append(builder, name);

            if n.argument {
                Basic.append(builder, "(");
                if !print_node(builder, n.argument, true, bodies, next) return false;
                Basic.append(builder, ")");
            }

            return true;
        case .DIRECTIVE_BIND_SCOPE;
            n := cast(*C.Code_Directive_Bind_Scope) node;

            Basic.append(builder, "#scope_bind(");
            if !print_node(builder, n.scope_argument, true, bodies, next) return false;

            Basic.append(builder, ")(");

            for n.idents {
                if it_index > 0 Basic.append(builder, ", ");
                if !print_node(builder, it, true, bodies, next) return false;
            }

            Basic.append(builder, ")");

            return true;
        case .USING;
            n := cast(*C.Code_Using) node;
            if !using_prefix(builder, n, bodies, next) return false;

            return print_node(builder, n.expression, true, bodies, next);
        case .LOOP_CONTROL;
            n := cast(*C.Code_Loop_Control) node;
            if n.control_type == .BREAK Basic.append(builder, "break");
            else if n.control_type == .CONTINUE Basic.append(builder, "continue");
            else Basic.append(builder, "remove");

            if n.target_ident {
                Basic.append(builder, " ");
                Basic.append(builder, n.target_ident.name);
            }

            return true;
        case; // Other members deliberately do nothing.
    }

    return false;
}

// The context changes written after `,,` in a call. `names` holds each one's parameter name
// (empty when it is positional), separated by commas, in the order of the changes.
context_changes :: (builder: *Basic.String_Builder, changes: *C.Code_Node, names: string, bodies: bool, depth: s64) -> bool {
    start := 0;
    index := 0;

    while true {
        end := start;
        while end < names.count && names[end] != #char "," end += 1;

        node := changes;

        if changes.kind == .COMMA_SEPARATED_ARGUMENTS {
            list := cast(*C.Code_Comma_Separated_Arguments) changes;
            if index >= list.arguments.count return false;
            node = list.arguments[index].node;
        } else if index > 0 return false;

        Basic.append(builder, " ,, ");

        if end > start {
            Basic.append(builder, string.{ end - start, names.data + start });
            Basic.append(builder, " = ");
        }

        if !print_node(builder, node, true, bodies, depth) return false;

        index += 1;
        if end >= names.count break;

        start = end + 1;
    }

    return true;
}

declaration :: (builder: *Basic.String_Builder, decl: *C.Code_Declaration, print_using: bool, compound: *C.Code_Compound_Declaration, print_type: bool, bodies: bool, depth: s64, parameter := false) -> bool { // jailint: allow(cognitive_complexity)
    if !decl || depth > 512 return false;
    if syntax_int(decl, .INCOMPLETE) return false;

    tag := syntax_child(decl, .UNION_TAG);
    if tag {
        if !print_node(builder, tag, true, bodies, depth + 1) return false;
        Basic.append(builder, " ,, ");
    }

    if decl.flags & .IS_MARKED_AS_AS Basic.append(builder, "#as ");

    if print_using && syntax_int(decl, .USING) {
        if !private_using(builder, decl, bodies, depth + 1) return false;
    }

    if !compound && decl.name.count == 0 {
        if decl.type_inst && !print_node(builder, decl.type_inst, true, bodies, depth + 1) return false;

        if decl.expression {
            Basic.append(builder, " = ");
            return print_node(builder, decl.expression, true, bodies, depth + 1);
        }

        return decl.type_inst != null;
    }

    if compound {
        if !compound.comma_separated_assignment return false;

        assigns := false;

        for arg: compound.comma_separated_assignment.arguments {
            if arg.modifier == .ASSIGN assigns = true;
        }

        // Targets that are only declared print as `a, b := value`. Once an existing variable
        // is assigned too, every element but the last carries its own marker (`:` after a
        // declared name, `=` after an assigned target) and the last shares the `=` that
        // introduces the values: `a:, existing = value`, `existing =, b: int = value`.
        arguments := compound.comma_separated_assignment.arguments;
        for arg, i: arguments {
            last := i == arguments.count - 1;

            if i Basic.append(builder, ", ");
            if !arg.node return false;

            if arg.modifier == .DECLARE {
                if arg.node.kind != .DECLARATION return false;

                member := cast(*C.Code_Declaration) arg.node;
                if member.flags & .HAS_SCOPE_MODIFIER Basic.append(builder, "`");

                Basic.append(builder, member.name);

                if assigns {
                    Basic.append(builder, ":");

                    type_inst := member.type_inst;
                    if !type_inst && last type_inst = decl.type_inst;

                    if print_type && type_inst {
                        Basic.append(builder, " ");
                        if !print_node(builder, type_inst, true, bodies, depth + 1) return false;
                    }
                }
            } else if arg.modifier == .ASSIGN {
                if !print_node(builder, arg.node, true, bodies, depth + 1) return false;
                if assigns && !last Basic.append(builder, " =");
            } else return false;
        }

        if assigns {
            if !decl.expression return false;

            Basic.append(builder, " = ");
            return print_node(builder, decl.expression, true, bodies, depth + 1);
        }
    } else {
        if decl.flags & .HAS_SCOPE_MODIFIER Basic.append(builder, "`");
        Basic.append(builder, decl.name);
    }

    typed := print_type && decl.type_inst;
    constant := !parameter && decl.flags & .IS_CONSTANT;
    value := decl.expression;
    alias := syntax_child(decl, .ALIAS_EXPRESSION);

    if alias && value == syntax_child(decl, .INITIAL_EXPRESSION) value = alias;

    // `:=` is one token: a list of return values does not take `: =`.
    infer := !typed && !constant && (value || (!decl.expression && decl.flags & .IS_UNINITIALIZED));

    Basic.append(builder, ifx infer then " :" else ":");

    if typed {
        Basic.append(builder, " ");
        if !print_node(builder, decl.type_inst, true, bodies, depth + 1) return false;
    }

    if value {
        if constant Basic.append(builder, ": ");
        else Basic.append(builder, ifx infer then "= " else " = ");
        if !print_node(builder, value, true, bodies, depth + 1) return false;
    }

    if !decl.expression && decl.flags & .IS_UNINITIALIZED Basic.append(builder, ifx infer then "= ---" else " = ---");

    if decl.alignment_expression {
        Basic.append(builder, " #align ");
        if !print_node(builder, decl.alignment_expression, false, bodies, depth + 1) return false;
    }

    Basic.append(builder, syntax_string(decl, .FLAGS));

    // The name belongs to `#program_export`, the last of the flags.
    if syntax_int(decl, .EXPORT_NAMED) {
        Basic.append(builder, " ");
        quoted(builder, syntax_string(decl, .EXPORT_NAME));
    }

    if syntax_int(decl, .FOREIGN) {
        // Only `#elsewhere` gives a variable a library, and that word is already among its flags.

        library := syntax_child(decl, .FOREIGN_LIBRARY);
        if library {
            Basic.append(builder, " ");
            if !print_node(builder, library, true, bodies, depth + 1) return false;
        }

        if syntax_int(decl, .FOREIGN_NAMED) {
            Basic.append(builder, " ");
            quoted(builder, syntax_string(decl, .FOREIGN_SYMBOL));
        }
    }

    // A procedure prints its own notes.
    if !decl.expression || decl.expression.kind != .PROCEDURE_HEADER append_declaration_notes(builder, decl);

    return true;
}

collect :: (message: *C.Message) {
    if !message || message.kind != .TYPECHECKED return;

    typed := cast(*C.Message_Typechecked) message;
    for item: typed.declarations {
        decl := item.expression;
        filename := C.get_filename(decl);

        if filename.count == 0 continue;

        index: s64 = -1;

        for file, i: files if file.name == filename {
            index = i;
            break;
        }

        if index < 0 {
            Basic.array_add(*files, File_Group.{ name = Basic.copy_string(filename) });
            index = files.count - 1;
        }

        Basic.array_add(*files[index].declarations, decl);
    }
}

// `pp_<basename>.txt`, or with `_2`, `_3` and so on when a file of the same name in another folder took it.
output_name :: (basename: string, taken: [] string) -> string {
    name := Basic.sprint("pp_%.txt", basename);
    number := 1;

    while true {
        used := false;

        for taken if it == name used = true;

        if !used return name;

        number += 1;
        Basic.free(name);
        name = Basic.sprint("pp_%_%.txt", basename, number);
    }

    return name;
}

finish :: (bodies: bool) {
    File :: #import "File";
    outputs: [..] string;

    defer {
        for outputs Basic.free(it);
        Basic.array_free(outputs);
    }

    for *file: files {
        builder: Basic.String_Builder;

        Basic.init_string_builder(*builder);

        for decl: file.declarations {
            if !declaration(*builder, decl, true, null, true, bodies, 0) {
                Basic.append(*builder, " /* expression not printed */");
            }

            Basic.append(*builder, ";\n");
        }

        basename := C.get_basename_and_path(file.name);
        output := output_name(basename, outputs);

        Basic.array_add(*outputs, output);
        text := Basic.builder_to_string(*builder);
        success := File.write_entire_file(output, text);

        Basic.assert(success, "Program_Print could not write %", output);
        Basic.free(text);
        Basic.free_buffers(*builder);
        Basic.array_free(file.declarations);
        Basic.free(file.name);
    }

    Basic.array_reset(*files);
}

#scope_file
C :: #import "Compiler";
Basic :: #import "Basic";

File_Group :: struct {
    name: string;
    declarations: [..] *C.Code_Declaration;
}

files: [..] File_Group;

private_using :: (builder: *Basic.String_Builder, node: *C.Code_Node, bodies: bool, depth: int) -> bool {
    Basic.append(builder, "using");
    filter := syntax_child(node, .FILTER_EXPRESSION);
    if filter {
        kind := syntax_int(node, .FILTER_KIND);
        if kind == 1 Basic.append(builder, ",only(");
        else if kind == 2 Basic.append(builder, ",except(");
        else if kind == 3 Basic.append(builder, ",map(");
        else return false;
        if !print_node(builder, filter, true, bodies, depth + 1) return false;

        Basic.append(builder, ")");
    } else Basic.append(builder, syntax_string(node, .FILTER));

    Basic.append(builder, " ");

    return true;
}

statements :: (builder: *Basic.String_Builder, block: *C.Code_Block, bodies: bool, depth: int) -> bool {
    for statement: block.statements {
        if !print_node(builder, statement, true, bodies, depth + 1) return false;
        Basic.append(builder, ";\n");
    }

    return true;
}

value_block :: (builder: *Basic.String_Builder, block: *C.Code_Block, bodies: bool, depth: int) -> bool {
    if block.statements.count == 1 return print_node(builder, block.statements[0], false, bodies, depth + 1);
    return print_node(builder, block, true, bodies, depth + 1);
}

enum_block :: (builder: *Basic.String_Builder, block: *C.Code_Block, bodies: bool, depth: int) -> bool {
    if depth > 512 return false;

    Basic.append(builder, "{\n");

    for member: block.statements {
        if member.kind == .DECLARATION {
            declaration := cast(*C.Code_Declaration) member;

            Basic.append(builder, declaration.name);

            if declaration.expression {
                Basic.append(builder, " :: ");
                if !print_node(builder, declaration.expression, true, bodies, depth + 1) return false;
            }

            append_declaration_notes(builder, declaration);
        } else if member.kind == .IF {
            condition := cast(*C.Code_If) member;

            Basic.append(builder, "#if ");
            if !print_node(builder, condition.condition, true, bodies, depth + 1) return false;

            Basic.append(builder, " ");
            if !enum_block(builder, condition.then_block, bodies, depth + 1) return false;

            if condition.else_block {
                Basic.append(builder, " else ");
                if !enum_block(builder, condition.else_block, bodies, depth + 1) return false;
            }
        } else if !print_node(builder, member, true, bodies, depth + 1) return false;

        Basic.append(builder, ";\n");
    }

    Basic.append(builder, "}");

    return true;
}

procedure :: (builder: *Basic.String_Builder, n: *C.Code_Procedure_Header, block: *C.Code_Block, bodies: bool, depth: int) -> bool {
    if !n || depth > 512 return false;

    node: *C.Code_Node = n;
    next := depth + 1;
    lambda := syntax_child(node, .LAMBDA_BODY);

    Basic.append(builder, "(");

    for arg, i: n.arguments {
        if i > 0 Basic.append(builder, ", ");

        for using_node: n.parameter_usings {
            if !using_node.expression || using_node.expression.kind != .IDENT return false;
            ident := cast(*C.Code_Ident) using_node.expression;
            if ident.name == arg.name && !using_prefix(builder, using_node, bodies, next) return false;
        }

        if arg.flags & .IS_MARKED_AS_DISCARD Basic.append(builder, "#discard ");
        if arg.flags & .AUTO_VALUE_BAKE Basic.append(builder, "$$");
        else if arg.flags & .IS_CONSTANT Basic.append(builder, "$");
        if lambda && !arg.type_inst Basic.append(builder, arg.name);
        // Parameter usings above carry the public filter graph. Repeating the
        // declaration's private using marker would overwrite that filter on parse.
        else if !declaration(builder, arg, false, null, true, bodies, next, true) return false;
    }

    Basic.append(builder, ")");

    if lambda {
        Basic.append(builder, " => ");
        return print_node(builder, lambda, true, bodies, next);
    }

    if n.returns.count > 0 {
        Basic.append(builder, " -> (");

        for arg, i: n.returns {
            if i > 0 Basic.append(builder, ", ");
            if !declaration(builder, arg, false, null, true, bodies, next) return false;
            if syntax_int(arg, .RETURN_MUST) Basic.append(builder, " #must");
        }

        Basic.append(builder, ")");
    }

    if n.procedure_flags & .C_CALL Basic.append(builder, " #c_call");
    if n.procedure_flags & .SYNTACTICALLY_MARKED_AS_NO_CONTEXT Basic.append(builder, " #no_context");
    if n.procedure_flags & .MACRO Basic.append(builder, " #expand");
    if n.procedure_flags & .NO_DEBUG Basic.append(builder, " #no_debug");
    if n.procedure_flags & .SYMMETRIC Basic.append(builder, " #symmetric");
    if n.procedure_flags & .CPP_METHOD Basic.append(builder, " #cpp_method");
    if n.procedure_flags & .NO_CALL Basic.append(builder, " #no_call");
    if n.procedure_flags & .SYNTACTICALLY_MARKED_AS_INLINE_YES Basic.append(builder, " inline");
    if n.procedure_flags & .SYNTACTICALLY_MARKED_AS_INLINE_NO Basic.append(builder, " no_inline");

    if n.procedure_flags & .SYNTACTICALLY_MARKED_AS_COMPILER || n.procedure_flags & .INTRINSIC {
        if n.procedure_flags & .INTRINSIC Basic.append(builder, " #intrinsic");
        else Basic.append(builder, " #compiler");

        builtin := syntax_string(node, .BUILTIN_NAME);
        if builtin.count {
            Basic.append(builder, " ");
            quoted(builder, builtin);
        }
    }

    if n.procedure_flags & .DEPRECATED {
        Basic.append(builder, " #deprecated");

        if n.deprecation_string.count || syntax_int(node, .DEPRECATION_NAMED) {
            Basic.append(builder, " ");
            quoted(builder, n.deprecation_string);
        }
    }

    // `ELSEWHERE` marks a `#foreign` procedure too; the syntax flag says which was written.
    if syntax_int(node, .FOREIGN) || n.procedure_flags & .ELSEWHERE {
        if syntax_int(node, .FOREIGN) Basic.append(builder, " #foreign");
        else Basic.append(builder, " #elsewhere");

        if n.library_identifier {
            Basic.append(builder, " ");
            if !print_node(builder, n.library_identifier, true, bodies, next) return false;
        }

        if n.foreign_function_name.count || syntax_int(node, .FOREIGN_NAMED) {
            Basic.append(builder, " ");
            quoted(builder, n.foreign_function_name);
        }
    }

    Basic.append(builder, syntax_string(node, .FLAGS));

    if syntax_int(node, .PROGRAM_EXPORT) {
        Basic.append(builder, " #program_export");

        if syntax_int(node, .EXPORT_NAMED) {
            Basic.append(builder, " ");
            quoted(builder, syntax_string(node, .EXPORT_NAME));
        }
    }

    if n.modify_directives.count > 1 return false;

    for modify: n.modify_directives {
        Basic.append(builder, " ");
        if !print_node(builder, modify, true, bodies, next) return false;
    }

    if bodies && block {
        Basic.append(builder, " ");
        if !print_node(builder, block, true, bodies, next) return false;
    }

    append_notes(builder, n.notes);

    return true;
}
