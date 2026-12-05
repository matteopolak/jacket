#scope_file
#import "Android/Toolchain";
#import "Basic";
#scope_export

#scope_export
// Releases the signers [apk_parse_signing_block] returned, and the array that held them.
apk_signers_release :: (signers: *[..] Parsed_Signer) {
    for *signers.* signer_release(it);
    array_free(signers.*);
    signers.* = [..] Parsed_Signer.{};
}

// Logs `message` as an error and fails an assertion.
signing_fail :: (message: string) {
    context.logger(message, context.logger_data, Log_Info.{ common_flags = .ERROR });
    assert(false, message);
}

// Reads the signing block `input` and returns its signers; see [parse_signer_sequence].
//
// The block must have a matching size at both ends, the magic at the end, and exactly one v2 pair. With
// `verify_structure` a v3 pair is refused, a padding pair must be all zeros, and any other pair id logs a
// notice and is skipped.
apk_parse_signing_block :: (input: string, verify_structure := false) -> bool, [..] Parsed_Signer {
    none: [..] Parsed_Signer;
    if input.count < 32 || !input.data return false, none;

    size_field := get_le64(input.data);
    if size_field != cast(u64) (input.count - 8) return false, none;
    if get_le64(input.data + input.count - 24) != size_field return false, none;

    magic := string.{ 16, input.data + input.count - 16 };
    if magic != ANDROID_APK_SIGNING_BLOCK_MAGIC return false, none;

    pairs := string.{ input.count - 32, input.data + 8 };
    v2_payload: string;
    seen_v2 := false;

    while pairs.count > 0 {
        size_ok, size_bytes := frame_take(*pairs, 8);
        if !size_ok return false, none;

        pair_size := get_le64(size_bytes.data);
        if pair_size < 4 || pair_size > cast(u64) pairs.count return false, none;

        pair_ok, pair := frame_take(*pairs, cast(s64) pair_size);
        if !pair_ok return false, none;

        pair_id := get_le32(pair.data);
        if pair_id == BLOCK_ID_V2 {
            if seen_v2 return false, none;
            seen_v2 = true;
            v2_payload = .{ pair.count - 4, pair.data + 4 };
        } else if verify_structure {
            if pair_id == BLOCK_ID_V3 return false, none;

            if pair_id == BLOCK_ID_PADDING {
                filler := string.{ pair.count - 4, pair.data + 4 };
                for byte: filler if byte != 0 return false, none;
            } else {
                context.logger("Unknown APK signing block ID\n", context.logger_data, .{});
            }
        }
    }

    if !seen_v2 return false, none;

    return parse_signer_sequence(v2_payload);
}

// Reads a length-prefixed sequence of length-prefixed signers, at least one.
//
// Returns `false` and no signers when any signer is malformed or uses an algorithm other than ECDSA with SHA-256.
parse_signer_sequence :: (input: string) -> bool, [..] Parsed_Signer {
    none: [..] Parsed_Signer;
    parsed: [..] Parsed_Signer;
    all_read := false;

    defer if !all_read apk_signers_release(*parsed);

    cursor := input;
    sequence_ok, sequence := frame_take_prefixed(*cursor);

    if !sequence_ok || cursor.count != 0 || sequence.count == 0 return false, none;

    while sequence.count > 0 {
        signer_ok, signer_bytes := frame_take_prefixed(*sequence);
        if !signer_ok return false, none;

        valid, signer := parse_one_signer(signer_bytes);
        if !valid return false, none;

        array_add(*parsed, signer);
    }

    all_read = true;

    return true, parsed;
}

