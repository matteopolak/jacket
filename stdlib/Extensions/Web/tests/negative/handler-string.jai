// test: compile_fail("Web: hole `{name}` has type string; event handler attributes require Html") skip_on(.WASM, reason = "Web requires native worker threads")
#import "Basic";
#import "Extensions/Web";

main :: () {
    out: Out;
    name := "x";
    html(*out, "<button onclick=\"go('{name}')\">x</button>");
}
