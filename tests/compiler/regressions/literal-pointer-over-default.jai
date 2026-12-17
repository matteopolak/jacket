// A constant literal that writes a pointer (a string's data, a Type, a procedure) where the
// type's default image has nonzero bytes, here another tagged-union variant's field default,
// must replace those bytes, not keep them as an offset added to the pointer.
#import "Basic";

Defaults :: struct {
    count: s64 = 3;
    offset: s64 = 7;
}

Proc_Defaults :: struct {
    offset: s64 = 7;
}

Kind :: enum u8 {
    TEXT;
    NUMBERS;
    TYPE;
    PROC;
}

Value :: union kind: Kind {
    .TEXT,, text: string;
    .NUMBERS,, numbers: Defaults;
    .TYPE,, type: Type;
    .PROC,, proc: () -> int;
}

Plain :: union {
    text: string;
    numbers: Defaults;
}

Typed :: union {
    type: Type;
    defaults: Proc_Defaults;
}

answer :: () -> int {
    return 42;
}

main :: () {
    text := Value.{ kind = .TEXT, text = "hello" };

    assert(text.text == "hello");

    type := Value.{ kind = .TYPE, type = s32 };

    assert(type.type == s32);

    proc := Value.{ kind = .PROC, proc = answer };

    assert(proc.proc() == 42);

    plain := Plain.{ text = "world" };

    assert(plain.text == "world");

    typed := Typed.{ type = float64 };

    assert(typed.type == float64);

    print("ok\n");
}
// Ours: how jaic builds constant data for a literal that writes a pointer over a nonzero default
