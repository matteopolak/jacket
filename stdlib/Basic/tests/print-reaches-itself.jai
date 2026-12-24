// Printing a value that reaches itself through a view or an `Any` ends, with `...` where it stopped.
#import "Basic";
String :: #import "String";

Node :: struct {
    kids: [] Node;
}

Holder :: struct {
    value: Any;
}

Tree :: struct {
    name: string;
    children: [..] Tree;
}

check :: (text: string) {
    assert(String.contains(text, "..."), "%", text);
    assert(text.count < 10000, "% bytes", text.count);
}

main :: () {
    one: Node;
    one.kids = .{ 1, *one };

    check(tprint("%", one));

    // Two ways back: without a second rule this would take 2^32 steps.
    two: [2] Node;
    two[0].kids = two;
    two[1].kids = two;

    check(tprint("%", two[0]));

    holder: Holder;
    holder.value.type = type_info(Holder);
    holder.value.value_pointer = *holder;

    check(tprint("%", holder));

    // Data that only nests deeply enough to be real prints in full.
    leaf: Tree;
    leaf.name = "leaf";

    for 1..30 {
        parent: Tree;
        parent.name = "branch";
        array_add(*parent.children, leaf,, temp);
        leaf = parent;
    }

    text := tprint("%", leaf);

    assert(!String.contains(text, "...") && String.contains(text, "\"leaf\""), "%", text);
    print("ok\n");
}

// Ours: values that reach themselves
//= stdout
//| ok
