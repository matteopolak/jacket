// Ours: a list far longer than the call stack is deep copies, and values are visited in declaration order
#import "Basic";
D :: #import "Deep_Copy";

Node :: struct {
    next: *Node;
    value: s64;
}

Leaf :: struct {
    name: string;
}

Tree :: struct {
    first: string;
    left: *Leaf;
    names: [] string;
    last: string;
}

note :: (input: string, data: *void) -> string {
    seen := cast(*String_Builder) data;
    append(seen, input);
    return input;
}

main :: () {
    head: *Node;

    for 1..200_000 {
        node := New(Node);
        node.next = head;
        node.value = it;
        head = node;
    }

    copy := D.Deep_Copy(*head.*, .{});
    expected: s64 = 200_000;
    original := head;

    node := copy;

    while node {
        assert(node != original && node.value == expected);
        original = original.next;
        expected -= 1;
        node = node.next;
    }

    print("% left\n", expected);

    leaf := Leaf.{ "b" };
    names := string.["c", "d"];
    tree := Tree.{ "a", *leaf, names, "e" };
    order: String_Builder;

    D.Deep_Copy(*tree, .{ string_mapper_proc = note, string_mapper_data = *order });
    print("%\n", builder_to_string(*order));
}

//= stdout
//| 0 left
//| abcde
