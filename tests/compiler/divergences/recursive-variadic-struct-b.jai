// Branch holds Trees only through pointers, so Tree :: Box(Leaf, Branch) has a finite size. It
// compiles with a variadic `..Type` parameter just as with fixed ones.

#import "Basic";

Leaf :: struct {
    x: int;
}

Box :: struct(types: ..Type) {
    first: types[0];
    second: types[1];
} // stores values of both type arguments

Tree :: Box(Leaf, Branch);

Branch :: struct {
    children: [..] *Tree;
} // a pointer, so Branch's size doesn't depend on Tree

main :: () {
    t: Tree;
    b: Branch;

    array_add(*b.children, *t);
    print("size_of(Branch)=% children=%\n", size_of(Branch), b.children.count);
    assert(b.children.count == 1);
    assert(b.children[0] == *t);
    print("ok\n");
}
