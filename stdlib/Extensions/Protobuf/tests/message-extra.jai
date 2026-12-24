// A generated message carries one pointer of bookkeeping. It points to a record that holds the
// unknown fields and the decode storage, and exists only when a message has either.
// In the byte strings below, unknown field 100 is `a0 06 NN` (a varint), 101 is `aa 06 LEN ...`
// and 150 is `b0 09 NN`.
#scope_file
#import "Basic";
#import "Extensions/Testing";
Proto :: #import "Extensions/Protobuf";
Plain :: #import "Extensions/Protobuf/Schema"(TEXT = #string END
syntax = "proto3";
package plain;
message Attribute { string key = 1; string value = 2; int64 number = 3; }
message Holder { Attribute inner = 1; repeated Attribute items = 2; }
END);

Api :: #import "Extensions/Protobuf/Schema"(TEXT = #string END
syntax = "proto2";
package extra;
message Base {
    optional int32 id = 1;
    optional Base child = 2;
    repeated Base kids = 3;
    extensions 100 to 199;
}
extend Base {
    optional int32 count = 100;
    optional string label = 101;
}
END);

Base :: Api.extra.Base;

Trees :: #import "Extensions/Protobuf/Schema"(TEXT = #string END
syntax = "proto3";
package trees;
import "google/protobuf/struct.proto";
message Leaf { string label = 1; string other = 2; repeated string tags = 3; Leaf next = 4; }
message Tree {
    Leaf child = 1;
    oneof choice { Leaf picked = 2; }
    google.protobuf.Struct data = 3;
}
END);

Leaf :: Trees.trees.Leaf;
Tree :: Trees.trees.Tree;

// A leaf decoded on its own, so it owns the blocks that hold its strings.
separate_leaf :: () -> *Leaf {
    // Leaf { label "old label", other "kept", tags ["one"], next { label "below" } }
    bytes := u8.[
        0x0a, 0x09, 0x6f, 0x6c, 0x64, 0x20, 0x6c, 0x61, 0x62, 0x65, 0x6c,
        0x12, 0x04, 0x6b, 0x65, 0x70, 0x74,
        0x1a, 0x03, 0x6f, 0x6e, 0x65,
        0x22, 0x07, 0x0a, 0x05, 0x62, 0x65, 0x6c, 0x6f, 0x77,
    ];

    leaf := New(Leaf);
    error: Proto.Protobuf_Error;
    leaf.*, error = Proto.decode(Leaf, bytes);

    expect(error.kind == .NONE);

    return leaf;
}

// Merges into a tree whose messages were each decoded on their own.
merge_into_separate_messages :: (merge: (tree: *Tree) -> Proto.Protobuf_Error, name: string) {
    state: Tracker;

    ctx := context;
    ctx.allocator = .{ tracker_proc, *state };

    push_context ctx {
        tree: Tree;
        error: Proto.Protobuf_Error;

        tree.child = separate_leaf();
        // The leaf below is replaced by one with blocks of its own.
        below := New(Leaf);
        below.next = separate_leaf();
        tree.child.next = below;
        tree.choice.which = .PICKED;
        tree.choice.picked = separate_leaf();
        tree.data = New(type_of(tree.data.*));
        // Struct { fields { "k": true } }
        tree.data.*, error = Proto.decode(type_of(tree.data.*), u8.[0x0a, 0x07, 0x0a, 0x01, 0x6b, 0x12, 0x02, 0x20, 0x01]);
        expect(error.kind == .NONE);

        error = merge(*tree);
        expect(error.kind == .NONE, tprint("%: %", name, Proto.error_text(error)));

        for (*Leaf).[tree.child, tree.child.next.next, tree.choice.picked] {
            expect_equal(it.label, "new");
            expect_equal(it.other, "kept");
            expect_equal(it.tags, string.["one", "two"]);
        }

        Proto.free_protobuf(*tree);
    }

    expect(state.live.count == 0, tprint("%: % blocks left", name, state.live.count));
    expect(state.stray_frees == 0, tprint("%: % stray frees", name, state.stray_frees));
    array_free(state.live);
}

// Records every live allocation and counts frees of memory it did not hand out, which is what
// freeing a block-held pointer, a borrowed input or a record twice looks like.
Tracker :: struct {
    live: [..] *void;
    stray_frees: s64;
}

