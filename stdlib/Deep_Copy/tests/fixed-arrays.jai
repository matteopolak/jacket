// Ours: the elements of a fixed array member are copied like any other member, what they point to included.
#import "Basic";
#import "Deep_Copy";

Node :: struct {
    value: s64;
}

Holder :: struct {
    nodes: [3] *Node;
    names: [2] string;
    grid: [2][2] Node;
    empty: [0] *Node;
    lists: [1][..] string;
}

main :: () {
    shared := Node.{ 7 };
    other := Node.{ 9 };
    holder: Holder;

    holder.nodes = .[*shared, *shared, *other];
    holder.names = .["ada", "grace"];
    holder.grid[1][1].value = 3;

    array_add(*holder.lists[0], "deep");
    defer array_free(holder.lists[0]);

    copy := Deep_Copy(*holder, .{ follow_struct_pointers = true });

    assert(copy.nodes[0] != *shared && copy.nodes[0] == copy.nodes[1] && copy.nodes[0].value == 7);
    assert(copy.nodes[2] != *other && copy.nodes[2].value == 9);
    assert(copy.names[1] == "grace" && copy.names[1].data != holder.names[1].data);
    assert(copy.grid[1][1].value == 3);
    assert(copy.lists[0].count == 1 && copy.lists[0].data != holder.lists[0].data && copy.lists[0][0] == "deep");

    numbers: [4] *Node = .[*other, null, null, null];
    array := Deep_Copy(*numbers, .{ follow_struct_pointers = true });

    assert(array.*[0] != *other && array.*[0].value == 9 && array.*[1] == null);
    print("ok\n");
}

//= stdout
//| ok
