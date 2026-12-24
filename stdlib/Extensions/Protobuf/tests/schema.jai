#scope_file
#import "Basic";
#import "String";
#import "Extensions/Testing";
Schema :: #import "Extensions/Protobuf/Schema";
Proto :: #import "Extensions/Protobuf";
Resolved :: #import "Extensions/Protobuf/Schema"(TEXT = "syntax='proto3'; package a.b; message Outer { message Inner { Outer parent=1; } Inner child=1; .a.b.Outer absolute=2; a.b.Outer qualified=3; optional bytes payload=4; } enum Top { ZERO=0; ONE=1; }", MAP = .ARRAY);

Collisions :: #import "Extensions/Protobuf/Schema"(TEXT = "syntax='proto3'; message Node { Node next=1; } message Field { Node value=1; } message Map { map<string,int32> values=1; } message Variant { oneof kind { int32 n=1; string s=2; int32 type=3; int32 which=4; int32 none=5; int32 proto_x=6; int32 payload=7; } } message Reader { Field value=1; }");

// A nested type, field or oneof may share its name with a type a field refers to; the reference
// still means the type the schema resolved.
Shadowed :: #import "Extensions/Protobuf/Schema"(TEXT = #string END
syntax = "proto3";
message T { int32 a = 1; }
enum E { ZERO = 0; ONE = 1; }
message M {
  message T { string b = 1; }
  message M { T inner = 1; }
  enum E { E_NONE = 0; }
  T inner = 1;
  .T outer = 2;
  M nested = 3;
  .E choice = 4;
  repeated .T many = 5;
  map<int32, .T> keyed = 6;
  oneof which { .T either = 7; }
}
message Named {
  int32 T = 1;
  .T value = 2;
}
END);

// A leading zero makes an integer default octal, in a float field too.
Octal :: #import "Extensions/Protobuf/Schema"(TEXT = #string END
syntax = "proto2";
message M {
  optional int32 a = 1 [default = -010];
  optional int64 b = 2 [default = 017];
  optional double c = 3 [default = 0x10];
  optional double d = 4 [default = 010];
  optional uint64 e = 5 [default = 01777777777777777777777];
  optional float f = 6 [default = 0.5];
  optional int32 g = 7 [default = 0];
}
END);

// Messages and packages named like the parameters and locals of the generated procedures.
Locals :: #import "Extensions/Protobuf/Schema"(TEXT = #string END
syntax = "proto2";
message a { optional int32 x = 1; }
message b { optional int32 x = 1; }
message c { optional int32 x = 1; }
message r { optional int32 x = 1; }
message v { optional int32 x = 1; }
message w { optional int32 x = 1; }
message n { optional int32 x = 1; }
message self { optional int32 x = 1; }
message entry { optional int32 x = 1; }
message item { optional int32 x = 1; }
message key { optional int32 x = 1; }
message value { optional int32 x = 1; }
message options { optional int32 x = 1; }
message request { optional int32 x = 1; }
message status { optional int32 x = 1; }
message kind { optional int32 x = 1; }
message tag { optional int32 x = 1; }
message wire { optional int32 x = 1; }
message field { optional int32 x = 1; }
message slot { optional int32 x = 1; }
message data { optional int32 x = 1; }
message M {
  optional a f1 = 1;
  optional b f2 = 2;
  optional c f3 = 3;
  optional r f4 = 4;
  optional v f5 = 5;
  optional w f6 = 6;
  optional n f7 = 7;
  optional self f8 = 8;
  optional entry f9 = 9;
  optional item f10 = 10;
  optional key f11 = 11;
  optional value f12 = 12;
  optional options f13 = 13;
  optional request f14 = 14;
  optional status f15 = 15;
  optional kind f16 = 16;
  optional tag f17 = 17;
  optional wire f18 = 18;
  optional field f19 = 19;
  optional slot f20 = 20;
  optional data f21 = 21;
  map<string, a> keyed = 101;
  repeated v many = 102;
  oneof which { w either = 103; }
  required b needed = 104;
}
END);
Packaged :: #import "Extensions/Protobuf/Schema"(TEXT = "syntax='proto3'; package r; message N { int32 x=1; } message M { N n=1; repeated N more=2; }");

