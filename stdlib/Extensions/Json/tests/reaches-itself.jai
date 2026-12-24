// Writing a value that reaches itself ends, with `null` where the writer stopped following it.
#import "Basic";
#import "Hash_Table";
#import "Extensions/Json";
String :: #import "String";
#if OS != .WASM Io :: #import "Extensions/Io";

Node :: struct {
    next: *Node;
}

Double :: struct {
    previous: *Double;
    next: *Double;
}

Kids :: struct {
    kids: [] Kids;
}

Keyed :: struct {
    table: *Table(string, Keyed);
}

List :: struct {
    value: int;
    next: *List;
}

errors: int;

count_errors :: (message: string, data: *void, info: Log_Info) {
    if info.common_flags & .ERROR errors += 1;
}

check :: (value: $T) {
    errors = 0;
    text := to_json(value,, temp);

    assert(String.contains(text, "null"), "%", text);
    assert(text.count < 2000, "% bytes", text.count);
    assert(errors == 1, "% errors", errors);

    _, error := from_json(Json_Value, text,, temp);

    assert(error.kind == .NONE, "%", error.message);
}

main :: () {
    context.logger = count_errors;

    node: Node;
    node.next = *node;
    check(node);

    ring: [2] Double;
    ring[0].next = *ring[1];
    ring[0].previous = *ring[1];
    ring[1].next = *ring[0];
    ring[1].previous = *ring[0];
    check(ring[0]);

    // A list linked both ways, without a ring: each node's `previous` leads back.
    chain: [20] Double;
    for *chain {
        if it_index it.previous = *chain[it_index - 1];
        if it_index + 1 < chain.count it.next = *chain[it_index + 1];
    }

    errors = 0;
    text := to_json(chain[0],, temp);

    assert(errors == 1 && text.count < 2000, "% errors, % bytes", errors, text.count);

    kids: [2] Kids;
    kids[0].kids = kids;
    kids[1].kids = kids;
    errors = 0;
    text = to_json(kids[0],, temp);
    assert(errors == 1 && text == "{\"kids\":[{\"kids\":null},{\"kids\":null}]}", "% %", errors, text);

    table: Table(string, Keyed);
    keyed: Keyed;
    keyed.table = *table;
    table_add(*table, "a", keyed);
    check(keyed);

    // Found within a few links, so it fits a fiber's stack.
    #if OS != .WASM Io.io_run(() {
        context.logger = count_errors;

        node: Node;
        node.next = *node;
        check(node);

        kids: Kids;
        kids.kids = .{ 1, *kids };
        check(kids);
        assert(String.contains(tprint("%", kids), "..."));
    });

    // Lists of any length are written whole, and a value reached twice is written twice.
    nodes: [1000] List;
    for *nodes {
        it.value = it_index;
        if it_index + 1 < nodes.count it.next = *nodes[it_index + 1];
    }

    errors = 0;
    text = to_json(nodes[0],, temp);
    assert(errors == 0 && String.contains(text, "{\"value\":999,\"next\":null}"), "%", text.count);

    leaf := List.{ 7, null };
    pair := (*List).[*leaf, *leaf];

    text = to_json(pair,, temp);
    assert(errors == 0 && text == "[{\"value\":7,\"next\":null},{\"value\":7,\"next\":null}]", text);
    print("ok\n");
}

//= stdout
//| ok
