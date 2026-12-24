#scope_file
#import "Basic";
#import "String";
#import "Extensions/Testing";
Proto :: #import "Extensions/Protobuf";
Api :: #import "Extensions/Protobuf/Schema"(TEXT = #string END
syntax = "proto3";
package demo;
import 'google/protobuf/any.proto';
enum Color { COLOR_UNSPECIFIED = 0; RED = 1; GREEN = 2; }
message Inner { int32 a = 1; repeated string tags = 2; }
message All {
  int32 i32 = 1;
  int64 i64 = 2;
  uint32 u32 = 3;
  uint64 u64 = 4;
  sint64 s64 = 5;
  fixed64 f64 = 6;
  float f = 7;
  double d = 8;
  bool flag = 9;
  string text_value = 10;
  bytes data = 11;
  Color color = 12;
  Inner inner = 13;
  repeated int32 nums = 14;
  repeated Inner inners = 15;
  repeated Color colors = 16;
  map<string, int32> by_name = 17;
  map<int64, Inner> by_id = 18;
  map<bool, Color> by_flag = 19;
  oneof choice { string word = 20; Inner nested = 21; Color shade = 22; }
  optional int32 maybe = 23;
  repeated string words = 24;
  repeated bytes blobs = 25;
  repeated float floats = 26;
  fixed32 f32 = 27;
  reserved 100 to 110;
  reserved "old";
}
message Tree { Tree child = 1; int32 v = 2; }
message Labels { map<string, string> text = 1; map<string, Labels> nested = 2; }
message Holder {
  google.protobuf.Any any = 1;
  repeated google.protobuf.Any anys = 2;
}
END);
Ed :: #import "Extensions/Protobuf/Schema"(TEXT = #string END
edition = "2023";
package ed;
message GroupLikeType { int32 x = 1; }
message Holder {
  GroupLikeType groupliketype = 1;
  GroupLikeType delimited_field = 2 [features.message_encoding = DELIMITED];
}
END);
Old :: #import "Extensions/Protobuf/Schema"(TEXT = #string END
syntax = "proto2";
package old;
enum Shape { SQUARE = 1; ROUND = 2; }
message Inner { optional int32 a = 1; }
message Base {
  optional int32 id = 1;
  optional group Data = 2 { optional int32 x = 1; }
  repeated group Item = 3 { optional string s = 1; }
  optional Shape shape = 4;
  required int32 need = 5;
  optional string label = 6 [default = "none"];
  extensions 100 to 200;
}
extend Base {
  optional int32 ext_int = 100;
  repeated string ext_strs = 101;
  optional Inner ext_inner = 102;
  optional group ExtGroup = 103 { optional int32 g = 1; }
  repeated int32 ext_nums = 104;
}
END);

// Parses text and prints it again; the output must be `want`.
round_trip :: ($T: Type, text: string, want: string, options := Proto.Text_Options.{}, loc := #caller_location) {
    value, error := Proto.from_text(T, text, options);

    defer Proto.free_protobuf(*value);

    if !expect(error.kind == .NONE, tprint("% at % (offset %): % for %", error.kind, error.path, error.offset, error.message, text), loc = loc) return;

    out := Proto.to_text(value, options);

    defer free(out);
    expect_equal(out, want, loc = loc);

    // What is printed parses to the same message.
    again, again_error := Proto.from_text(T, out, options);

    defer Proto.free_protobuf(*again);

    expect(again_error.kind == .NONE && Proto.equal(value, again), tprint("reparsing % gave %: %", out, again_error.kind, again_error.message), loc = loc);
}

// Parsing text must fail with kind, and at path when one is given.
rejects :: ($T: Type, text: string, kind: Proto.Protobuf_Error_Kind, path := "", options := Proto.Text_Options.{}, loc := #caller_location) {
    value, error := Proto.from_text(T, text, options);

    defer Proto.free_protobuf(*value);

    expect(error.kind == kind, tprint("got % (%) for %", error.kind, error.message, text), loc = loc);
    if path.count expect_equal(error.path, path, loc = loc);
}

// Parsing text must fail.
rejects_any :: ($T: Type, text: string, loc := #caller_location) {
    value, error := Proto.from_text(T, text);

    defer Proto.free_protobuf(*value);
    expect(error.kind != .NONE, text, loc = loc);
}

one_line :: Proto.Text_Options.{ single_line = true };

#scope_export

