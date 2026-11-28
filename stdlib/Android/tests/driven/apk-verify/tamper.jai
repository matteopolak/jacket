// `apk_verify` against APKs the handmade mode signs and copies of them with one part changed.
//
// Run by `tools/developer_checks/check_android_apk_signing.py`, which puts OpenSSL 3's libcrypto on the loader's
// search path and passes a scratch folder. The keys come from `openssl`.
#import "Basic";
A :: #import "Android/Toolchain";
F :: #import "File";

errors: s64;
assertions: s64;

count_errors :: (message: string, data: *void, info: Log_Info) {
    if info.common_flags & .ERROR errors += 1;
}

count_assertions :: (location: Source_Code_Location, message: string) -> bool {
    assertions += 1;
    return false;
}

// Verifies `apk` with errors and assertions counted, and checks the result and the counts.
expect :: (apk: A.Android_Apk, valid: bool, asserted := false, what: string) {
    logger := context.logger;
    assertion := context.assertion_failed;

    errors = 0;
    assertions = 0;
    context.logger = count_errors;
    context.assertion_failed = count_assertions;
    result := A.apk_verify(apk);

    context.logger = logger;
    context.assertion_failed = assertion;

    assert(result == valid, "%: apk_verify returned %", what, result);
    assert((errors > 0) == !valid, "%: % errors logged", what, errors);
    assert((assertions > 0) == asserted, "%: % assertions failed", what, assertions);
}

u32_at :: (bytes: *u8) -> u32 {
    return (cast(u32) bytes[0]) | ((cast(u32) bytes[1]) << 8) | ((cast(u32) bytes[2]) << 16) | ((cast(u32) bytes[3]) << 24);
}

put :: (builder: *String_Builder, value: u64, size: int) {
    for 0..size - 1 append(builder, cast(u8) ((value >> (8 * it)) & 255));
}

// The signing block of a single-signer APK with its signer entry written twice, the second through `change`.
two_signers :: (block: string, change: (signer: string)) -> string {
    // u64 size, u64 pair length, u32 id, u32 signer sequence length, then the length-prefixed signer.
    length := cast(int) u32_at(block.data + 24);
    first := string.{ 4 + length, block.data + 24 };
    second := copy_string(first);

    defer free(second);
    change(string.{ second.count - 4, second.data + 4 });
    signers := first.count + second.count;
    pair := 4 + 4 + signers;
    builder: String_Builder;

    put(*builder, cast(u64) (8 + pair + 8 + 16), 8);
    put(*builder, cast(u64) pair, 8);
    put(*builder, u32_at(block.data + 16), 4);
    put(*builder, cast(u64) signers, 4);
    append(*builder, first);
    append(*builder, second);
    put(*builder, cast(u64) (8 + pair + 8 + 16), 8);
    append(*builder, A.ANDROID_APK_SIGNING_BLOCK_MAGIC);

    return builder_to_string(*builder);
}

// Signs `signer`'s signed data again with `private_key` in place, so a change to the data is seen by the later
// checks rather than the signature check. ECDSA signatures vary in length; this retries until one fits.
resign :: (signer: A.Apk_Signing_Block_V2, private_key: string) {
    signature := signer.signatures[0].data;

    for 1..64 {
        signed, fresh := A.sign_data(private_key, signer.signed_data);

        assert(signed);
        defer free(fresh);
        if fresh.count != signature.count continue;

        memcpy(signature.data, fresh.data, fresh.count);

        return;
    }

    assert(false, "no signature of the original length");
}

handmade :: (root: string, name: string, source: type_of(A.Android_Build_Options.signing_key_source), key := A.Android_Signing_Key.{}) -> string {
    options: A.Android_Build_Options;
    options.mode = .ILL_WRITE_IT_AND_WELL_DO_IT_LIVE_FUCKING_THING_SUCKS;
    options.intermediate_path = tprint("%/%", root, name);
    options.signing_key_source = source;
    options.custom_signing_key = key;
    config: A.Android_Project_Config;
    built, path := A.android_generate_apk_handmade(options, config);

    assert(built && path.count > 0, "the handmade % build failed", name);

    return path;
}

main :: () {
    args := get_command_line_arguments();

    assert(args.count == 2);
    root := args[1];

    // The handmade mode signs with a custom key and with one it generates once and then reuses.
    made, key := A.android_generate_signing_key_direct(root, "custom");

    assert(made);
    custom := A.apk_load(handmade(root, "custom", .CUSTOM, key));

    expect(custom, true, what = "custom key");
    first := A.apk_load(handmade(root, "generated", .AUTO_GENERATE));
    again := A.apk_load(handmade(root, "generated", .AUTO_GENERATE));

    expect(first, true, what = "generated key");
    assert(first.signing_block.count > 0 && again.is_signed);
    generated_certificate, read := F.read_entire_file(tprint("%/generated/generated-signing-key.certificate.der", root));

    assert(read && generated_certificate.count > 0);
    assert(A.x509_get_subject_public_key_info(generated_certificate).value_data.count > 0);

    apk := custom;
    block := apk.signing_block;
    // The signer sequence follows the block size, the pair length and the pair id.
    signers := string.{ block.count - 44, block.data + 20 };
    ok, signer := A.apk_read_signing_block_v2(*signers);

    assert(ok);
    signature := signer.signatures[0].data;

    // Each check fails on its own.
    signature.data[signature.count - 1] ^= 1;
    expect(apk, false, what = "changed signature");
    signature.data[signature.count - 1] ^= 1;

    middle := apk.content.count / 2;
    apk.content.data[middle] ^= 1;
    expect(apk, false, what = "changed content");
    apk.content.data[middle] ^= 1;

    private_key, private_read := F.read_entire_file(key.direct.private_key_path);
    original := copy_string(signature);

    assert(private_read);
    spki := A.x509_get_subject_public_key_info(signer.certificates[0].data);
    spki.value_data.data[spki.value_data.count - 1] ^= 1;
    resign(signer, private_key);
    expect(apk, false, what = "certificate of another key");
    spki.value_data.data[spki.value_data.count - 1] ^= 1;

    // A certificate whose signature field is not a BIT STRING is malformed.
    certificate := signer.certificates[0].data;
    outer := A.asn1_read_value(*certificate);
    parts := outer.content;

    A.asn1_read_value(*parts);
    A.asn1_read_value(*parts);
    bit_string := parts.data;

    assert(bit_string[0] == 0x03);
    bit_string[0] = 0x04;
    resign(signer, private_key);
    expect(apk, false, asserted = true, what = "malformed certificate");
    bit_string[0] = 0x03;
    memcpy(signature.data, original.data, original.count);
    expect(apk, true, what = "restored");

    // Every signer is checked.
    both := apk;
    both.signing_block = two_signers(block, (signer: string) {});
    expect(both, true, what = "two good signers");
    free(both.signing_block);

    both.signing_block = two_signers(block, (signer: string) {
        // Signed data, then the signatures: the last byte before the public key's length-prefixed value.
        data := cast(int) u32_at(signer.data);
        signatures := signer.data + 4 + data;
        length := cast(int) u32_at(signatures);
        signatures[4 + length - 1] ^= 1;
    });
    expect(both, false, what = "second signer's signature changed");
    free(both.signing_block);

    print("ok\n");
}
