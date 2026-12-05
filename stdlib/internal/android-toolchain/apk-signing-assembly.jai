#scope_file
#import "Android/Toolchain";
#import "Basic";
#scope_export

#scope_export
// Encodes the signed-data section of a v2 signer: one SHA-256 digest, one certificate, no attributes.
//
// Layout, all little-endian: [4: digests size] [4: digest record size] [4: algorithm id] [4: digest length]
// [32: digest] [4: certificates size] [4: certificate length] [certificate] [4: attributes size, zero]. The
// result is 60 bytes plus the certificate. The caller frees it.
apk_encode_signed_data :: (digest: string, certificate: string) -> string {
    assert(digest.count == 32, "APK v2 requires a SHA256 digest");
    assert(certificate.count > 0 && certificate.count <= 0xffffffff - 60, "APK certificate length exceeds framing limits");
    out := alloc_string(60 + certificate.count);

    put_le32(out.data, 44);
    put_le32(out.data + 4, 40);
    put_le32(out.data + 8, cast(u32) Sig_Algorithm.ECDSA_SHA256);
    put_le32(out.data + 12, 32);
    memcpy(out.data + 16, digest.data, 32);
    put_le32(out.data + 48, cast(u32) (4 + certificate.count));
    put_le32(out.data + 52, cast(u32) certificate.count);
    memcpy(out.data + 56, certificate.data, certificate.count);
    put_le32(out.data + 56 + certificate.count, 0);

    return out;
}

// Builds the whole APK signing block for one signer.
//
// Layout, all little-endian: [8: size of everything after this field] [8: size of the pair] [4: pair id, v2]
// [4: signer sequence size] [4: signer size] [signed data, length-prefixed] [signature sequence: size, one
// signature of size, algorithm id, length, bytes] [4: public key length] [public key] [8: block size again]
// [16: magic]. The caller frees the result.
apk_build_signing_block :: (digest: string, certificate: string, signature: string, spki: string) -> string {
    assert(signature.count > 0 && signature.count <= 0xffffffff - 16, "APK signature length exceeds framing limits");
    assert(spki.count > 0 && spki.count <= 0xffffffff, "APK public key length exceeds framing limits");
    signed_data := apk_encode_signed_data(digest, certificate);

    defer free(signed_data);
    signer_size := 24 + signed_data.count + signature.count + spki.count;

    assert(signer_size <= 0xffffffff - 4, "APK signer length exceeds framing limits");
    block_size := 76 + signed_data.count + signature.count + spki.count;
    out := alloc_string(block_size);

    put_le64(out.data, cast(u64) (block_size - 8));
    put_le64(out.data + 8, cast(u64) (12 + signer_size));
    put_le32(out.data + 16, BLOCK_ID_V2);
    put_le32(out.data + 20, cast(u32) (4 + signer_size));
    put_le32(out.data + 24, cast(u32) signer_size);
    put_le32(out.data + 28, cast(u32) signed_data.count);
    memcpy(out.data + 32, signed_data.data, signed_data.count);
    at := out.data + 32 + signed_data.count;

    put_le32(at, cast(u32) (12 + signature.count));
    put_le32(at + 4, cast(u32) (8 + signature.count));
    put_le32(at + 8, cast(u32) Sig_Algorithm.ECDSA_SHA256);
    put_le32(at + 12, cast(u32) signature.count);
    memcpy(at + 16, signature.data, signature.count);
    put_le32(at + 16 + signature.count, cast(u32) spki.count);
    memcpy(at + 20 + signature.count, spki.data, spki.count);
    put_le64(out.data + block_size - 24, cast(u64) (block_size - 8));
    memcpy(out.data + block_size - 16, ANDROID_APK_SIGNING_BLOCK_MAGIC.data, 16);

    return out;
}

// Joins the content, the signing block, the central directory and the end record into a signed APK, and points
// the end record at the central directory's new position. `apk` must be a fully loaded, unsigned APK. The caller
// frees the result.
apk_splice_block :: (apk: Android_Apk, block: string) -> string {
    assert(apk.entire_apk_is_loaded && !apk.is_signed, "APK assembly requires a fully loaded unsigned APK");
    assert(apk.content.count >= 0 && block.count >= 32, "APK assembly requires content and a complete signing block");
    assert(apk.content.count + block.count <= 0xffffffff, "Signed central directory offset exceeds ZIP32");
    assert(apk.central_directory.count >= 0 && apk.central_directory.count <= 0xffffffff, "Central directory exceeds ZIP32");
    assert(apk.end_of_central_directory.count >= 22 && apk.end_of_central_directory.count <= 65557, "APK end record exceeds ZIP comment limits");
    total_size := apk.content.count + block.count + apk.central_directory.count + apk.end_of_central_directory.count;
    out := alloc_string(total_size);
    write_at: s64;

    for part: string.[apk.content, block, apk.central_directory, apk.end_of_central_directory] {
        if part.count > 0 memcpy(out.data + write_at, part.data, part.count);
        write_at += part.count;
    }

    end_record := string.{ apk.end_of_central_directory.count, out.data + total_size - apk.end_of_central_directory.count };

    zip_eocd_set_start_of_central_directory_offset(end_record, cast(u32) (apk.content.count + block.count));

    return out;
}