text_scalars :: () {
    round_trip(Api.demo.All, "", "");
    round_trip(Api.demo.All, "i32: -5 u32: 4294967295 i64: -9223372036854775808 u64: 18446744073709551615", "i32: -5\ni64: -9223372036854775808\nu32: 4294967295\nu64: 18446744073709551615\n");
    round_trip(Api.demo.All, "i32: 1 u32: 2 flag: true text_value: 'hi'", "i32: 1\nu32: 2\nflag: true\ntext_value: \"hi\"\n");
    round_trip(Api.demo.All, "i32: 1 flag: true text_value: 'hi'", "i32: 1 flag: true text_value: \"hi\"", one_line);

    // Integers in hex and octal.
    round_trip(Api.demo.All, "i32: 0x7FFFFFFF u32: 0xFFFFFFFF i64: -0x8000000000000000", "i32: 2147483647 i64: -9223372036854775808 u32: 4294967295", one_line);
    round_trip(Api.demo.All, "i32: 017777777777", "i32: 2147483647", one_line);
    round_trip(Api.demo.All, "i32: 0", "", one_line);
    round_trip(Api.demo.All, "u64: 01777777777777777777777", "u64: 18446744073709551615", one_line);
    round_trip(Api.demo.All, "i32: -020000000000", "i32: -2147483648", one_line);

    // A bool is a word or 0 and 1.
    round_trip(Api.demo.All, "flag: True", "flag: true", one_line);
    round_trip(Api.demo.All, "flag: t", "flag: true", one_line);
    round_trip(Api.demo.All, "flag: 1", "flag: true", one_line);
    round_trip(Api.demo.All, "flag: false", "", one_line);

    rejects(Api.demo.All, "i32: 2147483648", .BAD_VALUE, "i32");
    rejects(Api.demo.All, "i32: -2147483649", .BAD_VALUE);
    rejects(Api.demo.All, "u32: 4294967296", .BAD_VALUE);
    rejects(Api.demo.All, "u32: -1", .BAD_VALUE);
    rejects(Api.demo.All, "i64: 9223372036854775808", .BAD_VALUE);
    rejects(Api.demo.All, "i64: -9223372036854775809", .BAD_VALUE);
    rejects(Api.demo.All, "u64: 18446744073709551616", .BAD_VALUE);
    rejects(Api.demo.All, "i32: 0x80000000", .BAD_VALUE);
    rejects(Api.demo.All, "i32: 020000000000", .BAD_VALUE);
    rejects(Api.demo.All, "u64: 02000000000000000000000", .BAD_VALUE);
    rejects(Api.demo.All, "i32: 089", .BAD_VALUE);
    rejects(Api.demo.All, "i32: 1.5", .BAD_VALUE);
    rejects(Api.demo.All, "i32: 'x'", .BAD_TEXT);
    rejects(Api.demo.All, "i32", .BAD_TEXT);
    rejects(Api.demo.All, "i32: 1 i32: 2", .DUPLICATE_FIELD);
    rejects(Api.demo.All, "flag: 2", .BAD_VALUE);
    rejects(Api.demo.All, "flag: yes", .BAD_VALUE);
    rejects(Api.demo.All, "nothing: 1", .UNKNOWN_FIELD);
    rejects(Api.demo.All, "i32: 1 }", .BAD_TEXT);
} @test

