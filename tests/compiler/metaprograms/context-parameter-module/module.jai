// Original general reproducer; no Bindings_Generator dependency.
#module_parameters(VALUE: int = 0);
#add_context original_context_value: int;

set_value :: () {
    context.original_context_value = VALUE;
}
// Cites: [@jblow-stream-2020-07-23-compiler-lets-documenting-2, 0:46:10], [@valigo-2025-10-19-test-runner-from-scratch-advanced, 2:43:50]