// Words Jai reserves as message, field and enum value names.
Reserved :: #import "Extensions/Protobuf/Schema"(TEXT = #string END
syntax = "proto3";
message ifx { int32 code_of = 1; }
message interface { int32 is_constant = 1; }
enum E { ZERO = 0; initializer_of = 1; }
message M { ifx ifx = 1; interface interface = 2; E code_of = 3; }
END);

// `map` is only the map type before `<`; elsewhere it names a message.
MapNamed :: #import "Extensions/Protobuf/Schema"(TEXT = #string END
syntax = "proto2";
message map { optional int32 a = 1; }
message M { optional map one = 1; repeated map many = 2; map<int32, map> keyed = 3; oneof which { map chosen = 4; } extensions 10 to 20; }
extend M { optional map extra = 10; }
END);

// A float default may leave out the digits before or after its point.
Points :: #import "Extensions/Protobuf/Schema"(TEXT = "syntax='proto2'; message M { optional double a=1 [default=.5]; optional float b=2 [default=5.]; optional double c=3 [default=-.5]; optional double d=4 [default=5.e2]; }");

Signed :: #import "Extensions/Protobuf/Schema"(TEXT = "syntax='proto2'; message M { optional double a=1 [default=-nan]; optional float b=2 [default= -nan]; optional double c=3 [default=nan]; }");

// `\u` and `\U` name code points, and two `\u` surrogates one of them.
Unicode :: #import "Extensions/Protobuf/Schema"(TEXT = #string END
syntax = "proto2";
message M { optional string s = 1 [default = '\u00e9\u20AC\U0001F600\ud83d\ude00']; }
END);

#scope_export

unicode_escapes :: () {
    value: Unicode.M;

    expect_equal(value.s.value, "\xc3\xa9\xe2\x82\xac\xf0\x9f\x98\x80\xf0\x9f\x98\x80");

    for escape: string.["\\u12", "\\ud800", "\\udc00", "\\ud800\\u0041", "\\U00110000"] {
        output, error := Schema.protobuf_generate(tprint("option java_package = '%';", escape));

        expect(output.count == 0 && contains(error.message, "invalid unicode escape"), escape);
        free(error.message);
    }
} @test

negative_nan_default :: () {
    value: Signed.M;

    expect(value.a.value != value.a.value && value.b.value != value.b.value && value.c.value != value.c.value);
    expect((cast(*u64) *value.a.value).* >> 63 == 1 && (cast(*u32) *value.b.value).* >> 31 == 1);
    expect((cast(*u64) *value.c.value).* >> 63 == 0);
} @test

float_defaults_with_a_bare_point :: () {
    value: Points.M;

    expect_equal(value.a.value, 0.5);
    expect_equal(value.b.value, 5.0);
    expect_equal(value.c.value, -0.5);
    expect_equal(value.d.value, 500.0);
} @test

message_named_map :: () {
    value, error := Proto.decode(MapNamed.M, u8.[10, 2, 8, 5, 18, 0]);

    require(error.kind == .NONE);
    defer Proto.free_protobuf(*value);
    expect(value.one.a.value == 5 && value.many.count == 1 && value.keyed.count == 0);
    expect(!Proto.has(*value, MapNamed.extra));
} @test

reserved_word_names :: () {
    text := "{\"ifx\":{\"codeOf\":1},\"interface\":{\"isConstant\":2},\"codeOf\":\"initializer_of\"}";
    value, error := Proto.from_json(Reserved.M, text);

    require(error.kind == .NONE, error.message);
    defer Proto.free_protobuf(*value);
    expect(value.ifx_.code_of_ == 1 && value.interface_.is_constant_ == 2 && value.code_of_ == .initializer_of_);

    written := Proto.to_json(value);

    defer free(written);
    expect_equal(written, text);
} @test

