// Base64 encoding and decoding, in the standard alphabet and the URL-safe one.
//
// Results are allocated with the context allocator and the caller frees them. Decoding reports
// invalid input through a `success` result instead of failing; see `base64_decode`.
//
// ```jai
// encoded := base64_encode("hello");
// defer free(encoded);
// assert(encoded == "aGVsbG8=");
// ```

#scope_file
#load "base64.jai";
