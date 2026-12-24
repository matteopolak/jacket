main :: () {
    wanted := 16;

    Wide :: struct #align wanted {
        x: u8;
    }

    w: Wide;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "cannot use local `wanted` in a compile-time expression"
