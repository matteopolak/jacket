// A decode that fails inside any kind of field frees everything it allocated, and free_protobuf
// releases what a decode that worked allocated. A tracking allocator counts the blocks left after
// decoding a message with every kind of field (strings, bytes, repeated and nested messages, a
// pointer to a message, a oneof, and maps in each of the three representations), cut off at
// every byte and with every byte replaced in turn.
#scope_file
#import "Basic";
#import "Extensions/Testing";
Proto :: #import "Extensions/Protobuf";
Api :: #import "Extensions/Protobuf/Schema"(PATH = #run Proto.beside("fixtures/all.proto"));
Flat :: #import "Extensions/Protobuf/Schema"(PATH = #run Proto.beside("fixtures/all.proto"), MAP = .ARRAY, STRIP_ENUM_PREFIX = true);
Tables :: #import "Extensions/Protobuf/Schema"(PATH = #run Proto.beside("fixtures/all.proto"), MAP = .TABLE);

Ext :: #import "Extensions/Protobuf/Schema"(TEXT = "syntax='proto2'; package ext; message Base { extensions 10 to 20; } message Inner { optional string s = 1; } extend Base { repeated Inner inners = 10; }");

// The wire form of `records` and `statuses` entries.
MAP_BYTES :: u8.[0xba, 0x01, 0x07, 0x0a, 0x01, 0x61, 0x12, 0x02, 0x08, 0x01, 0xba, 0x01, 0x07, 0x0a, 0x01, 0x61, 0x12, 0x02, 0x20, 0x02, 0xc2, 0x01, 0x04, 0x08, 0x01, 0x10, 0x01, 0xc2, 0x01, 0x04, 0x08, 0x01, 0x10, 0x02, 0xc2, 0x01, 0x00];

// A message that reaches every kind of allocation.
whole_message :: () -> [] u8 {
    M :: Api.sample.api.All;
    C :: M.Child;

    original: M;

    original.text = copy_string("some text");
    original.data = cast([] u8) copy_string("some bytes");
    original.child = New(C);
    original.child.label = copy_string("child");
    original.child.next = New(C);
    original.child.next.label = copy_string("grandchild");

    array_add(*original.labels, copy_string("one"));
    array_add(*original.labels, copy_string("two"));
    array_add(*original.children, .{ label = copy_string("kid") });
    array_add(*original.packed, 1);
    array_add(*original.packed, 2);
    original.via.which = .POST;
    original.via.post = New(C);
    original.via.post.label = copy_string("post");

    encoded := Proto.encode(original);

    Proto.free_protobuf(*original);

    all: [..] u8;

    array_add(*all, ..encoded);
    array_add(*all, ..MAP_BYTES);
    free(encoded.data);

    return all;
}

release_after :: ($T: Type, bytes: [] u8, label: string) {
    tally: Tally;
    decoded: bool;

    {
        push_allocator(tally_proc, *tally);

        value, error := Proto.decode(T, bytes);

        decoded = error.kind == .NONE;

        if decoded Proto.free_protobuf(*value);
    }

    expect(tally.outstanding == 0, tprint("% left % blocks allocated", label, tally.outstanding));
}

sweep :: ($T: Type) {
    bytes := whole_message();

    defer free(bytes.data);

    release_after(T, bytes, "the whole message");

    for length: 0..bytes.count - 1 {
        release_after(T, .{ length, bytes.data }, tprint("the first % bytes", length));
    }

    for offset: 0..bytes.count - 1 {
        copy := NewArray(bytes.count, u8);

        memcpy(copy.data, bytes.data, bytes.count);
        copy[offset] = 0xff;
        release_after(T, copy, tprint("byte % replaced", offset));
        free(copy.data);
    }
}

#scope_export

every_field_kind_is_released :: () {
    sweep(Api.sample.api.All);
    sweep(Flat.sample.api.All);
    sweep(Tables.sample.api.All);
} @test

// Each element of a repeated message extension records its own borrowed strings, so freeing all of them frees each
// block once and nothing inside the message.
repeated_message_extensions_are_released :: () {
    base: Ext.ext.Base;

    defer Proto.free_protobuf(*base);

    for string.["first element, long enough to matter", "second element, long enough to matter"] {
        inner: Ext.ext.Inner;
        inner.s = .{ true, it };

        Proto.add(*base, Ext.ext.inners, inner);
    }

    tally: Tally;

    {
        push_allocator(tally_proc, *tally);

        values := Proto.get(*base, Ext.ext.inners);

        expect(values.count == 2);
        Proto.free_protobuf(*values);
    }

    expect(tally.outstanding == 0, tprint("% blocks left allocated", tally.outstanding));
} @test