text_floats :: () {
    round_trip(Api.demo.All, "f: 3.5 d: -0.25", "f: 3.5 d: -0.25", one_line);
    round_trip(Api.demo.All, "f: .5 d: 1.", "f: 0.5 d: 1.0", one_line);
    round_trip(Api.demo.All, "f: 1e2 d: 1E-2", "f: 100.0 d: 0.01", one_line);
    round_trip(Api.demo.All, "f: 3.192837f d: 3.192837F", "f: 3.192837 d: 3.192837", one_line);
    round_trip(Api.demo.All, "f: 0f", "", one_line);
    round_trip(Api.demo.All, "f: -0", "f: -0.0", one_line);
    round_trip(Api.demo.All, "f: -.123 d: .123e2", "f: -0.123 d: 12.3", one_line);
    round_trip(Api.demo.All, "f: 3.4028235e+38", "f: 3.4028235e38", one_line);
    round_trip(Api.demo.All, "f: 4294967296 d: 9223372036854775808", "f: 4294967300.0 d: 9223372036854776000.0", one_line);
    // Past the largest value a float is infinite, past the smallest it is zero.
    round_trip(Api.demo.All, "f: 1e50 d: -1e9999", "f: inf d: -inf", one_line);
    round_trip(Api.demo.All, "f: 3.4028235e+39", "f: inf", one_line);
    round_trip(Api.demo.All, "d: 1e18446744073709551616", "d: inf", one_line);
    round_trip(Api.demo.All, "d: 1e-18446744073709551616", "", one_line);
    round_trip(Api.demo.All, "d: -1e-18446744073709551616", "d: -0.0", one_line);
    round_trip(Api.demo.All, "f: 1e-50", "", one_line);
    round_trip(Api.demo.All, "f: -1e-50", "f: -0.0", one_line);

    // Any case for the special words.
    for words: string.["nan", "NaN", "nAn", "-nan"] {
        value, error := Proto.from_text(Api.demo.All, tprint("f: % d: %", words, words));

        expect(error.kind == .NONE && value.f != value.f && value.d != value.d);

        out := Proto.to_text(value, one_line);

        expect_equal(out, "f: nan d: nan");
        free(out);
        Proto.free_protobuf(*value);
    }

    for words: string.["inf", "infinity", "INF", "INFINITY", "iNF", "inFINITY"] {
        round_trip(Api.demo.All, tprint("f: %", words), "f: inf", one_line);
        round_trip(Api.demo.All, tprint("f: -%", words), "f: -inf", one_line);
    }

    // Floats read integers in decimal, but not hex or octal.
    rejects(Api.demo.All, "f: 0x1", .BAD_VALUE);
    rejects(Api.demo.All, "f: -0x1", .BAD_VALUE);
    rejects(Api.demo.All, "f: 012", .BAD_VALUE);
    rejects(Api.demo.All, "f: -012", .BAD_VALUE);
    rejects(Api.demo.All, "f: 1e", .BAD_VALUE);
    rejects(Api.demo.All, "f: 1.2.3", .BAD_VALUE);
    rejects(Api.demo.All, "f: .", .BAD_VALUE);
    rejects(Api.demo.All, "f: nope", .BAD_VALUE);
    rejects(Api.demo.All, "f: 'x'", .BAD_TEXT);
} @test

text_strings :: () {
    // Adjacent literals join, in either quote.
    round_trip(Api.demo.All, "text_value: 'first' \"second\"\n'third'", "text_value: \"firstsecondthird\"", one_line);
    // Escapes.
    round_trip(Api.demo.All, "text_value: '\\a\\b\\f\\n\\r\\t\\v\\?\\\\\\'\\\"'", "text_value: \"\\007\\010\\014\\n\\r\\t\\013?\\\\'\\\"\"", one_line);
    round_trip(Api.demo.All, "text_value: '\\341\\210\\264'", "text_value: \"\u1234\"", one_line);
    round_trip(Api.demo.All, "text_value: '\\xe1\\x88\\xb4'", "text_value: \"\u1234\"", one_line);
    round_trip(Api.demo.All, "text_value: '\\u1234'", "text_value: \"\u1234\"", one_line);
    round_trip(Api.demo.All, "text_value: '\\U00001234\\U00010437'", "text_value: \"\u1234\U00010437\"", one_line);
    round_trip(Api.demo.All, "data: '\\300\\xc0\\x7f'", "data: \"\\300\\300\\177\"", one_line);
    round_trip(Api.demo.All, "data: \"a\" 'b' \"\\x41\"", "data: \"abA\"", one_line);

    rejects(Api.demo.All, "text_value: 'first line\nsecond line'", .BAD_TEXT);
    rejects(Api.demo.All, "text_value: 'open", .BAD_TEXT);
    rejects(Api.demo.All, "text_value: '\\U00110000'", .BAD_VALUE);
    rejects(Api.demo.All, "text_value: '\\ud801\\udc37'", .BAD_VALUE);
    rejects(Api.demo.All, "text_value: '\\ud800'", .BAD_VALUE);
    rejects(Api.demo.All, "text_value: '\\udc00'", .BAD_VALUE);
    rejects(Api.demo.All, "text_value: '\\U0000d800'", .BAD_VALUE);
    rejects(Api.demo.All, "text_value: '\\U0000d801\\udc37'", .BAD_VALUE);
    rejects(Api.demo.All, "data: '\\ud800'", .BAD_VALUE);
    rejects(Api.demo.All, "text_value: '\\300'", .BAD_UTF8);
    rejects(Api.demo.All, "text_value: '\\xc0'", .BAD_UTF8);
    rejects(Api.demo.All, "text_value: '\\q'", .BAD_TEXT);
    rejects(Api.demo.All, "text_value: '\\x'", .BAD_VALUE);
    rejects(Api.demo.All, "text_value: '\\u12'", .BAD_VALUE);
} @test

