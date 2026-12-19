// An array literal of constants (integers converted to an enum included) whose elements hold views of constant arrays is constant too, so a
// procedure can return it and the caller reads it after the procedure's stack is reused.
#import "Basic";

Choice :: enum u8 {
    A;
    B;
}

Key :: enum u32 {
    ESCAPE :: 27;
    YES :: 89;
}

Button :: struct {
    label: string;
    keys: [] Key;
    choice: Choice;
}

buttons :: (many: bool) -> [] Button {
    if many {
        return .[
            .{ "first", .[.ESCAPE, #char "Y"], .A },
            .{ "second", .[#char "Y"], .B },
            .{ "third", .[27, .YES, .ESCAPE], .A },
        ];
    }

    return .[
        .{ "only", .[.YES], .B },
        .{ "none", .[], .A },
    ];
}

// Writes over the stack the calls above used.
overwrite_stack :: () -> int {
    filler: [256] int;

    for *filler it.* = 0x4258000042700000;

    total := 0;

    for filler total += it;

    return total;
}

main :: () {
    many := buttons(true);
    one := buttons(false);

    overwrite_stack();

    if many.count != 3 || many[1].label != "second" || many[1].keys.count != 1 || many[1].keys[0] != .YES || many[0].keys[1] != .YES || many[2].keys[0] != .ESCAPE || many[2].choice != .A {
        print("FAIL many\n");
        exit(1);
    }

    if one.count != 2 || one[0].label != "only" || one[0].keys[0] != .YES || one[1].keys.data != null || one[1].choice != .A {
        print("FAIL one\n");
        exit(1);
    }

    print("ok\n");
}

// test.unsupported_modes: ["wasm-interp", "wasm-native"]
// test.required_capabilities: ["native Basic.exit assertion/termination path"]
// Ours: constant array literals nested in constant struct literals outlive the procedure
