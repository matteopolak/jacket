Small :: struct #align 4 {
    a: s64;
}

main :: () {
    s: Small;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "`#align 4` is below the 8 the struct's members need"