text_fields :: () {
    // Separators.
    round_trip(Api.demo.All, "i32: 1,", "i32: 1", one_line);
    round_trip(Api.demo.All, "i32: 1;", "i32: 1", one_line);
    round_trip(Api.demo.All, "inner: { a: 123, }", "inner { a: 123 }", one_line);
    round_trip(Api.demo.All, "inner { a: 123; }", "inner { a: 123 }", one_line);
    round_trip(Api.demo.All, "inner < a: 123 >", "inner { a: 123 }", one_line);
    round_trip(Api.demo.All, "inner: < a: 1 > # comment\n i32: 2", "i32: 2 inner { a: 1 }", .{ single_line = true });
    rejects(Api.demo.All, "i32: 1,,", .BAD_TEXT);
    rejects(Api.demo.All, "i32: 1;;", .BAD_TEXT);
    rejects(Api.demo.All, "inner: { a: 123,, }", .BAD_TEXT);
    rejects(Api.demo.All, "inner: { a: 123;; }", .BAD_TEXT);
    rejects(Api.demo.All, "inner: { a: 1", .BAD_TEXT);
    rejects(Api.demo.All, "inner: { a: 1 >", .BAD_TEXT);
    rejects(Api.demo.All, "inner: 1", .BAD_TEXT);
    rejects(Api.demo.All, "inner { a: 1 } inner { a: 2 }", .DUPLICATE_FIELD);

    // Repeated fields: lines, lists, both.
    round_trip(Api.demo.All, "nums: 1 nums: 2 nums: [3, 4] nums: []", "nums: 1 nums: 2 nums: 3 nums: 4", one_line);
    round_trip(Api.demo.All, "words: ['a' 'b', 'c']", "words: \"ab\" words: \"c\"", one_line);
    round_trip(Api.demo.All, "inners { a: 1 } inners: { a: 2 } inners [{ a: 3 }, { a: 4 }] inners: [{ a: 5 }]", "inners { a: 1 } inners { a: 2 } inners { a: 3 } inners { a: 4 } inners { a: 5 }", one_line);
    rejects(Api.demo.All, "nums: [1; 2]", .BAD_TEXT);
    rejects(Api.demo.All, "nums: [1 2]", .BAD_TEXT);
    rejects(Api.demo.All, "nums: [1,,2]", .BAD_TEXT);
    rejects(Api.demo.All, "nums: [1,]", .BAD_TEXT);
    rejects(Api.demo.All, "nums: [1,2,]", .BAD_TEXT);
    rejects(Api.demo.All, "nums: [1, 2", .BAD_TEXT);
    rejects(Api.demo.All, "i32: [1]", .BAD_TEXT);
    rejects(Api.demo.All, "nums: [1, x]", .BAD_TEXT, "nums[1]");

    // Enums by name and by number, and numbers the enum doesn't name.
    round_trip(Api.demo.All, "color: GREEN colors: [RED, 2, 7]", "color: GREEN colors: RED colors: GREEN colors: 7", one_line);
    round_trip(Api.demo.All, "color: -1", "color: -1", one_line);
    rejects(Api.demo.All, "color: PURPLE", .BAD_VALUE, "color");

    // Oneof members print even when they hold the default, and two members clash.
    round_trip(Api.demo.All, "word: ''", "word: \"\"", one_line);
    round_trip(Api.demo.All, "nested {}", "nested { }", one_line);
    round_trip(Api.demo.All, "shade: COLOR_UNSPECIFIED", "shade: COLOR_UNSPECIFIED", one_line);
    rejects(Api.demo.All, "word: 'a' shade: RED", .DUPLICATE_FIELD);

    // Optional fields keep a written default.
    round_trip(Api.demo.All, "maybe: 0", "maybe: 0", one_line);

    // Nested messages print indented, one field a line.
    round_trip(Api.demo.All, "inner { a: 1 tags: 'x' }", "inner {\n  a: 1\n  tags: \"x\"\n}\n");
    round_trip(Api.demo.All, "inners { a: 1 } inners {}", "inners {\n  a: 1\n}\ninners {\n}\n");

    // Comments and whitespace.
    round_trip(Api.demo.All, "# one\ni32: # two\n 1 # three", "i32: 1\n");
    round_trip(Api.demo.All, "i32:\t-\n 1", "i32: -1\n");

    // Field names are the .proto names, case sensitive.
    rejects(Api.demo.All, "textValue: 'x'", .UNKNOWN_FIELD);
    rejects(Api.demo.All, "I32: 1", .UNKNOWN_FIELD);
} @test

