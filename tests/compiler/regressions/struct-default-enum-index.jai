// A struct default that writes one element of an inline array accepts an enum value, or a difference of
// enum values, as the index, as an index in a procedure does.
#import "Basic";

Register :: enum {
    NONE :: 0;
    FIRST :: 1;
    AL :: FIRST;
    AX;
    CL;
}

Table :: struct {
    cells: [3] int;

    cells[Register.AX - Register.FIRST] = 20;
    cells[Register.CL - Register.FIRST] = 30;
    cells[Register.NONE] = 10;
}

main :: () {
    t: Table;

    print("% % %\n", t.cells[0], t.cells[1], t.cells[2]);
    assert(t.cells[0] == 10);
    assert(t.cells[1] == 20);
    assert(t.cells[2] == 30);
}
