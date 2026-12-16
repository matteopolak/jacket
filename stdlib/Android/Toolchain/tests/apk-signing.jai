// test: skip_on(.WASM, reason = "needs the Process module, which has no wasm target")
// The v2 signing block follows the layout of the APK Signature Scheme v2 document: a size, id-value pairs, the size
// again and the 16-byte magic. A block that the writer side builds must read back to the same digest, certificate,
// signature and public key, and a block with a changed size must be refused.
#import "Basic";
T :: #import "internal/android-toolchain";

main :: () {
    digest := "0123456789abcdef0123456789abcdef";
    certificate := "certificate-bytes";
    signature := "signature-bytes";
    key := "public-key-bytes";

    block := T.assemble_signing_block(digest, certificate, signature, key);

    defer free(block);

    print("block size %\n", block.count);
    assert(block.count == 76 + 60 + certificate.count + signature.count + key.count);
    assert(string.{ 16, block.data + block.count - 16 } == T.SIGNING_BLOCK_TRAILER_MAGIC);

    ok, signers := T.parse_signing_block(block);

    assert(ok && signers.count == 1);
    defer T.release_signer_list(*signers);

    signer := signers[0];

    print("signer: % digest, % certificate, algorithm %\n", signer.digests.count, signer.certificates.count, signer.signatures[0].algorithm_id);
    assert(signer.digests[0].data == digest);
    assert(signer.certificates.count == 1 && signer.certificates[0].data == certificate);
    assert(signer.signatures[0].data == signature && signer.signatures[0].algorithm_id == .ECDSA_SHA256);
    assert(signer.subject_public_key_info == key);

    // The signed data is what the signature covers: the framing of one digest and one certificate.
    signed := T.encode_signed_data_section(digest, certificate);

    defer free(signed);
    assert(signer.signed_data == signed);

    // A block whose leading size is wrong is not a block.
    damaged := copy_string(block);

    defer free(damaged);
    damaged.data[0] += 1;
    bad_ok, _ := T.parse_signing_block(damaged);

    assert(!bad_ok);
    print("ok\n");
}

//= stdout
//| block size 184
//| signer: 1 digest, 1 certificate, algorithm ECDSA_SHA256
//| ok
