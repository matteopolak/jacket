// directives-insert.md, "Macros": there is no `#insert_internal` directive.
sees_internal :: (code: Code) #expand {
    #insert_internal code;
}

main :: () {
    sees_internal(#code {});
}

// test.mode: "check-fail"
// test.diagnostic_contains: "expected `;` after statement, found `code`"
