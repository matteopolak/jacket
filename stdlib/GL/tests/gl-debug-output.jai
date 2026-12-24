// test: skip_on(.WASM, .ANDROID, .IOS, reason = "GL has no binding for wasm, Android or iOS")
// Target source regression; requires a real loaded context when executed.
G :: #import "GL";

main :: () {
    G.gl_enable_debug_output();
    G.gl_enable_debug_output(break_on_error = true);
}

// Ours: checks our GL module's procedure tables and contexts

//= exit 0