text_maps :: () {
    round_trip(Api.demo.All, "by_name { key: 'a' value: 1 }", "by_name { key: \"a\" value: 1 }", one_line);
    round_trip(Api.demo.All, "by_name { value: 1 key: 'a' } by_name: { key: 'a' value: 2 }", "by_name { key: \"a\" value: 2 }", one_line);
    round_trip(Api.demo.All, "by_name [{ key: 'a' }]", "by_name { key: \"a\" value: 0 }", one_line);
    round_trip(Api.demo.All, "by_name [{ value: 5 }]", "by_name { key: \"\" value: 5 }", one_line);
    round_trip(Api.demo.All, "by_id { key: 3 value { a: 1 } }", "by_id { key: 3 value { a: 1 } }", one_line);
    round_trip(Api.demo.All, "by_id { key: 3 }", "by_id { key: 3 value { } }", one_line);
    round_trip(Api.demo.All, "by_flag { key: true value: GREEN }", "by_flag { key: true value: GREEN }", one_line);
    round_trip(Api.demo.All, "by_id { key: 1 value { a: 1 } } by_id { key: 1 value { tags: 'x' } }", "by_id { key: 1 value { tags: \"x\" } }", one_line);

    rejects(Api.demo.All, "by_name { key: 'a' key: 'b' }", .DUPLICATE_FIELD);
    rejects(Api.demo.All, "by_name { name: 'a' }", .UNKNOWN_FIELD);
    rejects(Api.demo.All, "by_name { key: 'a' value: x }", .BAD_TEXT, "by_name.value");
    rejects(Api.demo.All, "by_name: 1", .BAD_TEXT);
} @test

text_unknown :: () {
    // A reserved name is skipped whatever its value looks like.
    for values: string.["true", "-123", "0.123", "ENUM_VALUE", "\"hello\"", "{ a: 123 }", "< a: 123 >", "[-123, 456]", "[0.123, 1e-10] ", "[\"hello\", \"world\"]", "-inf", "'a' 'b'", "{ a { b: [1, 2] } c: 'x', }", "[{ a: 1 }, < b: 2 >]"] {
        round_trip(Api.demo.All, tprint("old: %", values), "");
        round_trip(Api.demo.All, tprint("i32: 1 old: % u32: 2", values), "i32: 1 u32: 2", one_line);
    }

    rejects(Api.demo.All, "old: ", .BAD_TEXT);
    rejects(Api.demo.All, "old: {", .BAD_TEXT);
    rejects(Api.demo.All, "old { a: ] }", .BAD_TEXT);

    // Other unknown names fail unless the options say to skip them.
    rejects(Api.demo.All, "new: 1", .UNKNOWN_FIELD);
    rejects(Api.demo.All, "[new.ext]: 1", .UNKNOWN_FIELD);
    round_trip(Api.demo.All, "new: 1 i32: 5 [new.ext] { x: 1 } inner { zzz: [1, 2] a: 3 }", "i32: 5 inner { a: 3 }", .{ single_line = true, ignore_unknown_fields = true });
} @test

text_unknown_number :: () {
    // Unknown fields print by number but the text format has no way to read them back.
    _, error := Proto.from_text(Api.demo.All, "5: 1");
    expect(error.kind == .UNKNOWN_FIELD, tprint("got % (%)", error.kind, error.message));
    expect(contains(error.message, "field number"), tprint("unclear message: %", error.message));
} @test

text_depth :: () {
    deep := "v: 1";
    for 1..10 deep = tprint("child { % }", deep);

    rejects(Api.demo.Tree, deep, .TOO_DEEP, options = .{ max_depth = 5 });
    rejects(Api.demo.Tree, tprint("unknown { % }", deep), .TOO_DEEP, options = .{ max_depth = 5, ignore_unknown_fields = true });

    value, error := Proto.from_text(Api.demo.Tree, deep, .{ max_depth = 10 });

    defer Proto.free_protobuf(*value);
    expect(error.kind == .NONE);
    round_trip(Api.demo.Tree, "child { v: 1 }", "child { v: 1 }", .{ max_depth = 1, single_line = true });
    rejects(Api.demo.Tree, "child { child { v: 1 } }", .TOO_DEEP, options = .{ max_depth = 1 });
} @test