// Reads one signer: signed data, then signatures, then the public key. The signed data holds exactly one
// digest, one or more certificates (the first is the signer's, the others its chain) and no attributes.
// There is exactly one signature.
parse_one_signer :: (input: string) -> bool, Parsed_Signer {
    signer: Parsed_Signer;
    complete := false;

    defer if !complete signer_release(*signer);

    cursor := input;
    data_ok, signed_data := frame_take_prefixed(*cursor);

    if !data_ok return false, .{};

    signatures_ok, signatures := frame_take_prefixed(*cursor);
    if !signatures_ok return false, .{};

    key_ok, public_key := frame_take_prefixed(*cursor);
    if !key_ok || public_key.count == 0 || cursor.count != 0 return false, .{};

    inside := signed_data;
    digests_ok, digests := frame_take_prefixed(*inside);

    if !digests_ok return false, .{};

    certificates_ok, certificates := frame_take_prefixed(*inside);
    if !certificates_ok || certificates.count == 0 return false, .{};

    attributes_ok, attributes := frame_take_prefixed(*inside);
    if !attributes_ok || attributes.count != 0 || inside.count != 0 return false, .{};

    digest_entry_ok, digest_entry := frame_take_prefixed(*digests);
    if !digest_entry_ok || digests.count != 0 return false, .{};

    digest_algorithm_ok, digest_algorithm := frame_take(*digest_entry, 4);
    if !digest_algorithm_ok || get_le32(digest_algorithm.data) != cast(u32) Sig_Algorithm.ECDSA_SHA256 return false, .{};

    digest_ok, digest := frame_take_prefixed(*digest_entry);
    if !digest_ok || digest.count != 32 || digest_entry.count != 0 return false, .{};

    signature_entry_ok, signature_entry := frame_take_prefixed(*signatures);
    if !signature_entry_ok || signatures.count != 0 return false, .{};

    signature_algorithm_ok, signature_algorithm := frame_take(*signature_entry, 4);
    if !signature_algorithm_ok || get_le32(signature_algorithm.data) != cast(u32) Sig_Algorithm.ECDSA_SHA256 return false, .{};

    signature_ok, signature := frame_take_prefixed(*signature_entry);
    if !signature_ok || signature.count == 0 || signature_entry.count != 0 return false, .{};

    while certificates.count > 0 {
        certificate_ok, certificate := frame_take_prefixed(*certificates);
        if !certificate_ok || certificate.count == 0 return false, .{};

        array_add(*signer.certificates, .{ certificate });
    }

    array_add(*signer.digests, .{ .ECDSA_SHA256, digest });
    array_add(*signer.signatures, .{ .ECDSA_SHA256, signature });
    signer.signed_data = signed_data;
    signer.subject_public_key_info = public_key;
    complete = true;

    return true, signer;
}

// Frees the arrays of `signer` and clears it.
signer_release :: (signer: *Parsed_Signer) {
    array_free(signer.digests);
    array_free(signer.signatures);
    array_free(signer.certificates);
    signer.* = .{};
}

// Splits `length` bytes off the front of `cursor`. Returns false, without changing `cursor`, when fewer remain.
frame_take :: (cursor: *string, length: s64) -> bool, string {
    if cursor.count < 0 || length < 0 || length > cursor.count return false, "";
    if length > 0 && !cursor.data return false, "";

    head := string.{ length, cursor.data };

    if length > 0 cursor.data += length;

    cursor.count -= length;

    return true, head;
}

// Splits a field with a 4-byte little-endian length off the front of `cursor`. `cursor` moves only when the
// length and the whole field are present.
frame_take_prefixed :: (cursor: *string) -> bool, string {
    remaining := cursor.*;
    length_ok, length_bytes := frame_take(*remaining, 4);

    if !length_ok return false, "";

    field_length := get_le32(length_bytes.data);
    field_ok, field := frame_take(*remaining, cast(s64) field_length);

    if !field_ok return false, "";

    cursor.* = remaining;

    return true, field;
}

// Reads a little-endian u32.
get_le32 :: (bytes: *u8) -> u32 {
    value: u32;
    for index: 0..3 value |= (cast(u32) bytes[index]) << (8 * index);
    return value;
}

// Writes `value` as a little-endian u32.
put_le32 :: (bytes: *u8, value: u32) {
    for index: 0..3 bytes[index] = cast(u8) ((value >> (8 * index)) & 255);
}

// Writes `value` as a little-endian u64.
put_le64 :: (bytes: *u8, value: u64) {
    for index: 0..7 bytes[index] = cast(u8) ((value >> (8 * index)) & 255);
}

// Reads a little-endian u64.
get_le64 :: (bytes: *u8) -> u64 {
    return (cast(u64) get_le32(bytes)) | ((cast(u64) get_le32(bytes + 4)) << 32);
}
