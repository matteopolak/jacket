// Terminal column widths of well-known code points and strings: controls and combining marks take
// no column, East Asian wide and fullwidth characters and emoji presentation take two, the rest one.
#import "Basic";
UT :: #import "Extensions/Unicode_Text";

failures := 0;

expect :: (condition: bool, what: string, loc := #caller_location) {
    if condition return;
    print("FAIL (line %): %\n", loc.line_number, what);
    failures += 1;
}

Known :: struct {
    cp: u32;
    width: s32;
    what: string;
}

KNOWN :: Known.[
    .{ 0x41, 1, "ASCII letter" },
    .{ 0x20, 1, "space" },
    .{ 0x00, 0, "NUL" },
    .{ 0x0A, 0, "line feed" },
    .{ 0x7F, 0, "DEL" },
    .{ 0x85, 0, "C1 control" },
    .{ 0xA1, 1, "ambiguous inverted exclamation mark" },
    .{ 0xAD, 1, "soft hyphen" },
    .{ 0x2500, 1, "ambiguous box drawing" },
    .{ 0x0300, 0, "combining grave" },
    .{ 0x20DD, 0, "combining enclosing circle" },
    .{ 0x200B, 0, "zero width space" },
    .{ 0x200D, 0, "zero width joiner" },
    .{ 0x2028, 0, "line separator" },
    .{ 0xFE0F, 0, "variation selector 16" },
    .{ 0xE0001, 0, "language tag" },
    .{ 0xE0100, 0, "ideographic variation selector" },
    .{ 0x302A, 0, "ideographic tone mark, wide but a mark" },
    .{ 0x1100, 2, "Hangul choseong" },
    .{ 0x1160, 0, "Hangul jungseong" },
    .{ 0x11A8, 0, "Hangul jongseong" },
    .{ 0xD7B0, 0, "Hangul jungseong extended A" },
    .{ 0xAC00, 2, "Hangul syllable" },
    .{ 0x4E2D, 2, "CJK ideograph" },
    .{ 0x3000, 2, "ideographic space" },
    .{ 0xFF21, 2, "fullwidth A" },
    .{ 0xFF61, 1, "halfwidth ideographic full stop" },
    .{ 0xFF71, 1, "halfwidth katakana" },
    .{ 0x20000, 2, "CJK extension B" },
    .{ 0x3FFFD, 2, "last of the tertiary plane" },
    .{ 0x231A, 2, "watch, emoji presentation" },
    .{ 0x2615, 2, "hot beverage" },
    .{ 0x2764, 1, "heavy black heart, text presentation" },
    .{ 0x1F600, 2, "grinning face" },
    .{ 0x1F1E6, 2, "regional indicator A" },
    .{ 0xE000, 1, "private use" },
    .{ 0x10FFFF, 1, "last code point" },
    .{ 0xD800, 1, "surrogate, not a scalar value" },
    .{ 0x110000, 1, "past Unicode" },
];

main :: () {
    for KNOWN expect(UT.code_point_width(it.cp) == it.width, it.what);

    // Every code point has a width of 0, 1 or 2.
    for cp: 0..0x10FFFF {
        width := UT.code_point_width(cast(u32) cp);
        if width < 0 || width > 2 expect(false, "width out of range");
    }

    width, error := UT.string_width("");

    expect(width == 0 && error.kind == .NONE, "empty string");
    width, error = UT.string_width("abc");
    expect(width == 3 && error.kind == .NONE, "ASCII");
    width, error = UT.string_width("\xe6\x97\xa5\xe6\x9c\xac\xe8\xaa\x9e");
    expect(width == 6 && error.kind == .NONE, "three ideographs");
    width, error = UT.string_width("e\xcc\x81x");
    expect(width == 2, "a combining mark adds no column");
    width, error = UT.string_width("a\xe2\x80\x8bb");
    expect(width == 2, "zero width space");
    width, error = UT.string_width("\xf0\x9f\x98\x80 \xe4\xb8\xad");
    expect(width == 5, "emoji, space, ideograph");
    // Hangul L V T conjoining jamo draw as one syllable: two columns.
    width, error = UT.string_width("\xe1\x84\x80\xe1\x85\xa1\xe1\x86\xa8");
    expect(width == 2, "conjoining jamo");

    // Invalid UTF-8 and limits report an error and the offset reached.
    width, error = UT.string_width("ab\xff");
    expect(error.kind == .INVALID_UTF8 && error.offset == 2, "invalid UTF-8");
    width, error = UT.string_width("abcd", .{ max_size = 3 });
    expect(error.kind == .LIMIT, "input limit");
    width, error = UT.string_width("abc", .{ max_size = -1 });
    expect(error.kind == .INVALID_ARGUMENT, "negative limit");

    if failures != 0 {
        print("% failures\n", failures);
        exit(1);
    }

    print("ok\n");
}

//= exit 0