text_any :: () {
    options := Proto.Text_Options.{ registry = Api.proto_text_registry, single_line = true };

    round_trip(Api.demo.Holder, "any { [type.googleapis.com/demo.Inner] { a: 12345 } }", "any { [type.googleapis.com/demo.Inner] { a: 12345 } }", options);
    round_trip(Api.demo.Holder, "any: { [type.googleapis.com/demo.Inner]: { a: 1, tags: 'x' } }", "any { [type.googleapis.com/demo.Inner] { a: 1 tags: \"x\" } }", options);
    round_trip(Api.demo.Holder, "any { [type.googleapis.com/demo.Inner] < a: 1 > }", "any { [type.googleapis.com/demo.Inner] { a: 1 } }", options);
    // Any prefix is kept, including the characters a URL allows.
    round_trip(Api.demo.Holder, "any { [non.default.domain/demo.Inner] { a: 1 } }", "any { [non.default.domain/demo.Inner] { a: 1 } }", options);
    round_trip(Api.demo.Holder, "any { [non.default.domain/sub-path_0/~!$&()*+,;=/demo.Inner] { a: 1 } }", "any { [non.default.domain/sub-path_0/~!$&()*+,;=/demo.Inner] { a: 1 } }", options);
    round_trip(Api.demo.Holder, "any { [non.default.domain/%2F/demo.Inner] { a: 1 } }", "any { [non.default.domain/%2F/demo.Inner] { a: 1 } }", options);
    // Whitespace and comments inside the brackets are ignored.
    round_trip(Api.demo.Holder, "any { [ ty pe.go\nogleap\tis.com/\n  de mo.In\nner ] { a: 1 } }", "any { [type.googleapis.com/demo.Inner] { a: 1 } }", options);
    round_trip(Api.demo.Holder, "any { [type.google # comment \napis.com/demo.In # comment \nner] { a: 1 } }", "any { [type.googleapis.com/demo.Inner] { a: 1 } }", options);
    round_trip(Api.demo.Holder, "anys { [t/demo.Inner] { a: 1 } } anys { [t/demo.Holder] { any { [t/demo.Inner] {} } } }", "anys { [t/demo.Inner] { a: 1 } } anys { [t/demo.Holder] { any { [t/demo.Inner] { } } } }", options);

    // The two fields are written as fields too, and print expanded when the type is known.
    round_trip(Api.demo.Holder, "any { type_url: 'type.googleapis.com/demo.Inner' value: '\\010\\271`' }", "any { [type.googleapis.com/demo.Inner] { a: 12345 } }", options);
    plain := Proto.Text_Options.{ single_line = true };

    round_trip(Api.demo.Holder, "any { type_url: 'type.googleapis.com/demo.Inner' value: '\\010\\271`' }", "any { type_url: \"type.googleapis.com/demo.Inner\" value: \"\\010\\271`\" }", plain);
    // Bytes that don't decode as the type stay as fields.
    round_trip(Api.demo.Holder, "any { type_url: 'type.googleapis.com/demo.Inner' value: '\\377' }", "any { type_url: \"type.googleapis.com/demo.Inner\" value: \"\\377\" }", options);

    rejects(Api.demo.Holder, "any { [type.googleapis.com/unknown] { a: 1 } }", .UNKNOWN_TYPE, options = options);
    rejects(Api.demo.Holder, "any { [type.googleapis.com/demo.Inner] { a: 1 } }", .UNKNOWN_TYPE);
    rejects(Api.demo.Holder, "any { [demo.Inner] { a: 1 } }", .UNKNOWN_FIELD, options = options);
    rejects(Api.demo.Holder, "any { [/demo.Inner] { a: 1 } }", .BAD_TEXT, options = options);
    rejects(Api.demo.Holder, "any { [/x/demo.Inner] { a: 1 } }", .BAD_TEXT, options = options);
    rejects(Api.demo.Holder, "any { [non.default.domain/%ZZ/demo.Inner] { a: 1 } }", .BAD_TEXT, options = options);
    rejects(Api.demo.Holder, "any { [t/demo.Inner] { a: 'x' } }", .BAD_TEXT, "any.a", options);
    rejects(Api.demo.Holder, "any { [t/demo.Inner] { a: 1 } [t/demo.Inner] { a: 2 } }", .DUPLICATE_FIELD, options = options);
    rejects(Api.demo.Holder, "any { type_url: 't/demo.Inner' [t/demo.Inner] { a: 2 } }", .DUPLICATE_FIELD, options = options);
    rejects(Api.demo.Holder, "any { [t/demo.Inner] { a: 2 } value: '' }", .DUPLICATE_FIELD, options = options);
    rejects(Api.demo.Holder, "any { [t/demo.Inner { a: 2 } }", .BAD_TEXT, options = options);
    rejects(Api.demo.Holder, "any { [t/demo.Inner] 5 }", .BAD_TEXT, options = options);
    rejects(Api.demo.Holder, "[t/demo.Inner] { a: 2 }", .UNKNOWN_FIELD, options = options);
} @test

