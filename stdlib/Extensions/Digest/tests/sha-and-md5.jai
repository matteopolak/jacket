// MD5, SHA-1 and SHA-2 against the published vectors (RFC 1321, FIPS 180-4 examples), and against reference digests of a
// patterned input at every length around a block boundary, fed whole and in uneven pieces.
#import "Basic";
#import "Extensions/Digest";

failures := 0;

expect :: (condition: bool, what: string, loc := #caller_location) {
    if condition return;

    print("FAIL (line %): %\n", loc.line_number, what);
    failures += 1;
}

expect_hex :: (actual: string, expected: string, what: string, loc := #caller_location) {
    if actual == expected return;

    print("FAIL (line %): % gave % and not %\n", loc.line_number, what, actual, expected);
    failures += 1;
}

pattern :: (count: int) -> [] u8 {
    bytes := NewArray(count, u8);

    for 0..count - 1 bytes[it] = cast,trunc(u8) (it * 7 + 3);

    return bytes;
}

// The digest of `data` for every algorithm, whole and as pieces of `piece` bytes.
check_all :: (data: [] u8, expected: [7] string, piece: int, label: string) {
    expect_hex(to_hex(digest(.MD5, data)), expected[0], tprint("MD5 of %", label));
    expect_hex(to_hex(digest(.SHA1, data)), expected[1], tprint("SHA-1 of %", label));
    expect_hex(to_hex(digest(.SHA224, data)), expected[2], tprint("SHA-224 of %", label));
    expect_hex(to_hex(digest(.SHA256, data)), expected[3], tprint("SHA-256 of %", label));
    expect_hex(to_hex(digest(.SHA384, data)), expected[4], tprint("SHA-384 of %", label));
    expect_hex(to_hex(digest(.SHA512, data)), expected[5], tprint("SHA-512 of %", label));
    expect_hex(to_hex(digest(.SHA512_256, data)), expected[6], tprint("SHA-512/256 of %", label));

    // The same input in pieces.
    md5 := begin(.MD5);
    sha1 := begin(.SHA1);
    sha256 := begin(.SHA256);
    sha512 := begin(.SHA512);
    at := 0;

    while at < data.count {
        take := min(piece, data.count - at);
        part := ([] u8).{ take, data.data + at };

        update(*md5, part);
        update(*sha1, part);
        update(*sha256, part);
        update(*sha512, part);
        at += take;
    }

    expect_hex(to_hex(finish(*md5)), expected[0], tprint("MD5 in pieces of % of %", piece, label));
    expect_hex(to_hex(finish(*sha1)), expected[1], tprint("SHA-1 in pieces of % of %", piece, label));
    expect_hex(to_hex(finish(*sha256)), expected[3], tprint("SHA-256 in pieces of % of %", piece, label));
    expect_hex(to_hex(finish(*sha512)), expected[5], tprint("SHA-512 in pieces of % of %", piece, label));
}

