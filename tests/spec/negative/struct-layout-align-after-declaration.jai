Late :: struct {
    a: s64;
} #align 16;

main :: () {
    s: Late;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "`#align` after a struct declaration aligns nothing"