text_proto2 :: () {
    Base :: Old.old.Base;

    // A delimited field is written under its message's name; either name and the lowercased
    // one are read.
    round_trip(Base, "need: 1 Data { x: 1 }", "Data { x: 1 } need: 1", one_line);
    round_trip(Base, "need: 1 Data: { x: 1 }", "Data { x: 1 } need: 1", one_line);
    round_trip(Base, "need: 1 data { x: 1 }", "Data { x: 1 } need: 1", one_line);
    round_trip(Base, "need: 1 Data {}", "Data { } need: 1", one_line);
    round_trip(Base, "need: 1 Item { s: 'a' } item { s: 'b' } Item [{ s: 'c' }]", "Item { s: \"a\" } Item { s: \"b\" } Item { s: \"c\" } need: 1", one_line);
    rejects(Base, "need: 1 DATA { x: 1 }", .UNKNOWN_FIELD);
    rejects(Base, "need: 1 Data { x: 1 } data { x: 2 }", .DUPLICATE_FIELD);

    // A closed enum takes its names and its numbers, no others.
    round_trip(Base, "need: 1 shape: ROUND", "shape: ROUND need: 1", one_line);
    round_trip(Base, "need: 1 shape: 1", "shape: SQUARE need: 1", one_line);
    rejects(Base, "need: 1 shape: 42", .BAD_VALUE, "shape");
    rejects(Base, "need: 1 shape: TRIANGLE", .BAD_VALUE);

    // A set field with the default value still prints, and a required field must be present.
    round_trip(Base, "need: 0 id: 0 label: 'none'", "id: 0 need: 0 label: \"none\"", one_line);
    rejects(Base, "id: 1", .MISSING_REQUIRED);

    // Extensions are written with their full names.
    round_trip(Base, "need: 1 [old.ext_int]: 5", "need: 1 [old.ext_int]: 5", one_line);
    round_trip(Base, "need: 1 [old.ext_strs]: 'a' [old.ext_strs]: ['b', 'c']", "need: 1 [old.ext_strs]: \"a\" [old.ext_strs]: \"b\" [old.ext_strs]: \"c\"", one_line);
    round_trip(Base, "need: 1 [old.ext_inner] { a: 3 }", "need: 1 [old.ext_inner] { a: 3 }", one_line);
    round_trip(Base, "need: 1 [old.ext_inner]: { a: 3 }", "need: 1 [old.ext_inner] { a: 3 }", one_line);
    round_trip(Base, "need: 1 [old.ext_nums]: [1, 2] [old.ext_nums]: 3", "need: 1 [old.ext_nums]: 1 [old.ext_nums]: 2 [old.ext_nums]: 3", one_line);
    round_trip(Base, "need: 1 [old.ext_nums]: []", "need: 1", one_line);
    // A group extension is named like any other extension.
    round_trip(Base, "need: 1 [old.extgroup] { g: 1 }", "need: 1 [old.extgroup] { g: 1 }", one_line);
    round_trip(Base, "need: 1 [ old . ext_int ]: 5", "need: 1 [old.ext_int]: 5", one_line);
    round_trip(Base, "need: 1 [old.ext # note\n_int]: 5", "need: 1 [old.ext_int]: 5", one_line);
    rejects(Base, "need: 1 [old.ExtGroup] { g: 1 }", .UNKNOWN_FIELD);
    rejects(Base, "need: 1 [old.ext_int]: 1 [old.ext_int]: 2", .DUPLICATE_FIELD);
    rejects(Base, "need: 1 [old.nothing]: 1", .UNKNOWN_FIELD);
    rejects(Base, "need: 1 [old.ext_int]: 'x'", .BAD_TEXT);
    rejects(Base, "need: 1 [old.ext_int 1", .BAD_TEXT);
    rejects(Base, "need: 1 [old.ext_int]", .BAD_TEXT);
    rejects(Base, "need: 1 [d/old.ext_int]: 1", .UNKNOWN_FIELD);
    rejects(Base, "need: 1 [1old]: 1", .BAD_TEXT);
    rejects(Base, "need: 1 []: 1", .BAD_TEXT);
} @test

