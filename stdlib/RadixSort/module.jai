// Ranks `u32`, `u64` and `float` data by radix sorting, without moving it: `sort` fills a
// `RadixSort` and `rank` says which input element comes next.
//
// ```jai
// values := u32.[3, 1, 2];
// sorter: RadixSort;
// sort(*sorter, values);
// assert(values[rank(*sorter, 0)] == 1 && values[rank(*sorter, 2)] == 3);
// free_resources(*sorter);
// ```

#load "radixsort.jai";

#scope_file