types_named_like_generated_locals :: () {
    text := "{\"f1\":{\"x\":1},\"f5\":{\"x\":5},\"keyed\":{\"k\":{\"x\":2}},\"many\":[{\"x\":3}],\"either\":{\"x\":4},\"needed\":{}}";
    value, error := Proto.from_json(Locals.M, text);

    require(error.kind == .NONE, error.message);
    defer Proto.free_protobuf(*value);

    bytes, failure := Proto.encode(value);

    require(failure.kind == .NONE);
    defer free(bytes.data);

    back, decoded := Proto.decode(Locals.M, bytes);

    require(decoded.kind == .NONE);
    defer Proto.free_protobuf(*back);
    expect(Proto.equal(value, back));

    written := Proto.to_json(back);

    defer free(written);
    expect_equal(written, text);

    packaged, packaged_error := Proto.decode(Packaged.r.M, u8.[10, 2, 8, 7, 18, 0]);

    require(packaged_error.kind == .NONE);
    defer Proto.free_protobuf(*packaged);
    expect(packaged.n.x == 7 && packaged.more.count == 1);
} @test

numeric_defaults :: () {
    value: Octal.M;

    expect_equal(value.a.value, -8);
    expect_equal(value.b.value, 15);
    expect_equal(value.c.value, 16.0);
    expect_equal(value.d.value, 8.0);
    expect(value.e.value == 0xffff_ffff_ffff_ffff);
    expect_equal(value.f.value, 0.5);
    expect_equal(value.g.value, 0);

    for text: string.["08", "02000000000000000000000"] {
        output, error := Schema.protobuf_generate(tprint("syntax='proto2'; message M { optional uint64 a=1 [default=%]; }", text));

        expect(output.count == 0 && contains(error.message, "invalid numeric default"));
        free(error.message);
    }
} @test

shadowed_type_names :: () {
    text := "{\"inner\":{\"b\":\"x\"},\"outer\":{\"a\":7},\"nested\":{\"inner\":{\"b\":\"y\"}},\"choice\":\"ONE\",\"many\":[{\"a\":1}],\"keyed\":{\"2\":{\"a\":3}},\"either\":{\"a\":4}}";
    value, error := Proto.from_json(Shadowed.M, text);

    require(error.kind == .NONE, error.message);
    defer Proto.free_protobuf(*value);
    expect_equal(value.outer.a, 7);

    bytes := Proto.encode(value);

    defer free(bytes.data);

    back, failure := Proto.decode(Shadowed.M, bytes);

    require(failure.kind == .NONE);
    defer Proto.free_protobuf(*back);
    expect(Proto.equal(value, back));

    written := Proto.to_json(back);

    defer free(written);
    expect_equal(written, text);

    named, named_error := Proto.from_json(Shadowed.Named, "{\"T\":1,\"value\":{\"a\":2}}");

    require(named_error.kind == .NONE, named_error.message);
    defer Proto.free_protobuf(*named);
    expect_equal(named.value.a, 2);
} @test

// An octal escape can name more than a byte holds, which is an error at its literal.
octal_escape_past_a_byte :: () {
    output, error := Schema.protobuf_generate("option java_package = '\\777';");

    expect(output.count == 0 && contains(error.message, "octal escape exceeds one byte"));
    free(error.message);
} @test

schema_api_and_names :: () {
    source :: #string END
// lexer comments and quoted escapes
syntax = 'proto3';
package hello.world;
option (custom.option) = { name: 'value' nested: { x: 1 } };
message Thing {
  /* nested comment-free body */
  optional string type = 0x1 [json_name='x', (custom.option)=true];
  repeated fixed32 values = 02 [packed=false];
  reserved 3 to 5, 8 to max;
  reserved 'gone';
  enum Status { option allow_alias=true; STATUS_NONE=0; STATUS_OK=1; STATUS_ALIAS=1; }
}
service Service { rpc Call(Thing) returns (Thing); }
END;
    output, error := Schema.protobuf_generate(source, .{ strip_enum_prefix = true });

    require(error.message.count == 0);
    defer free(output);
    expect(contains(output, "hello :: struct"));
    expect(contains(output, "world :: struct"));
    expect(contains(output, "type_: proto_r.Protobuf_Optional(string)"));
    expect(contains(output, "json(rename="));
    expect(contains(output, "OK :: 1"));
    item: Resolved.a.b.Outer;

    expect(item.child == null && item.absolute == null && item.qualified == null && !item.payload.has);
    _, invalid := Schema.protobuf_generate("syntax='proto3';\nmessage M {\n int32 bad=0;\n}", .{ path = "example.proto" });

    defer free(invalid.message);
    expect_equal(invalid.line, 3);
    expect_equal(invalid.column, 2);
    expect_equal(invalid.path, "example.proto");
} @test

