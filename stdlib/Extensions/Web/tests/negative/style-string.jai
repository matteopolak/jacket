// test: compile_fail("Web: hole `{look}` has type string; `style` attributes require Html") skip_on(.WASM, reason = "Web requires native worker threads")
#import "Basic";
#import "Extensions/Web";

main :: () {
    out: Out;
    look := "color: red";

    html(*out, "<p style=\"{look}\"></p>");
}
