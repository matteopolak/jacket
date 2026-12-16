# Md5

`#import "Extensions/Md5"` gives MD5 (RFC 1321) as 16 raw bytes, and lets you hash data as it arrives. The `md5` module returns hex text of a string held whole; this one does not.

```jai
#import "Extensions/Md5";

digest := md5_digest("abc");   // Md5_Digest with 16 bytes
hex := md5_hex(digest);        // "900150983cd24fb0d6963f7d28e17f72"
defer free(hex);

state := md5_begin();
md5_update(*state, "a");
md5_update(*state, "bc");
assert(md5_digests_equal(md5_finish(*state), digest));
```

- `md5_digest(data)` is `md5_begin`, one `md5_update` and `md5_finish`.
- Pieces of any size, including empty ones, give the digest of the pieces joined.
- `md5_finish` spends the state; call `md5_begin` for the next input. A state is plain data, so a copy branches the computation.
- `md5_hex` returns 32 lowercase characters from `context.allocator`; the caller frees them.

MD5 is broken as a security measure. Use it for checksums and formats that ask for it. The tests run RFC 1321's suite, a million `a`s in uneven pieces, and every split point of every length around the block and padding edges.
