// A collection with stable element addresses, grown a fixed-size bucket at a time.
//
// ```jai
// nodes: Bucket_Array(int, 64);
// locator, node := bucket_array_add(*nodes, 1);
// for 2..1000 bucket_array_add(*nodes, it);
// assert(node.* == 1); // the address did not change while the array grew
// assert(bucket_array_find(*nodes, locator) == 1);
// bucket_array_reset(*nodes);
// ```

#load "bucket-array.jai";

#scope_file
