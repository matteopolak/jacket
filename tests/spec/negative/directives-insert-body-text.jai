// directives-insert.md, "Generating bodies": there is no `#body_text` directive.
text_body :: () -> int #body_text {
    return "return 1;";
}

main :: () {
    text_body();
}

// test.mode: "check-fail"
// test.diagnostic_contains: "expected `;` after statement, found `#body_text`"
