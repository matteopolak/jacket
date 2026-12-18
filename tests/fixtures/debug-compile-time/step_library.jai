#import "Basic";
#import "Hash_Table";

filled :: #run -> s64 {
    table: Table(string, s64);
    table_resize(*table, 20);
    table_add(*table, "a", 1);
    table_add(*table, "b", 2);
    return table.count;
}

main :: () {
    print("%\n", filled);
}
