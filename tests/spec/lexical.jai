// Spec conformance: docs/spec/basics/lexical.md
#import "Basic";

BIG :: 9223372036854775807;

main :: () {
    float_defaults();
    // Tokens: the declaration's colon and equals sign are separate tokens, and `---` is one token
    // that leaves a variable uninitialized.
    a: int = 3;
    b := 4;
    c: = 5;
    raw: int = ---;
    raw = 1;
    assert(a + b + c + raw == 13);

    // Two dashes are two minus tokens: a subtraction of a negation.
    five := 5;

    assert(five - -2 == 7);
    assert(five - -2 == 7);

    // Statement terminators: blocks end statements without a semicolon, and extra semicolons are fine.
    // jailint: allow(identity_op, unnecessary_semicolon): the extra semicolons are what this checks
    five += 0;;
    // jailint: allow(unnecessary_semicolon): the same
    ;

    if true {
        five += 1;
    }

    five += 1;
    assert(five == 7);

    // Integer literals: decimal, hexadecimal, binary, with separators.
    assert(0b1011 == 11);
    assert(0xFF == 255 && 0xff == 255);
    assert(1_000_000 == 1000000);
    assert(BIG == 9223372036854775807);
    assert(0xFFFF_FFFF_FFFF_FFFF == 0xFFFF_FFFF_FFFF_FFFF);

    // A decimal literal reaches the largest u64, and the lowest s64 is a negated literal.
    top: u64 = 18446744073709551615;
    bottom: s64 = -9223372036854775808;

    assert(top == ~cast(u64) 0 && bottom == -BIG - 1);

    // A hexadecimal literal can fill all the bits of an unsigned type.
    all_bits: u64 = 0xFFFF_FFFF_FFFF_FFFF;

    assert(all_bits == ~cast(u64) 0);

    // A literal takes its type from its context, and a cast changes it.
    small: u8 = 200;

    assert(small == 200);
    assert(cast(u8) 255 == 255);
    assert(size_of(type_of(5)) == 8);
    assert(cast(s8) 0x7F == 127);

    // Character literals: #char is a numeric literal fixed by its context.
    assert(#char "A" == 65);

    inferred := #char "1";

    #assert type_of(inferred) == u8;
    byte: u8 = #char "z";

    assert(byte == 122);
    wide: s64 = #char "0";

    assert(wide == 48);
    code: u16 = #char "a";

    assert(code == 97);

    // String literals: double quotes; every literal is zero-terminated, and `\n` and `\"` escape.
    text := "hello";

    assert(text.count == 5);
    assert(text.data[text.count] == 0);
    assert("a\nb".count == 3 && "quote\"d".count == 7);
    assert("" == "" && "".count == 0);

    // Comments: a line comment and a block comment, which nests.
    value := 1; // trailing comment

    /* block /* nested */ still a comment */
    assert(value == 1);

    // Floating point: a variable declared from a literal is a float32; a declared type wins.
    narrow := 0.1;
    as_float32: float32 = narrow;

    assert(size_of(type_of(narrow)) == 4 && as_float32 > 0.0999 && as_float32 < 0.1001);
    wide_value: float64 = 0.1;

    assert(size_of(type_of(wide_value)) == 8 && wide_value == 0.1);
}

#if true {
    float_defaults :: () {
        plain := 2.5;

        assert(size_of(type_of(plain)) == 4);
        assert(size_of(type_of(1.5)) == 8);

        // A constant declaration keeps float64 precision.
        SUM :: 0.1 + 0.2;

        assert(SUM == 0.30000000000000004);

        product := plain * 2;

        assert(size_of(type_of(product)) == 4);
    }
}
