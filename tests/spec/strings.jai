// Conformance for docs/spec/types/strings.md.
#import "Basic";
#import "Compiler";

bytes_are :: (s: string, expected: [] u8) -> bool {
    if s.count != expected.count return false;
    for expected if s[it_index] != it return false;
    return true;
}

first_three :: (p: *u8) -> [3] u8 {
    out: [3] u8;
    out[0] = p[0];
    out[1] = p[1];
    out[2] = p[2];

    return out;
}

// Constant strings are declared with `::`.
a_string :: "Hello, Sailor!";

HERE :: #string DONE
  indented "quotes" \n stay
DONEX is not the end
DONE

CRLF :: #string,cr DONE
a
b
DONE

PERCENT :: #string,\% DONE
x\%y
DONE

// Build string: a null target puts the code in the main program's module scope.
#run add_build_string("FROM_BUILD_STRING :: 5;", -1, #code,null);

// Each line ending in a quoted string that spans lines is `\n`.
quoted_lines :: () {
    text := "one
two";

    assert(text == "one\ntwo");
}

main :: () {
    quoted_lines();
    // Representation: a count and a data pointer, named `string`.
    assert(size_of(string) == 16, "two words");
    probe := "probe";

    #assert type_of(probe.count) == s64;
    #assert type_of(probe.data) == *u8;
    assert((cast(*s64) *probe).* == 5, "the count comes first");
    assert((cast(**u8) (cast(*u8) *probe + 8)).* == probe.data, "the data pointer comes second");
    #assert string != *u8;

    // The contents can be changed after creation: a string built in memory is writable.
    buffer := alloc_string(3);
    buffer[0] = #char "a";
    buffer[1] = #char "b";
    buffer[2] = #char "c";
    assert(buffer == "abc", "contents are writable bytes");
    buffer.data[0] = #char "z";
    assert(buffer == "zbc", "writing through the data pointer");
    free(buffer.data);

    // Length: each string carries its count; reading it copies nothing.
    long := "four";
    other := long;

    assert(long.count == 4 && other.data == long.data, "copying a string shares the bytes");

    // Terminator: strings need none, literals have one anyway.
    assert(long.data[long.count] == 0, "a literal has a trailing zero");
    c: *u8 = "hi";

    assert(c[0] == #char "h" && c[1] == #char "i" && c[2] == 0, "a literal as *u8 is zero-terminated");
    seen := first_three("A\0B");

    assert(seen[0] == #char "A" && seen[1] == 0 && seen[2] == #char "B", "embedded zero bytes survive");
    raw := "a\0\xff\xfeb";

    assert(raw.count == 5 && raw[1] == 0 && raw[2] == 0xff && raw[4] == #char "b", "arbitrary bytes, including zero and invalid UTF-8");

    // Substrings: a count and a data pointer into the same bytes; no terminator needed.
    trimmed := "  padded  ";
    start := 2;
    len := 6;
    sub: string;
    sub.data = trimmed.data + start;
    sub.count = len;
    assert(sub == "padded" && sub.data[len] == #char " ", "a substring is a view");
    view := "hello";

    advance(*view, 2);
    assert(view == "llo", "advance drops leading bytes");

    // Constant strings.
    assert(a_string == "Hello, Sailor!" && a_string.count == 14, "constant string");
    #assert type_of(a_string.data) == *u8;

    // Escapes and literals.
    s := "a\tb\x41\d066é\0z";

    assert(bytes_are(s, .[97, 9, 98, 65, 66, 195, 169, 0, 122]), "escapes and UTF-8 in one literal");
    assert(bytes_are("\n\r\t\0\e\a\b\f\v", .[10, 13, 9, 0, 27, 7, 8, 12, 11]), "control escapes");
    assert(bytes_are("\\\"\'\%", .[92, 34, 39, 0x1f]), "quote escapes");
    assert(bytes_are(" ​\U0001F600", .[0xc2, 0xa0, 0xe2, 0x80, 0x8b, 0xf0, 0x9f, 0x98, 0x80]), "unicode escapes and raw non-ASCII characters");
    assert(#char "A" == 65 && #char "\n" == 10, "#char is the byte value");
    assert(HERE == "  indented \"quotes\" \\n stay\nDONEX is not the end\n", "here-strings");
    assert(CRLF == "a\r\nb\r\n", "#string,cr");
    assert(bytes_are(PERCENT, .[#char "x", 0x1f, #char "y", 10]), "#string with a custom escape");

    // Comparison is by length and bytes.
    assert(!("x\0y" == "x\0z") && "abc" != "ab\0" && "ab" == "ab" && "ab" != "abc", "comparison");

    // Relative-pointer strings (`string~s8`) are not implemented by jaic yet: `~` is rejected by the
    // parser, so that rule is not checked here.

    // Conversion to code: a string composed at compile time becomes code.
    #insert "inserted_from_string := 6;";
    assert(inserted_from_string == 6 && FROM_BUILD_STRING == 5, "a string turned into code, and a build string");

    // Iteration yields bytes.
    total := 0;

    for ch: "hey" {
        #assert type_of(ch) == u8;
        total += ch;
    }

    assert(total == #char "h" + #char "e" + #char "y", "iteration yields u8");

    // Format strings: a bare `%` marks each value; `%0` acts the same.
    assert(tprint("My favorite fruit is %0%.", "Juice", "Berry") == "My favorite fruit is JuiceBerry.", "a zero-indexed percent and a bare one each take an argument");
    assert(tprint("% + % = %", 1, 2, 3) == "1 + 2 = 3", "bare percent marks each value");
    assert(tprint("100\%") == "100%", "an escaped percent prints itself");

    print("ok\n");
}
