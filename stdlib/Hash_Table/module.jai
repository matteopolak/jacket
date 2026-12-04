// `Table(Key, Value)` maps keys to values.
//
// `Extensions/Hash_Map` is an opt-in alternative that stores each key once. In the repository's
// benchmark it is faster at 100,000 and 1,000,000 entries on every workload measured, and for
// lookups and iteration at 1,000; `Table` is faster only at inserting into and churning small maps.
//
// | Feature | Table | Extensions/Hash_Map |
// | --- | --- | --- |
// | Layout | one array of hash, key and value entries, linear probing | control bytes and entries in one allocation, 16 slots compared per step |
// | Grows at | 70% full (`LOAD_FACTOR_PERCENT`) | 7/8 full |
// | Equal keys | `table_add` keeps several entries for one key | each key is stored once |
//
// ```jai
// table: Table(string, int);
// table_add(*table, "one", 1);
// found, value := table_find(*table, "one");
// assert(found && value == 1);
// ```

// Canonical declarations are instantiated in this public module scope.
#load "hash-table.jai";