main :: () {
    // RFC 1321, appendix A.5.
    expect_hex(to_hex(digest(.MD5, "")), "d41d8cd98f00b204e9800998ecf8427e", "MD5 of empty");
    expect_hex(to_hex(digest(.MD5, "a")), "0cc175b9c0f1b6a831c399e269772661", "MD5 of a");
    expect_hex(to_hex(digest(.MD5, "abc")), "900150983cd24fb0d6963f7d28e17f72", "MD5 of abc");
    expect_hex(to_hex(digest(.MD5, "message digest")), "f96b697d7cb7938d525a2f31aaf161d0", "MD5 of message digest");
    expect_hex(to_hex(digest(.MD5, "abcdefghijklmnopqrstuvwxyz")), "c3fcd3d76192e4007dfb496cca67e13b", "MD5 of the alphabet");
    expect_hex(to_hex(digest(.MD5, "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789")), "d174ab98d277d9f5a5611c2c9f419d9f", "MD5 of letters and digits");
    expect_hex(to_hex(digest(.MD5, "12345678901234567890123456789012345678901234567890123456789012345678901234567890")), "57edf4a22be3c955ac49da2e2107b67a", "MD5 of eight tens");

    // FIPS 180-4 examples: "abc", the 448-bit message and the 896-bit message.
    two_blocks := "abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq";
    long_message := "abcdefghbcdefghicdefghijdefghijkefghijklfghijklmghijklmnhijklmnoijklmnopjklmnopqklmnopqrlmnopqrsmnopqrstnopqrstu";

    expect_hex(to_hex(digest(.SHA1, "abc")), "a9993e364706816aba3e25717850c26c9cd0d89d", "SHA-1 of abc");
    expect_hex(to_hex(digest(.SHA1, two_blocks)), "84983e441c3bd26ebaae4aa1f95129e5e54670f1", "SHA-1 of 448 bits");
    expect_hex(to_hex(digest(.SHA224, "abc")), "23097d223405d8228642a477bda255b32aadbce4bda0b3f7e36c9da7", "SHA-224 of abc");
    expect_hex(to_hex(digest(.SHA224, two_blocks)), "75388b16512776cc5dba5da1fd890150b0c6455cb4f58b1952522525", "SHA-224 of 448 bits");
    expect_hex(to_hex(digest(.SHA256, "abc")), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad", "SHA-256 of abc");
    expect_hex(to_hex(digest(.SHA256, two_blocks)), "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1", "SHA-256 of 448 bits");
    expect_hex(to_hex(digest(.SHA384, "abc")), "cb00753f45a35e8bb5a03d699ac65007272c32ab0eded1631a8b605a43ff5bed8086072ba1e7cc2358baeca134c825a7", "SHA-384 of abc");
    expect_hex(to_hex(digest(.SHA384, long_message)), "09330c33f71147e83d192fc782cd1b4753111b173b3b05d22fa08086e3b0f712fcc7c71a557e2db966c3e9fa91746039", "SHA-384 of 896 bits");
    expect_hex(to_hex(digest(.SHA512, "abc")), "ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f", "SHA-512 of abc");
    expect_hex(to_hex(digest(.SHA512, long_message)), "8e959b75dae313da8cf4f72814fc143f8f7779c6eb9f7fa17299aeadb6889018501d289e4900f7e4331b99dec4b5433ac7d329eeb6dd26545e96e55b874be909", "SHA-512 of 896 bits");
    expect_hex(to_hex(digest(.SHA512_256, "abc")), "53048e2681941ef99b2e29b76b4c7dabe4c2d0c634fc6d46e0e2f13107e7af23", "SHA-512/256 of abc");

    // One million "a", in pieces that do not line up with any block.
    million := NewArray(1000000, u8);

    defer array_free(million);
    memset(million.data, #char "a", million.count);

    h1 := begin(.SHA1);
    h256 := begin(.SHA256);
    h512 := begin(.SHA512);
    at := 0;

    while at < million.count {
        take := min(142857, million.count - at);

        update(*h1, ([] u8).{ take, million.data + at });
        update(*h256, ([] u8).{ take, million.data + at });
        update(*h512, ([] u8).{ take, million.data + at });
        at += take;
    }

    expect_hex(to_hex(finish(*h1)), "34aa973cd4c4daa4f61eeb2bdbad27316534016f", "SHA-1 of a million a");
    expect_hex(to_hex(finish(*h256)), "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0", "SHA-256 of a million a");
    expect_hex(to_hex(finish(*h512)), "e718483d0ce769644e2e42c7bc15b4638e1f98b13b2044285632a803afa973ebde0ff244877ea60a4cb0432ce577c31beb009c5c2c49aa2e4eadb217ad8cc09b", "SHA-512 of a million a");

    // A patterned input at every length that sits near a block boundary.
    {
        data := pattern(0);
        defer array_free(data);
        check_all(data, .["d41d8cd98f00b204e9800998ecf8427e", "da39a3ee5e6b4b0d3255bfef95601890afd80709", "d14a028c2a3a2bc9476102bb288234c415a2b01f828ea62ac5b3e42f", "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855", "38b060a751ac96384cd9327eb1b1e36a21fdb71114be07434c0cc7bf63f6e1da274edebfe76f65fbd51ad2f14898b95b", "cf83e1357eefb8bdf1542850d66d8007d620e4050b5715dc83f4a921d36ce9ce47d0d13c5d85f2b0ff8318d2877eec2f63b931bd47417a81a538327af927da3e", "c672b8d1ef56ed28ab87c3622c5114069bdd3ad7b8f9737498d0c01ecef0967a"], 7, "0 patterned bytes");
        check_all(data, .["d41d8cd98f00b204e9800998ecf8427e", "da39a3ee5e6b4b0d3255bfef95601890afd80709", "d14a028c2a3a2bc9476102bb288234c415a2b01f828ea62ac5b3e42f", "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855", "38b060a751ac96384cd9327eb1b1e36a21fdb71114be07434c0cc7bf63f6e1da274edebfe76f65fbd51ad2f14898b95b", "cf83e1357eefb8bdf1542850d66d8007d620e4050b5715dc83f4a921d36ce9ce47d0d13c5d85f2b0ff8318d2877eec2f63b931bd47417a81a538327af927da3e", "c672b8d1ef56ed28ab87c3622c5114069bdd3ad7b8f9737498d0c01ecef0967a"], 64, "0 patterned bytes");
    }

    {
        data := pattern(1);
        defer array_free(data);
        check_all(data, .["8666683506aacd900bbd5a74ac4edf68", "9842926af7ca0a8cca12604f945414f07b01e13d", "15ebd4b8fdfc6905ea002a3efcc8faa71954739ee62bbbf16836eb5c", "084fed08b978af4d7d196a7446a86b58009e636b611db16211b65a9aadff29c5", "8a6c69af6fb6247635f837958446fb8f10e39bd5fbc244f7e635176339a3be614f6394247f01dbe1126c178c7bd48cb5", "e45bf5817ddf94aa2f7a407071f0eedc6beb98f768b4cd33d1176d44d1563a45a5d7212290eb7670c6786b13591aedac86478993895e8b24e612014abaa6ba04", "05b577a248fe933b7c4cdaf4a50e9d61eb8cba9f86c4ad546ac25a0341128ed6"], 7, "1 patterned bytes");
        check_all(data, .["8666683506aacd900bbd5a74ac4edf68", "9842926af7ca0a8cca12604f945414f07b01e13d", "15ebd4b8fdfc6905ea002a3efcc8faa71954739ee62bbbf16836eb5c", "084fed08b978af4d7d196a7446a86b58009e636b611db16211b65a9aadff29c5", "8a6c69af6fb6247635f837958446fb8f10e39bd5fbc244f7e635176339a3be614f6394247f01dbe1126c178c7bd48cb5", "e45bf5817ddf94aa2f7a407071f0eedc6beb98f768b4cd33d1176d44d1563a45a5d7212290eb7670c6786b13591aedac86478993895e8b24e612014abaa6ba04", "05b577a248fe933b7c4cdaf4a50e9d61eb8cba9f86c4ad546ac25a0341128ed6"], 64, "1 patterned bytes");
    }

    {
        data := pattern(3);
        defer array_free(data);
        check_all(data, .["c9aee4810523ef8658121b8d492c6b41", "4201de9f98cb0a9b8cf52398be7802b55d45266a", "956a7e9eeefc4f6175e8cd337cd28a80f6a0a988b3fe0ed647b4a953", "6ab0dba1f4f1dfbb37b4f9eeb092c09fca4900ad32bdcd147d8dde35d6c87c35", "de5060203c58b419f136c17666d339a05705575827e3600f0475f6fb3089870aede26c5a0903dea5938bcded4ee9e619", "8853167ab14c043919981a6409307ef68b5b726f4b80dcab259daa24b7cabcb8b4bbfd3e2e36ed98465059661f672e6529cdcc673e7eabfa78dd3186745b112a", "3ebca6ae309ae6ee4154c7500c1773319fad8db1beeabcfb0f33b9544db51069"], 7, "3 patterned bytes");
        check_all(data, .["c9aee4810523ef8658121b8d492c6b41", "4201de9f98cb0a9b8cf52398be7802b55d45266a", "956a7e9eeefc4f6175e8cd337cd28a80f6a0a988b3fe0ed647b4a953", "6ab0dba1f4f1dfbb37b4f9eeb092c09fca4900ad32bdcd147d8dde35d6c87c35", "de5060203c58b419f136c17666d339a05705575827e3600f0475f6fb3089870aede26c5a0903dea5938bcded4ee9e619", "8853167ab14c043919981a6409307ef68b5b726f4b80dcab259daa24b7cabcb8b4bbfd3e2e36ed98465059661f672e6529cdcc673e7eabfa78dd3186745b112a", "3ebca6ae309ae6ee4154c7500c1773319fad8db1beeabcfb0f33b9544db51069"], 64, "3 patterned bytes");
    }

    {
        data := pattern(55);
        defer array_free(data);
        check_all(data, .["52c0e574e1198de5fe3f8f11440dcb1b", "ddf57317ef34bfee3b6df83d359098930eb278bc", "703a7d6e61c83903b5db54ddf6dda2268211b47c90bbdac2ed306d8a", "e7313d333c272e639f790978283f9eb392e843d0f29b7016828bb1daa4aac70b", "fc2728f452750d08b5dbad1aea53202e7fc19c06894d13e36c433b0444a899277c49f16e0577c03db0f0605578836ef6", "14fd424b1fcadee624da946ab03f7e1def7c0d6e00f689594319881a26ff30b875ba4c622ac13100c8cc784c9c2eb23159aecbb4a02e3999062f551193e2b256", "8c12c6a555202a2f24eae9d29d5901bf14d8355b08fdd880b962813c30e2e50e"], 7, "55 patterned bytes");
        check_all(data, .["52c0e574e1198de5fe3f8f11440dcb1b", "ddf57317ef34bfee3b6df83d359098930eb278bc", "703a7d6e61c83903b5db54ddf6dda2268211b47c90bbdac2ed306d8a", "e7313d333c272e639f790978283f9eb392e843d0f29b7016828bb1daa4aac70b", "fc2728f452750d08b5dbad1aea53202e7fc19c06894d13e36c433b0444a899277c49f16e0577c03db0f0605578836ef6", "14fd424b1fcadee624da946ab03f7e1def7c0d6e00f689594319881a26ff30b875ba4c622ac13100c8cc784c9c2eb23159aecbb4a02e3999062f551193e2b256", "8c12c6a555202a2f24eae9d29d5901bf14d8355b08fdd880b962813c30e2e50e"], 64, "55 patterned bytes");
    }

    {
        data := pattern(56);
        defer array_free(data);
        check_all(data, .["46c9907fc908ee68b1e7b8e71286a518", "a0d492bb0fc889d0eca3bc137066ab6f4f74f369", "850fef35478d7a94a417713dbded4a39c18be2b40e6f20f47066d306", "4324d65f3c103567f5589c710bc08f8523f929a9272e3af36fc968e52abc6c27", "6c969a865f38d2eaac60b7963a84c97ba27bcb76e589cbe1e2e89ead6aee4ad0337a4268f054be49c604ddd99692036d", "480fa85be41ef55a41208ca28ffc8743c91cf7d24758defe6f95bfb16de614fc86b701034896b047dd571de4318853d80e0809df162f1752cb26da6ddb94a0dd", "d8d15e81e95d2c68bde6c76da58ff17930bcc53926ab3fae45d28c420e4f06cd"], 7, "56 patterned bytes");
        check_all(data, .["46c9907fc908ee68b1e7b8e71286a518", "a0d492bb0fc889d0eca3bc137066ab6f4f74f369", "850fef35478d7a94a417713dbded4a39c18be2b40e6f20f47066d306", "4324d65f3c103567f5589c710bc08f8523f929a9272e3af36fc968e52abc6c27", "6c969a865f38d2eaac60b7963a84c97ba27bcb76e589cbe1e2e89ead6aee4ad0337a4268f054be49c604ddd99692036d", "480fa85be41ef55a41208ca28ffc8743c91cf7d24758defe6f95bfb16de614fc86b701034896b047dd571de4318853d80e0809df162f1752cb26da6ddb94a0dd", "d8d15e81e95d2c68bde6c76da58ff17930bcc53926ab3fae45d28c420e4f06cd"], 64, "56 patterned bytes");
    }

    {
        data := pattern(57);
        defer array_free(data);
        check_all(data, .["1c805dd236c35cab25fcb1bc73802c51", "11a02dcf95859677a62e75024067c22b165d890f", "ae49290062aebfd8f0ae3b0253adaba12e2017364f9a005662e6135b", "35df609437dcfea3279283ab79fd554e2bf78f8f7ae2de532d8ee300b09e8f73", "a6c1a73ce16f33c777d99dd4a66304bc5de531caab5aa4f80b46eaf18b08b45875aa2b385bc511d5a5f1985cad2e5dee", "0582c85feba6881e7c3c371a82a645547a1a9bdb3fd0709d6a42e271697333b23d1692ff0076071fef520f46d04ca74c2b088b58a60ade3ba0c18380d230789c", "81fdca7b4ed1f401486482f78b7217040ccd2dbc202dba8e96165bbcd71184ec"], 7, "57 patterned bytes");
        check_all(data, .["1c805dd236c35cab25fcb1bc73802c51", "11a02dcf95859677a62e75024067c22b165d890f", "ae49290062aebfd8f0ae3b0253adaba12e2017364f9a005662e6135b", "35df609437dcfea3279283ab79fd554e2bf78f8f7ae2de532d8ee300b09e8f73", "a6c1a73ce16f33c777d99dd4a66304bc5de531caab5aa4f80b46eaf18b08b45875aa2b385bc511d5a5f1985cad2e5dee", "0582c85feba6881e7c3c371a82a645547a1a9bdb3fd0709d6a42e271697333b23d1692ff0076071fef520f46d04ca74c2b088b58a60ade3ba0c18380d230789c", "81fdca7b4ed1f401486482f78b7217040ccd2dbc202dba8e96165bbcd71184ec"], 64, "57 patterned bytes");
    }

    {
        data := pattern(63);
        defer array_free(data);
        check_all(data, .["a62f6d59e837867693f042f5b8f5a236", "c55856749bef509bdfe6bfebfc7bf4e793e82132", "246a939bfdd1eedb1ad51b53a250d197b5752aab09580b7f1df50df7", "81c80242132f230c3bd41b3e63bbcff16107339549214a99614ff26664625055", "be67a9a1162c1d97f183980dc811f4f4f835b8b850eb32ecbf87397b26369bc6646a8f2234940dcff142b627c8e21ebb", "ecd42a703a4e93e163d60d55e3785b1a763838b0351bc2e6f7c94b4bfb24f9aa15da5d744ebcebe11f0fc4315d45ba3a047b6e60e07448357f2795bf34b73502", "12bbbb739014d2158f881b0d98fe55399980e2f520dcd46fddbb934d6c4b134c"], 7, "63 patterned bytes");
        check_all(data, .["a62f6d59e837867693f042f5b8f5a236", "c55856749bef509bdfe6bfebfc7bf4e793e82132", "246a939bfdd1eedb1ad51b53a250d197b5752aab09580b7f1df50df7", "81c80242132f230c3bd41b3e63bbcff16107339549214a99614ff26664625055", "be67a9a1162c1d97f183980dc811f4f4f835b8b850eb32ecbf87397b26369bc6646a8f2234940dcff142b627c8e21ebb", "ecd42a703a4e93e163d60d55e3785b1a763838b0351bc2e6f7c94b4bfb24f9aa15da5d744ebcebe11f0fc4315d45ba3a047b6e60e07448357f2795bf34b73502", "12bbbb739014d2158f881b0d98fe55399980e2f520dcd46fddbb934d6c4b134c"], 64, "63 patterned bytes");
    }

    {
        data := pattern(64);
        defer array_free(data);
        check_all(data, .["7160b8fb5e9e4023d549c3971fbaeead", "bede92be29c3874e1b54ddc77988d606fc857a8e", "e480c1c21ffd3f109fc0cde0daf967c748932b64f8e259d98db17420", "39e3d7b6b5d075d37d053ad89b24b41bef4f3c29760c84447cab3f3be1882241", "99d26430f561864c2f7d90b68650b960c86c85d6bf7f54ceeee404bdd59663a7f05588b5c750b862a2a24f6a9ad4c050", "8f3cc30b3fb5bf963688a46488249248ac2c67f0f85a145233c6c1e3c16dcd1df634c07d1d31da02576f65b9cf64e1c3fdb318b689b8a14e2e9552bcf30fb133", "f6fd50d9eff545c7d1810c1a6d31428de85a3584d974a3830775fd65fe2cb929"], 7, "64 patterned bytes");
        check_all(data, .["7160b8fb5e9e4023d549c3971fbaeead", "bede92be29c3874e1b54ddc77988d606fc857a8e", "e480c1c21ffd3f109fc0cde0daf967c748932b64f8e259d98db17420", "39e3d7b6b5d075d37d053ad89b24b41bef4f3c29760c84447cab3f3be1882241", "99d26430f561864c2f7d90b68650b960c86c85d6bf7f54ceeee404bdd59663a7f05588b5c750b862a2a24f6a9ad4c050", "8f3cc30b3fb5bf963688a46488249248ac2c67f0f85a145233c6c1e3c16dcd1df634c07d1d31da02576f65b9cf64e1c3fdb318b689b8a14e2e9552bcf30fb133", "f6fd50d9eff545c7d1810c1a6d31428de85a3584d974a3830775fd65fe2cb929"], 64, "64 patterned bytes");
    }

    {
        data := pattern(65);
        defer array_free(data);
        check_all(data, .["70bd662e7aefbda85a0f7244167b7897", "b05a80522b053d6dc7e0a517d0e70212c7dad11f", "574507bf89b5d3a0b5dcf4a684a645f27f058f3b11fde279d5b0e462", "aacca6ff74fdbb296d165a45cecfa04e5127bc008770fbbdd48006f2d2fae95e", "cada16d798ec25243470f7827eb89a2402d52680b092dffc0f59f5a919e5058aebf7ad79dba85c61b179d23534d7c855", "22050d1b2c5bd016c4b04c3e84f513ffbbbc057f83dc9ab196fee6684e5ee19d98b84c6538b3c5e1fc67dbc484e9d0a198254e41d0fa0cf5106991e106632419", "c2e05c6b3e0958dae20472c75f51ee9a85db8cb6793e40446dcda28f27090252"], 7, "65 patterned bytes");
        check_all(data, .["70bd662e7aefbda85a0f7244167b7897", "b05a80522b053d6dc7e0a517d0e70212c7dad11f", "574507bf89b5d3a0b5dcf4a684a645f27f058f3b11fde279d5b0e462", "aacca6ff74fdbb296d165a45cecfa04e5127bc008770fbbdd48006f2d2fae95e", "cada16d798ec25243470f7827eb89a2402d52680b092dffc0f59f5a919e5058aebf7ad79dba85c61b179d23534d7c855", "22050d1b2c5bd016c4b04c3e84f513ffbbbc057f83dc9ab196fee6684e5ee19d98b84c6538b3c5e1fc67dbc484e9d0a198254e41d0fa0cf5106991e106632419", "c2e05c6b3e0958dae20472c75f51ee9a85db8cb6793e40446dcda28f27090252"], 64, "65 patterned bytes");
    }

    {
        data := pattern(111);
        defer array_free(data);
        check_all(data, .["13f00cb15f0c3fe588d1c17cde14b38f", "4a01b1272627e5be00f57bc3c3029c23a452e629", "5d5ba2469a7db3e3d5b622bdefbb8fef5582222b0f3dd41db4b62075", "67d9492e628fd376e0b2efec8ca2b99b123e202cf620deb270728df979b2f73e", "341388a9dc2275074e90cf394323761919761c805fd9e370977c9966a0e8c81a52135f02577670b0071638a4a26dbc31", "68cffa6d0d76f309c9ce0d35280939f8e25990c43b7b086ccdf709be35b07d4ddba599541ff2b1c19d34ea49aeafb9659adb7ac3c0b078bb30a22d57fc6687ef", "32889a63b00e93a91df09b4292875c8e9ea2d30e482b2f5ab713396275e9378b"], 7, "111 patterned bytes");
        check_all(data, .["13f00cb15f0c3fe588d1c17cde14b38f", "4a01b1272627e5be00f57bc3c3029c23a452e629", "5d5ba2469a7db3e3d5b622bdefbb8fef5582222b0f3dd41db4b62075", "67d9492e628fd376e0b2efec8ca2b99b123e202cf620deb270728df979b2f73e", "341388a9dc2275074e90cf394323761919761c805fd9e370977c9966a0e8c81a52135f02577670b0071638a4a26dbc31", "68cffa6d0d76f309c9ce0d35280939f8e25990c43b7b086ccdf709be35b07d4ddba599541ff2b1c19d34ea49aeafb9659adb7ac3c0b078bb30a22d57fc6687ef", "32889a63b00e93a91df09b4292875c8e9ea2d30e482b2f5ab713396275e9378b"], 64, "111 patterned bytes");
    }

    {
        data := pattern(112);
        defer array_free(data);
        check_all(data, .["5fe6a9f76b541ec645559589da9a088a", "54c08c2a0ed21de25e3d8606c3929454eb1d3f8b", "df564afcb13bf4a0b08d0d3132418ad63f523107e6003f3506167a5b", "96b928cff8528dbb99602c709a65b846cb6467acb8b722f0d758e4dc27bfc508", "619cc5d06138526d70659eccf602d197e63e1050e22039a7feb40a30a5b2b08fb03729e291df12f8c576e6f1cd8af22a", "d0865c524d1dddf7c23b799c413f5adcd7caefd3f66a9b49750ec81066012c25a8bcf94ddea6dc525691673097ca40e0101e897fc97218cfdb0704084e2bef4b", "468a00c6f938065156bfddf56b22592f569052587264673bc893e92cd1953953"], 7, "112 patterned bytes");
        check_all(data, .["5fe6a9f76b541ec645559589da9a088a", "54c08c2a0ed21de25e3d8606c3929454eb1d3f8b", "df564afcb13bf4a0b08d0d3132418ad63f523107e6003f3506167a5b", "96b928cff8528dbb99602c709a65b846cb6467acb8b722f0d758e4dc27bfc508", "619cc5d06138526d70659eccf602d197e63e1050e22039a7feb40a30a5b2b08fb03729e291df12f8c576e6f1cd8af22a", "d0865c524d1dddf7c23b799c413f5adcd7caefd3f66a9b49750ec81066012c25a8bcf94ddea6dc525691673097ca40e0101e897fc97218cfdb0704084e2bef4b", "468a00c6f938065156bfddf56b22592f569052587264673bc893e92cd1953953"], 64, "112 patterned bytes");
    }

    {
        data := pattern(113);
        defer array_free(data);
        check_all(data, .["d4be13fd3019b6e959e11ff06e5671ae", "9f359093c0426170a6d53fdfb89679b592d8ebac", "23bf208c3a3cdf39ab9ebc0fe097d8b4d89c616dd4f3699094e1a388", "cded73eed7df41eecd1ead825a38ca8763a9e910d5181c8ad8f201cc8ff2cbe4", "484a92d02b61b620ccae687fce4cd073eb995294a777d5deb5356bc8c1e2ce984f63f16420058ac5da666fda410a4feb", "606314353bd419f9f7720e8297f2af8a9ed5f0bb0bed29b716bf18e34577623ae7effa46f496bd4282134e7e895284a4760a910d2ad8ec11e9dd75863058cd9c", "0a4f8ecb061610ba8fa2bf8ad1e8928dd76c18d1bfde92d2a9ce469e4d5cc973"], 7, "113 patterned bytes");
        check_all(data, .["d4be13fd3019b6e959e11ff06e5671ae", "9f359093c0426170a6d53fdfb89679b592d8ebac", "23bf208c3a3cdf39ab9ebc0fe097d8b4d89c616dd4f3699094e1a388", "cded73eed7df41eecd1ead825a38ca8763a9e910d5181c8ad8f201cc8ff2cbe4", "484a92d02b61b620ccae687fce4cd073eb995294a777d5deb5356bc8c1e2ce984f63f16420058ac5da666fda410a4feb", "606314353bd419f9f7720e8297f2af8a9ed5f0bb0bed29b716bf18e34577623ae7effa46f496bd4282134e7e895284a4760a910d2ad8ec11e9dd75863058cd9c", "0a4f8ecb061610ba8fa2bf8ad1e8928dd76c18d1bfde92d2a9ce469e4d5cc973"], 64, "113 patterned bytes");
    }

    {
        data := pattern(119);
        defer array_free(data);
        check_all(data, .["e84905d4214f4d1ca56c2cdcc152b143", "504e27376a6e0f0dba8295b85cb25dc4dfa17d23", "6c9c99e7d1090cb995200ccc9fc757a4383d3a1004cc36bc266c7947", "9ce7368e4daf32341631b492e80359dc9f594b48453cd0dd5bf0b19279cc177e", "9c284d266fc91c33a7f6ecbb0326646b3ed15cc33fd8bf968267c21991ca1a434dd65c64ee22c7dd6f5423950f605560", "236bdd7f38a611b5014b239245c381ae5d20a96f1e5b3178227c00056b7fa8c44ef54880085d82b7e20cd65f2bfda1326696c3f94a6a5bad0cb5ce289aa46167", "486b962b750cd088ebf28aec2d5dbda078108d75af0db128e392bfdceaff68e5"], 7, "119 patterned bytes");
        check_all(data, .["e84905d4214f4d1ca56c2cdcc152b143", "504e27376a6e0f0dba8295b85cb25dc4dfa17d23", "6c9c99e7d1090cb995200ccc9fc757a4383d3a1004cc36bc266c7947", "9ce7368e4daf32341631b492e80359dc9f594b48453cd0dd5bf0b19279cc177e", "9c284d266fc91c33a7f6ecbb0326646b3ed15cc33fd8bf968267c21991ca1a434dd65c64ee22c7dd6f5423950f605560", "236bdd7f38a611b5014b239245c381ae5d20a96f1e5b3178227c00056b7fa8c44ef54880085d82b7e20cd65f2bfda1326696c3f94a6a5bad0cb5ce289aa46167", "486b962b750cd088ebf28aec2d5dbda078108d75af0db128e392bfdceaff68e5"], 64, "119 patterned bytes");
    }

    {
        data := pattern(120);
        defer array_free(data);
        check_all(data, .["e3eb5a6c8669ea01a8c185b8abc8a5dc", "82134b02fb3f702491be9bed581eeab59334acb2", "d733ebb80612c4699bfca3061aab0cd9e138ef73aecf1d0f23e75340", "7836b787757e95e58b3ca5aec90b1b004e8deba1e50e9675af9cabf1a13a04b5", "96faef865acb7c55ae34422444b4380e520de69f373ddb14c7ee2420c3f93cc220fca9952c0a4fe9dbfddf350ac40127", "4bd16fefaa35cc2df9fbb8ff379ec04a4070ffd5d4992574af239fa175534df87cbedceeb96be08e15090a78b83a328a2900c5411683ab47bab914591048548f", "ccc4b49d6184587ae2527159f340eff3f877080613baf22fd234ed28f529a93f"], 7, "120 patterned bytes");
        check_all(data, .["e3eb5a6c8669ea01a8c185b8abc8a5dc", "82134b02fb3f702491be9bed581eeab59334acb2", "d733ebb80612c4699bfca3061aab0cd9e138ef73aecf1d0f23e75340", "7836b787757e95e58b3ca5aec90b1b004e8deba1e50e9675af9cabf1a13a04b5", "96faef865acb7c55ae34422444b4380e520de69f373ddb14c7ee2420c3f93cc220fca9952c0a4fe9dbfddf350ac40127", "4bd16fefaa35cc2df9fbb8ff379ec04a4070ffd5d4992574af239fa175534df87cbedceeb96be08e15090a78b83a328a2900c5411683ab47bab914591048548f", "ccc4b49d6184587ae2527159f340eff3f877080613baf22fd234ed28f529a93f"], 64, "120 patterned bytes");
    }

    {
        data := pattern(127);
        defer array_free(data);
        check_all(data, .["acce2474d6cc8302120d09c818d17ef7", "34d5e582029e9b9b85b2febe31da3db7cdabaaea", "f2d23206c9419be75e54c12e79b49903565a9240f09d0bf15c548ed4", "a8d23e75d936f303d248888d9b165ee543f4cbafcad3c9dd2a79bd84faa11d07", "f8234ab81f5f9641c656680825a9bbb3c2616bcc80b65d5e479a4d96742e1b8742330c9e8256ef5f03caa932487044ca", "e0b6a20f1c0c88970a9340152cd5a1c1ecf3d3b8de55102741879438079473540133b812706e5dbec322c8c9523b6fc8c6d16ee626e87ad5fe3d2916afedc369", "b7c1bcb3d1d523364187e023ee03210674ee05a8fd54d40aad07ecf6bdfe4c8c"], 7, "127 patterned bytes");
        check_all(data, .["acce2474d6cc8302120d09c818d17ef7", "34d5e582029e9b9b85b2febe31da3db7cdabaaea", "f2d23206c9419be75e54c12e79b49903565a9240f09d0bf15c548ed4", "a8d23e75d936f303d248888d9b165ee543f4cbafcad3c9dd2a79bd84faa11d07", "f8234ab81f5f9641c656680825a9bbb3c2616bcc80b65d5e479a4d96742e1b8742330c9e8256ef5f03caa932487044ca", "e0b6a20f1c0c88970a9340152cd5a1c1ecf3d3b8de55102741879438079473540133b812706e5dbec322c8c9523b6fc8c6d16ee626e87ad5fe3d2916afedc369", "b7c1bcb3d1d523364187e023ee03210674ee05a8fd54d40aad07ecf6bdfe4c8c"], 64, "127 patterned bytes");
    }

    {
        data := pattern(128);
        defer array_free(data);
        check_all(data, .["10b2da1a82f16d99a81a7203fe9f02cb", "a09133e6730ffe899efb70204cb5646cd5dc24ee", "6df983e89c8c13cecdfb5f16fc67792ae3c4d062df69124d889a396f", "d2742f1f4ac6bb7ca2b239ee18402ba8b3f9f8e652d2a72973c2b9ba11c08cf6", "e8480e9c4dd90f88104a79cbaccec48edbd798a142b4f241d726dc252f1502350e824c7d18dadd59d7d716919fb8f9bf", "99b16f17aa0b969a5b8f08f367719d516e330ccd2660b6f0688ec031dbc783de50a1cd185a2568dba75070a2403d17d4741d163578515dfd2ff756ddfe4d47b1", "5e14bd0208397b56f5f1b3afb8e48bfcce3c7312684a46bbe9b210503680e547"], 7, "128 patterned bytes");
        check_all(data, .["10b2da1a82f16d99a81a7203fe9f02cb", "a09133e6730ffe899efb70204cb5646cd5dc24ee", "6df983e89c8c13cecdfb5f16fc67792ae3c4d062df69124d889a396f", "d2742f1f4ac6bb7ca2b239ee18402ba8b3f9f8e652d2a72973c2b9ba11c08cf6", "e8480e9c4dd90f88104a79cbaccec48edbd798a142b4f241d726dc252f1502350e824c7d18dadd59d7d716919fb8f9bf", "99b16f17aa0b969a5b8f08f367719d516e330ccd2660b6f0688ec031dbc783de50a1cd185a2568dba75070a2403d17d4741d163578515dfd2ff756ddfe4d47b1", "5e14bd0208397b56f5f1b3afb8e48bfcce3c7312684a46bbe9b210503680e547"], 64, "128 patterned bytes");
    }

    {
        data := pattern(129);
        defer array_free(data);
        check_all(data, .["03fefbbcebe2959cf2270241aafe0250", "808aea332ce367541d37adae7f94e59c5c1a934e", "cdb66bc3b48b8c446ba9e6220d9f9c25e2ed612094901834cde92dc6", "307f8fc2c1622b92762e818d39a185d4d667ad49a4b07ceae1f4afa008a93ec4", "430173387764874661acba1e914e50f6d0fbac534809e859b1da4396fad3d5f24c25c6a2d02486d8fbda3994713d981a", "a1556e29185778aa5991e34b8884c840d589f0fbb4b8ed590e51e9ac4eb03a008125000db2671f8fe7f485b59a77b518670078ecb41a54b4cd02a7f1d2ca4c6d", "6c92b5cdba34ee8137d902ba15d4f6246bb2a07c0fef5a0fa536bc8d8db0390f"], 7, "129 patterned bytes");
        check_all(data, .["03fefbbcebe2959cf2270241aafe0250", "808aea332ce367541d37adae7f94e59c5c1a934e", "cdb66bc3b48b8c446ba9e6220d9f9c25e2ed612094901834cde92dc6", "307f8fc2c1622b92762e818d39a185d4d667ad49a4b07ceae1f4afa008a93ec4", "430173387764874661acba1e914e50f6d0fbac534809e859b1da4396fad3d5f24c25c6a2d02486d8fbda3994713d981a", "a1556e29185778aa5991e34b8884c840d589f0fbb4b8ed590e51e9ac4eb03a008125000db2671f8fe7f485b59a77b518670078ecb41a54b4cd02a7f1d2ca4c6d", "6c92b5cdba34ee8137d902ba15d4f6246bb2a07c0fef5a0fa536bc8d8db0390f"], 64, "129 patterned bytes");
    }

    {
        data := pattern(200);
        defer array_free(data);
        check_all(data, .["4c79b81ac94bad7a875519ce6b964c66", "892b673ca3c696ab13ab8aab3cf3abfbc3aaeb3b", "67e6d447872d6de5f0a53915ac4e88b60f08895e33f8453500d5bd30", "2c7e18c942ef065b526a2d4e5546283749cd3ddfb51d8fc71f42717363685f46", "8deb83535fa35d2f493c6c3695b1057b19232d2f531a0d398d2b958413855aa1594b6bcca0ddcbd24a981330a7ff1cc1", "cca3c0276046ef9f2897bdfc3ec330f77f4959914b1462bd581b232ddb3e9aa98acf5f5a2b21c7f49d2e43721daa61a2b5cee6af6052dfeb766e66ddb0d1719c", "9424636bd8e57afb833ecec1cc5320a040fdb05856a7c240098b1f6d899b3c99"], 7, "200 patterned bytes");
        check_all(data, .["4c79b81ac94bad7a875519ce6b964c66", "892b673ca3c696ab13ab8aab3cf3abfbc3aaeb3b", "67e6d447872d6de5f0a53915ac4e88b60f08895e33f8453500d5bd30", "2c7e18c942ef065b526a2d4e5546283749cd3ddfb51d8fc71f42717363685f46", "8deb83535fa35d2f493c6c3695b1057b19232d2f531a0d398d2b958413855aa1594b6bcca0ddcbd24a981330a7ff1cc1", "cca3c0276046ef9f2897bdfc3ec330f77f4959914b1462bd581b232ddb3e9aa98acf5f5a2b21c7f49d2e43721daa61a2b5cee6af6052dfeb766e66ddb0d1719c", "9424636bd8e57afb833ecec1cc5320a040fdb05856a7c240098b1f6d899b3c99"], 64, "200 patterned bytes");
    }

    {
        data := pattern(255);
        defer array_free(data);
        check_all(data, .["63bada79fee9101a5abc3841d5de0b11", "da81fcfbf37e226a0113af12bb6e9271b828c012", "b5eae00e4acc06cef8e5c55117bca9f6db28d34d06d7c28ea152fd01", "3c8af6e36699077166f180b277f93992e354c66a63a3541ef18d61524eac85e9", "15f3347894a150a64eb82a7044bb5ec8b1d33488716fce4932ba73beb97eabd1ad796bc0a569129ba98120ae1ed7edce", "c2e3bb67012f9eb526202efa59997933f7d3e75e7ded738818bc27d94977f4573afddb1b2793745701e62affa3b7a1c8262c992a321f488a6b1942a4795bab98", "faab43ae0726ce1520bc06f2b50fa5844d546985059b8db7141fe7f22e4a7b86"], 7, "255 patterned bytes");
        check_all(data, .["63bada79fee9101a5abc3841d5de0b11", "da81fcfbf37e226a0113af12bb6e9271b828c012", "b5eae00e4acc06cef8e5c55117bca9f6db28d34d06d7c28ea152fd01", "3c8af6e36699077166f180b277f93992e354c66a63a3541ef18d61524eac85e9", "15f3347894a150a64eb82a7044bb5ec8b1d33488716fce4932ba73beb97eabd1ad796bc0a569129ba98120ae1ed7edce", "c2e3bb67012f9eb526202efa59997933f7d3e75e7ded738818bc27d94977f4573afddb1b2793745701e62affa3b7a1c8262c992a321f488a6b1942a4795bab98", "faab43ae0726ce1520bc06f2b50fa5844d546985059b8db7141fe7f22e4a7b86"], 64, "255 patterned bytes");
    }

    {
        data := pattern(256);
        defer array_free(data);
        check_all(data, .["d436d767fed83db89eacc70ed6cbd839", "6aa0e62cd373dc2eb2bd8d9d9ed6e6ef196cc931", "7cc81aa8af5e214a9fe1f5ba7532b857151ec26b42cef576f49c0482", "d9c76fa34978cb9620dab8c3f46bbe075fddc145eb282b39009141f98d0cfe82", "23f0634552ba15289fa02c8a37e3a391e79e230dca05db03a7696630c5ba3a3352d1624f52832e4d6183c0eb70198e9a", "e49c208e41556e859d1a52d14784a061c2d5ae2c8690a5360e9f9344f60861c1362a9ec05a9f08a4167b3da41bdd122a387413dd06976470e4beff5053f2ac71", "5d6e635d08163e8321c1d7fb565fe1d422f1fd851200f9ad16f90edb1c0b84aa"], 7, "256 patterned bytes");
        check_all(data, .["d436d767fed83db89eacc70ed6cbd839", "6aa0e62cd373dc2eb2bd8d9d9ed6e6ef196cc931", "7cc81aa8af5e214a9fe1f5ba7532b857151ec26b42cef576f49c0482", "d9c76fa34978cb9620dab8c3f46bbe075fddc145eb282b39009141f98d0cfe82", "23f0634552ba15289fa02c8a37e3a391e79e230dca05db03a7696630c5ba3a3352d1624f52832e4d6183c0eb70198e9a", "e49c208e41556e859d1a52d14784a061c2d5ae2c8690a5360e9f9344f60861c1362a9ec05a9f08a4167b3da41bdd122a387413dd06976470e4beff5053f2ac71", "5d6e635d08163e8321c1d7fb565fe1d422f1fd851200f9ad16f90edb1c0b84aa"], 64, "256 patterned bytes");
    }

    {
        data := pattern(1000);
        defer array_free(data);
        check_all(data, .["10046f077f2082ac19676b8079f1cb1a", "4231a8a50a10fa9758db8ec71fdef855b751048a", "23729dacbd480285c5c68439e2fe22ca5611a63cd6c14d2ec5ae2c85", "1e9bc38cbf860b9ec31918b065f9b52476c549a782e0e7990bed8ce3868d2371", "94c38db521ca733b8904c2d14b6e82d33dcfcc26e1318c579dbee1fc2f472019034e792263b9d46e90e700de2f6e7e91", "00e36fccf193e59697a92b5ab24666ce6326d7fa16bf10832d0991ddc591112e9dfa6a636950ed9c4d67344a760654c2ff7785e1d60094d651038735b5dccabd", "14271b3d36ca983ae2da2693d995fe68412c0bd5394ec2f05b763586db6e24fd"], 7, "1000 patterned bytes");
        check_all(data, .["10046f077f2082ac19676b8079f1cb1a", "4231a8a50a10fa9758db8ec71fdef855b751048a", "23729dacbd480285c5c68439e2fe22ca5611a63cd6c14d2ec5ae2c85", "1e9bc38cbf860b9ec31918b065f9b52476c549a782e0e7990bed8ce3868d2371", "94c38db521ca733b8904c2d14b6e82d33dcfcc26e1318c579dbee1fc2f472019034e792263b9d46e90e700de2f6e7e91", "00e36fccf193e59697a92b5ab24666ce6326d7fa16bf10832d0991ddc591112e9dfa6a636950ed9c4d67344a760654c2ff7785e1d60094d651038735b5dccabd", "14271b3d36ca983ae2da2693d995fe68412c0bd5394ec2f05b763586db6e24fd"], 64, "1000 patterned bytes");
    }

    if failures > 0 {
        print("% checks failed\n", failures);
        exit(1);
    }

    print("ok\n");
}

//= stdout
//| ok
