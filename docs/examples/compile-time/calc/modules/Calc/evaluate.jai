#scope_module

Function :: Named(Builtin);

// Each name needs a procedure called builtin_<name>.
FUNCTION_NAMES :: string.["max", "min", "abs"];

#insert #run function_table();

function_table :: () -> string {
    builder: String_Builder;

    append(*builder, "FUNCTIONS :: Function.[\n");
    for FUNCTION_NAMES print_to_builder(*builder, "    .{ \"%1\", builtin_%1 },\n", it);
    append(*builder, "];\n");

    return builder_to_string(*builder);
}

builtin_max :: (args: [] float64) -> float64 {
    best := args[0];
    for args if it > best best = it;
    return best;
}

builtin_min :: (args: [] float64) -> float64 {
    best := args[0];
    for args if it < best best = it;
    return best;
}

builtin_abs :: (args: [] float64) -> float64 {
    return ifx args[0] < 0 then -args[0] else args[0];
}

evaluate :: (node: *Node) -> float64 {
    if #complete node.kind == {
        case .NUMBER;
            return (cast(*Number_Node) node).value;

        case .BINARY;
            using pair := cast(*Binary_Node) node;
            a := evaluate(left);
            b := evaluate(right);
            result := apply(op, a, b);
            if context.calc_trace print("  % % % -> %\n", a, symbol(op), b, result);

            return result;

        case .CALL;
            call := cast(*Call_Node) node;

            values: [..] float64;
            for call.args array_add(*values, evaluate(it));

            return call.function(values);
    }

    return 0;
}

print_node :: (node: *Node) {
    if #complete node.kind == {
        case .NUMBER;
            print("%", (cast(*Number_Node) node).value);

        case .BINARY;
            pair := cast(*Binary_Node) node;
            print("(");
            print_node(pair.left);
            print(" % ", symbol(pair.op));
            print_node(pair.right);
            print(")");

        case .CALL;
            call := cast(*Call_Node) node;

            print("%(", call.name);
            for call.args {
                if it_index print(", ");
                print_node(it);
            }
            print(")");
    }
}

symbol :: (op: Operator) -> string {
    if #complete op == {
        case .ADD; return "+";
        case .SUBTRACT; return "-";
        case .MULTIPLY; return "*";
        case .DIVIDE; return "/";
        case .POWER; return "^";
    }

    return "?";
}

apply :: (op: Operator, a: float64, b: float64) -> float64 {
    if #complete op == {
        case .ADD; return a + b;
        case .SUBTRACT; return a - b;
        case .MULTIPLY; return a * b;
        case .DIVIDE; return a / b;
        case .POWER; return pow(a, b);
    }

    return 0;
}
