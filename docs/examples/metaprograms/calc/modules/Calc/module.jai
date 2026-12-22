// Evaluates lines of arithmetic with variables, functions and earlier results.
#module_parameters(SHOW_TOKENS := false, SHOW_TREE := false);

#import "Basic";
#import "Math";

#load "tokenize.jai";
#load "parse.jai";
#load "evaluate.jai";
#load "dump.jai";

// Set for one call with `,, calc_trace = true`.
#add_context calc_trace: bool;

// An entry of a table that is searched by name.
Named :: struct(T: Type) {
    name: string;
    value: T;
}

Builtin :: #type (args: [] float64) -> float64;

Variable :: Named(float64);

calculate :: (source: string, variables: [] Variable, history: [] float64) -> value: float64, error: string {
    tokens := tokenize(source);

    #if SHOW_TOKENS {
        for tokens print("% `%`\n", it.kind, it.text);
    }

    parser := Parser.{ tokens = tokens, variables = variables, history = history };
    tree := read_sum(*parser);

    if tree && peek(*parser).kind != .END fail(*parser, "expected an operator");
    if parser.error return 0, format_error(source, parser.error_at, parser.error);

    #if SHOW_TREE {
        // Not for the #assert checks, which call this during compilation.
        if !#compile_time dump(tree);
    }

    if context.calc_trace {
        print_node(tree);
        print("\n");
    }

    return evaluate(tree), "";
}

// Checked while compiling: a change that breaks one of these stops the build.
#assert #run calculate("2 + 3 * 4", .[], .[]) == 14;
#assert #run calculate("2 ^ 3 ^ 2", .[], .[]) == 512;
#assert #run calculate("max($1, 5) - abs(0 - 3)", .[], .[9]) == 6;
