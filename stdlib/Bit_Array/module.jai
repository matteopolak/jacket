// A fixed-length sequence of bits packed into words.
//
// ```jai
// seen := make_bit_array(100);
// defer deinit(*seen);
// seen[42] = true;
// assert(seen[42] && !seen[43]);
// ```

#load "bit-array.jai";

#scope_file
