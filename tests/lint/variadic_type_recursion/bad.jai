#import "Basic";

Leaf :: struct {
    x: int;
}

Box :: struct(types: ..Type) {
    first: types[0];
}

Tree :: Box(Leaf, Branch);

Branch :: struct {
    children: [..] *Tree;
}

main :: () {
    t: Tree;
    b: Branch;
    array_add(*b.children, *t);
    print("%\n", b.children.count);
}
