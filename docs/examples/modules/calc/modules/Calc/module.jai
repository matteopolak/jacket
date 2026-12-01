// Evaluates arithmetic with variables and functions: `calculate("2 * (width + 1)", variables)`.
#module_parameters(SHOW_TOKENS := false);

#import "Basic";

#load "tokenize.jai";
#load "parse.jai";
#load "evaluate.jai";

#add_context calc_trace: bool;

// One entry of a table looked up by name.
Named :: struct(T: Type) {
    name: string;
    value: T;
}

Builtin :: #type (args: [] int) -> int;

Variable :: Named(int);

calculate :: (source: string, variables: [] Variable) -> result: int, error: string {
    tokens := tokenize(source);
    defer array_free(tokens);

    #if SHOW_TOKENS {
        for tokens print("% `%`\n", it.kind, it.text);
    }

    parser := Parser.{ tokens = tokens, variables = variables };
    tree := parse_expression(*parser);
    if tree && peek(*parser).kind != .END fail(*parser, "expected an operator");
    if parser.error return 0, format_error(source, parser.error_at, parser.error);

    return evaluate(tree), "";
}

#scope_module

Function :: Named(Builtin);

find :: (table: [] Named($T), name: string) -> value: T, found: bool {
    for table if it.name == name return it.value, true;
    return .{}, false;
}