text_unknown_fields :: () {
    // Unknown fields are dropped unless asked for, then printed by number.
    wire := u8.[
        0x10, 0x05, // 2: varint (v)
        0xc8, 0x3e, 0x7b, // 1001: 123
        0xd2, 0x3e, 0x05, 0x68, 0x65, 0x6c, 0x6c, 0x6f, // 1002: "hello"
        0xda, 0x3e, 0x02, 0x08, 0x6f, // 1003: { 1: 111 }
        0xe3, 0x3e, 0x08, 0x41, 0xe4, 0x3e, // 1004 { 1: 65 }
        0xed, 0x3e, 0x01, 0x00, 0x00, 0x00, // 1005: fixed32 0x00000001
        0xf1, 0x3e, 0x02, 0, 0, 0, 0, 0, 0, 0, // 1006: fixed64 0x0000000000000002
        0xda, 0x3e, 0x00 // 1003: empty length-delimited
    ];

    value, error := Proto.decode(Api.demo.Tree, wire);

    defer Proto.free_protobuf(*value);
    expect(error.kind == .NONE);

    dropped := Proto.to_text(value, one_line);
    line := Proto.to_text(value, .{ single_line = true, print_unknown_fields = true });
    lines := Proto.to_text(value, .{ print_unknown_fields = true });

    defer {
        free(dropped);
        free(line);
        free(lines);
    }

    expect_equal(dropped, "v: 5");
    expect_equal(line, "v: 5 1001: 123 1002: \"hello\" 1003 { 1: 111 } 1004 { 1: 65 } 1005: 0x00000001 1006: 0x0000000000000002 1003: \"\"");
    expect_equal(lines, "v: 5\n1001: 123\n1002: \"hello\"\n1003 {\n  1: 111\n}\n1004 {\n  1: 65\n}\n1005: 0x00000001\n1006: 0x0000000000000002\n1003: \"\"\n");
} @test

// Two fields share a message type; only the one named like the type prints under it.
text_shared_type :: () {
    Holder :: Ed.ed.Holder;
    round_trip(Holder, "groupliketype { x: 1 } delimited_field { x: 2 }", "groupliketype { x: 1 } delimited_field { x: 2 }", one_line);
} @test

// `levels` Anys, each holding the next one's bytes.
nested_text_anys :: (levels: int) -> Api.google.protobuf.Any_ {
    value: Api.google.protobuf.Any_;

    for 1..levels {
        bytes := Proto.encode(value);

        free(value.value.data);
        value.type_url = "t/google.protobuf.Any";
        value.value = bytes;
    }

    return value;
}

// Past max_depth an Any prints as its two fields, so the text still parses with the same limit.
text_any_nesting_is_limited :: () {
    options := Proto.Text_Options.{ registry = Api.proto_text_registry, single_line = true, max_depth = 5 };
    deep := nested_text_anys(500);

    defer free(deep.value.data);

    text := Proto.to_text(deep, options);

    defer free(text);
    expect(contains(text, "type_url: "));

    back, error := Proto.from_text(Api.google.protobuf.Any_, text, options);

    defer Proto.free_protobuf(*back);
    expect(error.kind == .NONE, error.message);
    expect(Proto.equal(deep, back));
} @test

// A map entry that fails after its value was read frees what the value holds, here a map of its
// own. The leak check of the test is what fails.
text_failed_map_entry_frees_its_value :: () {
    entry := "nested { key: 'k' value { text { key: 'a' value: 'b' } }";

    for rest: string.["bogus: 1 }", "key: 'again' }", "value {} }", "5 }", ""] {
        rejects_any(Api.demo.Labels, tprint("% %", entry, rest));
    }
} @test
