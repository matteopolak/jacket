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

main :: () {
    t: Tree;
    print("%\n", size_of(Tree));
}
