#scope_module

FUNCTIONS :: Function.[
    .{ "max", builtin_max },
    .{ "min", builtin_min },
    .{ "abs", builtin_abs },
];

precedence :: (op: Operator) -> int {
    if #complete op == {
        case .ADD; #through;
        case .SUBTRACT; return 1;
        case .MULTIPLY; #through;
        case .DIVIDE; return 2;
        case .POWER; return 3;
    }

    return 0;
}

evaluate :: (node: *Node) -> int {
    if #complete node.kind == {
        case .NUMBER;
            return (cast(*Number_Node) node).value;
        case .BINARY;
            binary := cast(*Binary_Node) node;
            left := evaluate(binary.left);
            right := evaluate(binary.right);
            result := apply(binary.op, left, right);
            if context.calc_trace print("  % % % -> %\n", left, binary.op, right, result);
            return result;
        case .CALL;
            call := cast(*Call_Node) node;
            values := NewArray(call.args.count, int);
            for call.args values[it_index] = evaluate(it);
            return call.function(values);
    }

    return 0;
}

apply :: (op: Operator, a: int, b: int) -> int {
    if #complete op == {
        case .ADD; return a + b;
        case .SUBTRACT; return a - b;
        case .MULTIPLY; return a * b;
        case .DIVIDE; return a / b;
        case .POWER;
            result := 1;
            for 1..b result *= a;
            return result;
    }

    return 0;
}

builtin_max :: (args: [] int) -> int {
    best := args[0];
    for args if it > best best = it;
    return best;
}

builtin_min :: (args: [] int) -> int {
    best := args[0];
    for args if it < best best = it;
    return best;
}

builtin_abs :: (args: [] int) -> int {
    return ifx args[0] < 0 then -args[0] else args[0];
}
