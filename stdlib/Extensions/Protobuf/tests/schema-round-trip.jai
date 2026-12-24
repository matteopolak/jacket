// Ours: messages whose names clash with keywords, with each other or with the generated code's own names keep their
// values through the wire and JSON forms.
#import "Basic";

Proto :: #import "Extensions/Protobuf";
Collisions :: #import "Extensions/Protobuf/Schema"(TEXT = "syntax='proto3'; message Node { Node next=1; } message Field { Node value=1; } message Map { map<string,int32> values=1; } message Variant { oneof kind { int32 n=1; string s=2; int32 type=3; int32 which=4; int32 none=5; int32 proto_x=6; int32 payload=7; } } message Reader { Field value=1; }");

// Messages named like the parameters and locals of the generated procedures.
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

// Words Jai reserves as message, field and enum value names.
Reserved :: #import "Extensions/Protobuf/Schema"(TEXT = #string END
syntax = "proto3";
message ifx { int32 code_of = 1; }
message interface { int32 is_constant = 1; }
enum E { ZERO = 0; initializer_of = 1; }
message M { ifx ifx = 1; interface interface = 2; E code_of = 3; repeated ifx many = 4; map<string, interface> keyed = 5; }
END);

// Every kind of default, none of which is written until the field is set.
Defaults :: #import "Extensions/Protobuf/Schema"(TEXT = #string END
syntax = "proto2";
enum E { FIRST = 0; SECOND = 1; }
message M {
  optional int32 i = 1 [default = -010];
  optional uint64 u = 2 [default = 0xff];
  optional double d = 3 [default = .5];
  optional float f = 4 [default = -nan];
  optional bool b = 5 [default = true];
  optional string s = 6 [default = "text"];
  optional bytes y = 7 [default = "\001\002"];
  optional E e = 8 [default = SECOND];
}
END);

#scope_file

// `text` read as a `T` survives a trip through the wire form and is written back as it was.
round_trip :: ($T: Type, text: string, loc := #caller_location) {
    value, error := Proto.from_json(T, text);

    require(error.kind == .NONE, error.message, loc = loc);
    defer Proto.free_protobuf(*value);

    bytes, failure := Proto.encode(value);

    require(failure.kind == .NONE, loc = loc);
    defer free(bytes.data);

    back, decoded := Proto.decode(T, bytes);

    require(decoded.kind == .NONE, loc = loc);
    defer Proto.free_protobuf(*back);

    // The same message twice over is one message with the two merged.
    merged := Proto.merge(*back, bytes);

    expect(merged.kind == .NONE, loc = loc);

    written := Proto.to_json(value);

    defer free(written);
    expect_equal(written, text, loc = loc);
}

#scope_export

names_that_clash_round_trip :: () {
    round_trip(Collisions.Node, "{\"next\":{\"next\":{}}}");
    round_trip(Collisions.Field, "{\"value\":{\"next\":{}}}");
    round_trip(Collisions.Map, "{\"values\":{\"k\":1}}");
    round_trip(Collisions.Reader, "{\"value\":{\"value\":{}}}");

    for string.["{\"n\":1}", "{\"s\":\"x\"}", "{\"type\":3}", "{\"which\":4}", "{\"none\":5}", "{\"protoX\":6}", "{\"payload\":7}"] {
        round_trip(Collisions.Variant, it);
    }

    builder: String_Builder;

    append(*builder, "{");
    for 1..21 print_to_builder(*builder, "\"f%\":{\"x\":%},", it, it);

    append(*builder, "\"keyed\":{\"k\":{\"x\":2}},\"many\":[{\"x\":3}],\"either\":{\"x\":4},\"needed\":{\"x\":5}}");

    text := builder_to_string(*builder);

    defer free(text);
    round_trip(Locals.M, text);
} @test

reserved_words_round_trip :: () {
    round_trip(Reserved.M, "{\"ifx\":{\"codeOf\":1},\"interface\":{\"isConstant\":2},\"codeOf\":\"initializer_of\",\"many\":[{\"codeOf\":3}],\"keyed\":{\"k\":{\"isConstant\":4}}}");
} @test

defaults_are_written_only_when_set :: () {
    value: Defaults.M;

    bytes := Proto.encode(value);

    expect_equal(bytes.count, 0);
    free(bytes.data);
    round_trip(Defaults.M, "{}");
    round_trip(Defaults.M, "{\"i\":1,\"u\":\"2\",\"d\":1.5,\"f\":2.5,\"b\":false,\"s\":\"other\",\"y\":\"AwQ=\",\"e\":\"FIRST\"}");
} @test
