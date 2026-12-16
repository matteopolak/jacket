// A syntax tree can be read only at compile time; a running program has no access to its own code nodes.
#import "Basic";
#import "Compiler";

main :: () {
    root, nodes := compiler_get_nodes(#code 1 + 2);
    print("%\n", nodes.count);
}

// test.mode: "fault"
// test.exit_code: 1
// test.interpreter_only: true
// test.error_contains: "`compiler_get_nodes` is a compiler primitive; it runs only at compile time"
