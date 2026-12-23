Nine :: struct #align 16 #no_padding {
    a: s64;
    b: u8;
}

main :: () {
    s: Nine;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "`#no_padding` leaves the size at 9, which `#align 16` would have to round up"
