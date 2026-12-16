// MD5 against the test suite of RFC 1321, appendix A.5, plus the invariants an incremental interface has to keep.
#import "Basic";
#import "md5";
#import "Extensions/Md5";

check :: (input: string, expected: string) {
    digest := md5_digest(input);
    hex := md5_hex(digest);
    defer free(hex);

    assert(hex == expected);
}

main :: () {
    check("", "d41d8cd98f00b204e9800998ecf8427e");
    check("a", "0cc175b9c0f1b6a831c399e269772661");
    check("abc", "900150983cd24fb0d6963f7d28e17f72");
    check("message digest", "f96b697d7cb7938d525a2f31aaf161d0");
    check("abcdefghijklmnopqrstuvwxyz", "c3fcd3d76192e4007dfb496cca67e13b");
    check("ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789", "d174ab98d277d9f5a5611c2c9f419d9f");
    check("12345678901234567890123456789012345678901234567890123456789012345678901234567890", "57edf4a22be3c955ac49da2e2107b67a");

    // The raw bytes, not their text: the empty digest starts d4 1d 8c d9 and ends 7e.
    empty := md5_digest("");

    assert(empty.bytes.count == 16);
    assert(empty.bytes[0] == 0xd4 && empty.bytes[1] == 0x1d && empty.bytes[2] == 0x8c && empty.bytes[3] == 0xd9 && empty.bytes[15] == 0x7e);

    // One million "a" fed in uneven pieces: 1000000 = 7 * 142857 + 1.
    state := md5_begin();
    piece := alloc_string(142857);

    defer free(piece);
    memset(piece.data, #char "a", piece.count);

    for 0..6 md5_update(*state, piece);

    md5_update(*state, "a");
    million := md5_finish(*state);
    million_hex := md5_hex(million);

    defer free(million_hex);

    assert(million_hex == "7707d6ae4e027c70eea2a935c2296f21");

    // Every split point of every length around the block and padding edges gives the one-shot digest,
    // and agrees with the hex-only `md5` module.
    input: [200] u8;
    for *input it.* = cast,trunc(u8) (it_index * 7 + 3);

    for length: 0..input.count {
        text := string.{ length, input.data };
        whole := md5_digest(text);
        reference := md5(text);
        whole_hex := md5_hex(whole);

        assert(whole_hex == reference);
        free(reference);
        free(whole_hex);

        for cut: 0..length {
            state = md5_begin();
            md5_update(*state, string.{ cut, input.data });
            md5_update(*state, string.{ length - cut, input.data + cut });
            assert(md5_digests_equal(md5_finish(*state), whole));
        }

        state = md5_begin();
        for 0..length - 1 md5_update(*state, string.{ 1, input.data + it });

        assert(md5_digests_equal(md5_finish(*state), whole));
    }

    // A finished state starts over when it is begun again; an empty update changes nothing.
    state = md5_begin();
    md5_update(*state, "");
    md5_update(*state, "abc");
    md5_update(*state, "");
    abc := md5_finish(*state);
    abc_hex := md5_hex(abc);

    defer free(abc_hex);

    assert(abc_hex == "900150983cd24fb0d6963f7d28e17f72");
    print("ok\n");
}

//= stdout
//| ok
