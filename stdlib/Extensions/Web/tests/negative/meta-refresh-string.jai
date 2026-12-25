// test: compile_fail("Web: hole `{target}` has type string; `http-equiv` `content` attributes require Html") skip_on(.WASM, reason = "Web requires native worker threads")
#import "Basic";
#import "Extensions/Web";

main :: () {
    out: Out;
    target := "0;url=//elsewhere";

    html(*out, "<meta content=\"{target}\" HTTP-EQUIV=\"refresh\">");
}
