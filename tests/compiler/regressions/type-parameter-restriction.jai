// `$T: Type/Node` restricts a type parameter as `$T/Node` restricts an argument's type: the
// type must be `Node` or have it as a `using` base (no `#as` needed).
#import "Basic";

Node :: struct {
    id: int;
}

Leaf :: struct {
    using base: Node;
    value: float;
}

make :: ($T: Type / Node) -> *T {
    t := New(T);
    t.id = 42;
    return t;
}

main :: () {
    leaf := make(Leaf);

    assert(leaf.id == 42 && leaf.base.id == 42);

    node := make(Node);

    assert(node.id == 42);
    print("ok\n");
}
// Cites: [@jblow-stream-2020-12-03-programming-3, 2:54:04], [@jblow-stream-2026-02-07-slow-day-lets-get-it-done, 0:11:41]
