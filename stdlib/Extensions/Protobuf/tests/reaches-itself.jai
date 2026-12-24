// Ours: a message that contains itself fails to be written instead of recursing until the stack ends.
#import "Basic";
#import "String";
#import "Extensions/Testing";
Proto :: #import "Extensions/Protobuf";
Maps :: #import "Extensions/Hash_Map";
Loops :: #import "Extensions/Protobuf/Schema"(TEXT = #string END
syntax = "proto3";
import 'google/protobuf/struct.proto';
message Node {
  int32 id = 1;
  Node next = 2;
  repeated Node kids = 3;
  map<string, Node> named = 4;
  oneof choice { Node either = 5; }
  google.protobuf.Value value = 6;
}
END);

#scope_file
expect_refused :: (node: Loops.Node) {
    bytes, error := Proto.encode(node);

    expect_equal(error.kind, Proto.Protobuf_Error_Kind.TOO_DEEP);
    expect_equal(bytes.count, 0);
    expect_equal(Proto.size(node), cast(s64) 2147483648);

    text, json_error := Proto.to_json(node);

    expect_equal(json_error.kind, Proto.Protobuf_Error_Kind.TOO_DEEP);
    expect_equal(text.count, 0);
}

#scope_export

a_message_that_points_back_is_refused :: () {
    a, b: Loops.Node;

    a.next = *b;
    b.next = *a;

    expect_refused(a);

    // The next write starts afresh.
    b.next = null;
    bytes, error := Proto.encode(a);

    defer free(bytes.data);

    expect_equal(error.kind, Proto.Protobuf_Error_Kind.NONE);
} @test

every_kind_of_field_is_followed :: () {
    node: Loops.Node;

    node.choice.which = .EITHER;
    node.choice.either = *node;
    expect_refused(node);

    node.choice = .{};
    node.kids.data = *node;
    node.kids.count = 1;
    expect_refused(node);

    node.kids.count = 0;
    node.next = *node;
    node.choice.which = .EITHER;
    node.choice.either = *node;
    expect_refused(node);
} @test

a_map_value_that_holds_the_map_is_refused :: () {
    node: Loops.Node;
    Maps.insert(*node.named, "self", *node);
    defer Maps.free(*node.named);

    expect_refused(node);
} @test

a_long_chain_and_a_shared_message_are_written :: () {
    chain := NewArray(1000, Loops.Node);

    defer array_free(chain);

    for 0..chain.count - 2 chain[it].next = *chain[it + 1];

    bytes, error := Proto.encode(chain[0]);

    defer free(bytes.data);

    expect_equal(error.kind, Proto.Protobuf_Error_Kind.NONE);

    shared := Loops.Node.{ id = 1 };
    both := Loops.Node.{ next = *shared };
    both.choice.which = .EITHER;
    both.choice.either = *shared;
    text := Proto.to_text(both, .{ single_line = true });

    defer free(text);

    expect_equal(text, "next { id: 1 } either { id: 1 }");
} @test

// The text format has no error to return: the field that closes the circle is left out.
text_leaves_out_what_reaches_itself :: () {
    node := Loops.Node.{ id = 7 };

    node.next = *node;

    text := Proto.to_text(node, .{ single_line = true });

    defer free(text);

    expect(begins_with(text, "id: 7 next { id: 7 "), text);
    expect(text.count < 200, text);
} @test
