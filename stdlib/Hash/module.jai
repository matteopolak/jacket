// Hash functions for strings, bytes and scalars: `get_hash` for general use, `fnv1a_hash` and `sdbm_hash` for bytes, `djb2_hash` for strings.
//
// The functions are fast and well spread, not secure: don't use them for passwords or to guard against crafted input.
//
// ```jai
// assert(get_hash("jacket") == get_hash("jacket"));
// assert(get_hash(1) != get_hash(2));
// ```

#scope_file
#load "hash.jai";
