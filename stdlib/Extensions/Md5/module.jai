// MD5 (RFC 1321) with a raw 16-byte digest and an incremental interface.
//
// The `md5` module returns the digest as hex text only, and only for a string held whole in memory. This one hands back
// the 16 bytes themselves (to compare, store or feed to another hash) and lets you hash data as it arrives, in pieces of
// any size. Both agree with the RFC 1321 test suite.
//
// MD5 is broken as a security measure: collisions are cheap to make. Use it for checksums and for formats that ask for
// it, not for signatures or passwords.
//
// ```jai
// #import "Extensions/Md5";
// digest := md5_digest("abc");
// hex := md5_hex(digest);
// defer free(hex);
// assert(hex == "900150983cd24fb0d6963f7d28e17f72");
//
// // The same digest from pieces.
// state := md5_begin();
// md5_update(*state, "a");
// md5_update(*state, "bc");
// assert(md5_digests_equal(md5_finish(*state), digest));
// ```

#scope_file
#load "md5.jai";
