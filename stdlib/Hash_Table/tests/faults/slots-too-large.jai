// Ours: a slot count whose size in bytes overflows fails instead of allocating a small array
// test: should_fail("Hash_Table: that many entries cannot be sized")
#import "Hash_Table";

main :: () {
    table: Table(int, int);
    expand(*table, 0x1000_0000_0000_0000);
}

//= stdout
