// test: compile_fail("Web: hole `{comment}` has type string; `srcdoc` attributes require Html") skip_on(.WASM, reason = "Web requires native worker threads")
#import "Basic";
#import "Extensions/Web";

main :: () {
    out: Out;
    comment := "<script>alert(1)</script>";

    html(*out, "<iframe srcdoc=\"{comment}\"></iframe>");
}
