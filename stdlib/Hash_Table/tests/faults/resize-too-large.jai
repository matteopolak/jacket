// Ours: resizing to more entries than any table can size fails instead of doing nothing
// test: should_fail("Hash_Table: that many entries cannot be sized")
#import "Hash_Table";

main :: () {
    table: Table(int, int);
    table_resize(*table, 0x4000_0000_0000_0000);
}

//= stdout
