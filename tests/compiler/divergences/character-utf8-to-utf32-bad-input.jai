// Bad UTF-8 decodes to U+FFFD with SOURCE_ILLEGAL, one maximal ill-formed subpart at a time, as the Unicode
// Standard recommends (chapter 3, U+FFFD substitution). It never decodes to 0, a surrogate or a value past U+10FFFF.

#import "Basic";
#import "Unicode";

try :: (bytes: [] u8) -> u32, Unicode_Result {
    c, n, r := character_utf8_to_utf32(bytes.data, bytes.count);
    print("  code=% consumed=% result=%\n", c, n, r);
    return c, r;
}

main :: () {
    print("stray continuation 80:\n");
    c1, r1 := try(.[0x80]); // a continuation byte with no lead byte: malformed, SOURCE_ILLEGAL

    print("beyond U+10FFFF, 5-byte form f8 88 80 80 80 (0x200000):\n");
    c2, r2 := try(.[0xf8, 0x88, 0x80, 0x80, 0x80]); // 0xF8 starts no character

    print("surrogate ed a0 80:\n");
    c3, r3 := try(.[0xed, 0xa0, 0x80]); // after 0xED, 0xA0 would make a surrogate

    print("overlong NUL e0 80 80:\n");
    c4, r4 := try(.[0xe0, 0x80, 0x80]); // after 0xE0, 0x80 would make an overlong form

    assert(r1 == .SOURCE_ILLEGAL && c1 == UNI_REPLACEMENT_CHAR, "stray continuation");
    assert(r2 == .SOURCE_ILLEGAL && c2 == UNI_REPLACEMENT_CHAR, "beyond U+10FFFF");
    assert(r3 == .SOURCE_ILLEGAL && c3 == UNI_REPLACEMENT_CHAR, "surrogate");
    assert(r4 == .SOURCE_ILLEGAL && c4 == UNI_REPLACEMENT_CHAR, "overlong");
    print("ok\n");
}