schema_parser_failures :: () {
    inputs := string.[
        "syntax='proto3'; message M { string a=1 [json_name='unterminated]; }",
        "syntax='proto3'; /* unterminated",
        "syntax='proto3'; message M {",
        "syntax='proto3'; enum E { A=0; B=0; }",
        "syntax='proto3'; message M { string a=1 [packed=true]; }",
        "syntax='proto3'; message M { int32 type=1; int32 type_=2; }",
        "syntax='proto3'; message M { reserved 5 to 2; }",
        "syntax='proto3'; message M { oneof o { string x=1; int32 X=2; } }",
        "syntax='proto3'; message M { int32 x=999999999999999999999999999; }"
    ];
    for inputs {
        output, error := Schema.protobuf_generate(it);
        expect_equal(output.count, 0);
        expect(error.message.count > 0);
        free(error.message);
    }
} @test

namespace_collisions :: () {
    value: Collisions.Node;
    bytes := Proto.encode(value);

    defer free(bytes.data);
    decoded, error := Proto.decode(Collisions.Node, bytes);

    require(error.kind == .NONE);
    defer Proto.free_protobuf(*decoded);
    map: Collisions.Map;
    mbytes := Proto.encode(map);

    defer free(mbytes.data);
    m, me := Proto.decode(Collisions.Map, mbytes);

    require(me.kind == .NONE);
    defer Proto.free_protobuf(*m);
    expect(Proto.equal(map, m));
    choice: Collisions.Variant;

    expect(choice.kind.which == .NONE);
    bytes_reserved := u8.[24, 1, 32, 2, 40, 3, 48, 4, 56, 5];
    decoded_choice, ce := Proto.decode(Collisions.Variant, bytes_reserved);

    require(ce.kind == .NONE);
    defer Proto.free_protobuf(*decoded_choice);
    expect(decoded_choice.kind.which == .PAYLOAD && decoded_choice.kind.payload_ == 5);
    choice.kind.which = .TYPE;
    choice.kind.type_ = 1;
    encoded_choice := Proto.encode(choice);

    defer free(encoded_choice.data);
    expect(encoded_choice.count == 2 && encoded_choice[0] == 24);
} @test

strip_prefix_keeps_names_aliases_use :: () {
    source :: "syntax='proto3'; enum Mode { option allow_alias = true; MODE_UNSPECIFIED = 0; UNSPECIFIED = 0; MODE_FAST = 1; FAST = 1; MODE_SLOW = 2; }";
    output, error := Schema.protobuf_generate(source, .{ strip_enum_prefix = true });

    require(error.message.count == 0);
    defer free(output);
    expect(contains(output, "MODE_UNSPECIFIED :: 0"));
    expect(contains(output, "UNSPECIFIED :: 0"));
    expect(contains(output, "MODE_FAST :: 1"));
    expect(contains(output, "SLOW :: 2"));
    expect(!contains(output, "MODE_SLOW"));
} @test

built_in_option_and_type_schemas :: () {
    source :: #string END
syntax = 'proto3';
import 'google/protobuf/descriptor.proto';
import 'google/protobuf/api.proto';
import 'google/protobuf/type.proto';
extend google.protobuf.FieldOptions { string label = 50001; }
extend google.protobuf.MethodOptions { string route = 50002; }
message M { string a = 1 [(label) = 'x']; google.protobuf.Api api = 2; google.protobuf.Field.Kind kind = 3; }
END;
    output, error := Schema.protobuf_generate(source);

    defer free(error.message);
    require(error.message.count == 0);
    defer free(output);
    expect(contains(output, "FieldOptions :: struct"));
    expect(contains(output, "Api :: struct"));
    expect(contains(output, "SourceContext :: struct"));
} @test
