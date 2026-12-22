// Evaluates lines of arithmetic with variables, functions and earlier results.
//
// ```jai
// result, error := calculate("2 ^ 10", .[], .[]);
// assert(result == 1024 && !error);
// ```
#import "Basic";
#import "Math";

#load "tokenize.jai";
#load "parse.jai";
#load "evaluate.jai";

// Set for one call with `,, calc_trace = true`.
#add_context calc_trace: bool;

// An entry of a table that is searched by name.
Named :: struct(T: Type) {
    name: string;
    value: T;
}

// A function a line can call, such as `max`.
Builtin :: #type (args: [] float64) -> float64;

// A name a line can use, and the number it stands for.
Variable :: Named(float64);

// Evaluates one line of arithmetic.
//
// ```jai
// width := Variable.{ "width", 12 };
// area, error := calculate("width * 2", .[width], .[]);
// assert(area == 24 && !error);
// ```
//
// - source: the line, such as `max($1, width) * 2`.
// - variables: the names the line can use, each a [Variable].
// - history: earlier results, which the line calls `$1`, `$2` and so on.
//
// Returns the value, or a message that points at the mistake. The message is
// allocated with the context's allocator.
calculate :: (source: string, variables: [] Variable, history: [] float64) -> value: float64, error: string {
    tokens := tokenize(source);

    parser := Parser.{ tokens = tokens, variables = variables, history = history };
    tree := read_sum(*parser);

    if tree && peek(*parser).kind != .END fail(*parser, "expected an operator");
    if parser.error return 0, format_error(source, parser.error_at, parser.error);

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
