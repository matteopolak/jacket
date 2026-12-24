// Ours: removing the loop's entry a second time stops the program instead of miscounting the table
// test: should_fail("Hash_Table: this entry was already removed")
#import "Basic";
#import "Hash_Table";

main :: () {
    table: Table(int, int);

    table_add(*table, 1, 1);
    table_add(*table, 2, 2);

    for table {
        remove it;
        remove it;
        break;
    }
}

//= stdout
