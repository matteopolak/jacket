#import "Basic";

Leaf :: struct {
    x: int;
}

Box :: struct(A: Type, B: Type) {
    first: A;
}

Tree :: Box(Leaf, Branch);

Branch :: struct {
    children: [..] *Tree;
}

Pair :: struct(types: ..Type) {
    COUNT :: types.count;
    tag: u8;
}

Plain :: Pair(Leaf, Leaf);

main :: () {
    t: Tree;
    b: Branch;

    array_add(*b.children, *t);
    p: Plain;

    print("% %\n", b.children.count, p.tag);
}
