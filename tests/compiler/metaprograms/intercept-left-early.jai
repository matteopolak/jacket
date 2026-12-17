// A metaprogram that stops intercepting a workspace after its first message leaves the workspace
// unfinished; the compiler then finishes it as an ordinary build instead of waiting for messages
// nobody will read.
#import "Basic";
#import "Compiler";

#run {
    w := compiler_create_workspace("early");
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, w);
    compiler_begin_intercept(w);
    add_build_string("#import \"Random\"; main :: () {}", w);

    message := compiler_wait_for_message();

    assert(message != null && message.kind != .COMPLETE, "an early message");
    compiler_end_intercept(w);
    print("ok\n");
}

main :: () {}
// Cites: [@valigo-2025-11-05-systems-programming-linux-jai-test-runner, 0:35:17], [@jblow-stream-2021-03-25-shipping-bugsnax-may-be-involved, 1:09:02]