tracker_proc :: (mode: Allocator_Mode, size: s64, old_size: s64, old: *void, data: *void) -> *void {
    state := cast(*Tracker) data;
    parent := context.default_allocator;

    ctx := context;
    ctx.allocator = parent;

    if mode == .FREE {
        if !old return null;

        found := -1;

        for state.live if it == old {
            found = it_index;
            break;
        }

        if found < 0 {
            state.stray_frees += 1;
            return null;
        }

        push_context ctx {
            array_unordered_remove_by_index(*state.live, found);
        }
    } else {
        result := parent.proc(mode, size, old_size, old, parent.data);

        push_context ctx {
            if mode == .RESIZE && old {
                for state.live if it == old {
                    state.live[it_index] = result;
                    break;
                }
            } else array_add(*state.live, result);
        }

        return result;
    }

    return parent.proc(mode, size, old_size, old, parent.data);
}

#scope_export

message_adds_one_pointer :: () {
    // The fields as written in the schema, then the bookkeeping pointer, padded as any struct is.
    Attribute_Fields :: struct {
        key: string;
        value: string;
        number: s64;
        record: *void;
    }

    Base_Fields :: struct {
        id: Proto.Protobuf_Optional(s32);
        child: *Base;
        kids: [..] Base;
        record: *void;
    }

    expect_equal(size_of(Plain.plain.Attribute), size_of(Attribute_Fields));
    expect_equal(size_of(Base), size_of(Base_Fields));
} @test

nested_unknown_fields_survive_encode_and_merge :: () {
    // Holder { inner { key "k", unknown 100 = 5 }, items [{ number 1, unknown 101 = "ab" }] }
    bytes := u8.[
        0x0a, 0x06, 0x0a, 0x01, 0x6b, 0xa0, 0x06, 0x05,
        0x12, 0x07, 0x18, 0x01, 0xaa, 0x06, 0x02, 0x61, 0x62,
    ];

    value, error := Proto.decode(Plain.plain.Holder, bytes);

    require(error.kind == .NONE);
    defer Proto.free_protobuf(*value);

    expect(Proto.bytes_equal(Proto.unknown_fields(value.inner), u8.[0xa0, 0x06, 0x05]));
    expect(Proto.bytes_equal(Proto.unknown_fields(*value.items[0]), u8.[0xaa, 0x06, 0x02, 0x61, 0x62]));
    expect_equal(Proto.unknown_fields(*value).count, 0);

    encoded, encode_error := Proto.encode(value);

    require(encode_error.kind == .NONE);
    defer free(encoded.data);
    expect(Proto.bytes_equal(encoded, bytes));

    again, again_error := Proto.decode(Plain.plain.Holder, encoded);

    require(again_error.kind == .NONE);
    defer Proto.free_protobuf(*again);
    expect(Proto.equal(value, again));

    // Merging the same input appends the unknown bytes of the message it merges into.
    require(Proto.merge(*value, bytes).kind == .NONE);
    expect_equal(Proto.unknown_fields(value.inner).count, 6);
    expect_equal(Proto.unknown_fields(*value.items[0]).count, 5);
    expect_equal(value.items.count, 2);
    expect(!Proto.equal(value, again));
} @test

extensions_on_decoded_and_hand_built_messages :: () {
    // Base { id 1, child { id 2, count 9 }, kids [{ id 3 }, { id 4, label "x" }] }
    bytes := u8.[
        0x08, 0x01,
        0x12, 0x05, 0x08, 0x02, 0xa0, 0x06, 0x09,
        0x1a, 0x02, 0x08, 0x03,
        0x1a, 0x06, 0x08, 0x04, 0xaa, 0x06, 0x01, 0x78,
    ];

    state: Tracker;

    ctx := context;
    ctx.allocator = .{ tracker_proc, *state };

    push_context ctx {
        value, error := Proto.decode(Base, bytes);

        require(error.kind == .NONE);

        // A child that has unknown fields, one that has none, and a top-level message.
        expect_equal(Proto.get(value.child, Api.extra.count), 9);
        expect(Proto.set(value.child, Api.extra.count, 11).kind == .NONE);
        expect(Proto.set(value.child, Api.extra.label, "a label long enough to outgrow the old bytes").kind == .NONE);
        expect_equal(Proto.get(value.child, Api.extra.count), 11);

        expect(!Proto.has(*value.kids[0], Api.extra.count));
        expect(Proto.set(*value.kids[0], Api.extra.count, 5).kind == .NONE);
        expect_equal(Proto.get(*value.kids[0], Api.extra.count), 5);
        Proto.clear(*value.kids[0], Api.extra.count);
        expect(!Proto.has(*value.kids[0], Api.extra.count));
        expect_equal(Proto.unknown_fields(*value.kids[0]).count, 0);

        expect_equal(Proto.get(*value.kids[1], Api.extra.label), "x");
        Proto.clear(*value.kids[1], Api.extra.label);
        expect(!Proto.has(*value.kids[1], Api.extra.label));

        expect(Proto.set(*value, Api.extra.count, 1).kind == .NONE);
        expect_equal(Proto.get(*value, Api.extra.count), 1);

        // Decoding again on top of the message keeps the extensions it already has.
        require(Proto.merge(*value, bytes).kind == .NONE);
        expect_equal(Proto.get(*value, Api.extra.count), 1);
        expect_equal(value.kids.count, 4);

        Proto.free_protobuf(*value);
        Proto.free_protobuf(*value);
    }

    expect_equal(state.live.count, 0);
    expect_equal(state.stray_frees, 0);

    push_context ctx {
        built: Base;

        expect(!Proto.has(*built, Api.extra.count));
        expect(Proto.set(*built, Api.extra.count, 3).kind == .NONE);
        expect(Proto.set(*built, Api.extra.label, "hand").kind == .NONE);
        expect_equal(Proto.get(*built, Api.extra.count), 3);
        Proto.clear(*built, Api.extra.count);
        expect(!Proto.has(*built, Api.extra.count));
        expect_equal(Proto.get(*built, Api.extra.label), "hand");

        // A hand-built message that gains storage by decoding frees both.
        require(Proto.merge(*built, bytes).kind == .NONE);
        expect_equal(Proto.get(*built, Api.extra.label), "hand");
        expect_equal(Proto.get(built.child, Api.extra.count), 9);

        Proto.free_protobuf(*built);
    }

    expect_equal(state.live.count, 0);
    expect_equal(state.stray_frees, 0);
    array_free(state.live);
} @test

borrowed_messages_keep_unknown_fields :: () {
    bytes := u8.[0x12, 0x05, 0x08, 0x02, 0xa0, 0x06, 0x09, 0x1a, 0x02, 0x08, 0x03];

    state: Tracker;

    ctx := context;
    ctx.allocator = .{ tracker_proc, *state };

    push_context ctx {
        value, error := Proto.decode(Base, bytes, .{ borrow = true });

        require(error.kind == .NONE);
        expect_equal(Proto.get(value.child, Api.extra.count), 9);
        expect(Proto.unknown_fields(value.child).count == 3);
        expect(Proto.set(value.child, Api.extra.label, "x").kind == .NONE);
        Proto.free_protobuf(*value);
    }

    expect_equal(state.live.count, 0);
    expect_equal(state.stray_frees, 0);
    array_free(state.live);
} @test

json_round_trip_with_unknown_fields :: () {
    // The unknown field 150 has no JSON form; the extension and the known fields do.
    bytes := u8.[0x08, 0x01, 0xa0, 0x06, 0x07, 0xb0, 0x09, 0x01, 0x12, 0x05, 0x08, 0x02, 0xa0, 0x06, 0x09];

    value, error := Proto.decode(Base, bytes);

    require(error.kind == .NONE);
    defer Proto.free_protobuf(*value);

    text, json_error := Proto.to_json(value);

    require(json_error.kind == .NONE);
    defer free(text.data);

    back, back_error := Proto.from_json(Base, text);

    require(back_error.kind == .NONE);
    defer Proto.free_protobuf(*back);
    expect_equal(back.id.value, 1);
    expect_equal(Proto.get(*back, Api.extra.count), 7);
    expect_equal(Proto.get(back.child, Api.extra.count), 9);
    expect_equal(Proto.unknown_fields(*back).count, 3);

    again, again_error := Proto.to_json(back);

    require(again_error.kind == .NONE);
    defer free(again.data);
    expect_equal(again, text);
} @test

merging_into_messages_decoded_on_their_own :: () {
    merge_into_separate_messages((tree: *Tree) -> Proto.Protobuf_Error {
        leaf := Leaf.{ label = "new" };
        leaf.tags.allocator = temp;
        array_add(*leaf.tags, "two");

        below := Leaf.{ next = *leaf };
        child := leaf;
        child.next = *below;

        source := Tree.{ child = *child };
        source.choice.which = .PICKED;
        source.choice.picked = *leaf;

        bytes, error := Proto.encode(source);
        if error.kind != .NONE return error;

        defer free(bytes.data);

        return Proto.merge(tree, bytes);
    }, "binary");

    merge_into_separate_messages((tree: *Tree) -> Proto.Protobuf_Error {
        return Proto.merge_json(tree, "{\"child\":{\"label\":\"new\",\"tags\":[\"two\"],\"next\":{\"next\":{\"label\":\"new\",\"tags\":[\"two\"]}}},\"picked\":{\"label\":\"new\",\"tags\":[\"two\"]},\"data\":{\"k\":1}}");
    }, "JSON");

    merge_into_separate_messages((tree: *Tree) -> Proto.Protobuf_Error {
        return Proto.merge_text(tree, "child { label: 'new' tags: 'two' next { next { label: 'new' tags: 'two' } } } picked { label: 'new' tags: 'two' } data { fields { key: 'k' value { number_value: 1 } } }");
    }, "text");
} @test
