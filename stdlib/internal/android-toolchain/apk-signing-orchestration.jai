#scope_file
#import "Android/Toolchain";
#import "Basic";
#scope_export

// Signs an unsigned APK with the one key in a JKS keystore. Returns `true` and the signed file's bytes.
//
// Reads `keystore_filepath`, checks the JKS magic and the store's integrity digest against `keystore_password`,
// unwraps the private key with the same password, and signs the way [sign_with_key_and_certificate] does, using the last
// certificate of the chain. The store must hold exactly one private-key entry; its alias is ignored. Nothing is
// written; the caller writes and frees the returned bytes. An unreadable store or a wrong password returns
// `false` and an empty string, and a JKS parse error also fails an assertion.
sign_with_keystore :: (unsigned_apk_filepath: string, keystore_filepath: string, keystore_password := "password") -> bool, string {
    store_bytes, loaded := Signing_Io.read_entire_file(keystore_filepath);
    if !loaded return false, "";

    defer free(store_bytes);
    if store_bytes.count < 4 return false, "";
    if store_bytes[0] != 0xfe || store_bytes[1] != 0xed || store_bytes[2] != 0xfe || store_bytes[3] != 0xed return false, "";

    parsed_ok, certificate, wrapped_key := keystore_parse(store_bytes, keystore_password);
    if !parsed_ok return false, "";

    unwrapped_ok, private_key := keystore_decrypt_key_info(wrapped_key, keystore_password);
    if !unwrapped_ok return false, "";

    defer {
        memset(private_key.data, 0, private_key.count);
        free(private_key);
    }

    return sign_with_key_and_certificate(unsigned_apk_filepath, private_key, certificate);
}

// Signs the unsigned APK `unsigned_apk_filepath` with a v2 signing block.
//
// `private_key_info` is the PKCS#8 private key and `certificate` the X.509 certificate, both DER. The key must
// be an ECDSA key; it signs with SHA-256. Before the block is built, a signature made with the private key is
// verified with the certificate's public key, which proves that the two match. Returns `true` and the signed
// file's bytes, which the caller frees. Returns `false` and an empty string for an APK that is already signed,
// a key that is not ECDSA, or a key that does not match the certificate; the last two also log an error and
// fail an assertion. Certificate dates and chain are not checked and no file is written.
sign_with_key_and_certificate :: (unsigned_apk_filepath: string, private_key_info: string, certificate: string) -> bool, string {
    apk := read_apk_image(unsigned_apk_filepath);

    defer release_apk_image(*apk);
    if apk.is_signed return false, "";

    private_key := crypto_parse_private_key(private_key_info);
    if !private_key return false, "";

    defer native_key_free(private_key);
    if !require_ec_key(private_key) return false, "";

    spki := x509_public_key_info(certificate);
    public_key := crypto_parse_public_key(spki.encoded);

    if !public_key return false, "";

    defer native_key_free(public_key);
    if !require_ec_key(public_key) return false, "";

    content_hash := compute_content_digest(apk, .SHA256);
    digest := string.{ SHA256_BYTES, content_hash.data };
    signed_data := encode_signed_data_section(digest, certificate);

    defer free(signed_data);
    sign_ok, signature := crypto_sign_sha256(private_key_info, signed_data);
    if !sign_ok return false, "";

    defer free(signature);

    if !signature_verifies(public_key, signed_data, signature) {
        signing_fail("APK private key does not match certificate public key");
        return false, "";
    }

    block := assemble_signing_block(digest, certificate, signature, spki.encoded);

    defer free(block);

    return true, splice_signing_block(apk, block);
}

// Verifies the v2 signature of the APK file `filepath`; see the overload that takes a loaded [Apk_Image].
check_apk_signature :: (filepath: string, verbose := false) -> bool {
    apk := read_apk_image(filepath);
    defer release_apk_image(*apk);
    return check_apk_signature(apk, verbose);
}

// Checks the v2 signing block of `apk`. Returns `true` only when every signer passes.
//
// An unsigned or partly loaded APK and a malformed block fail. For each signer, the public key must be an ECDSA
// key, the signature over the signed data must verify, the content digest must equal the APK's, the first
// certificate must be well-formed X.509, and that certificate's public key must equal the signer's. A
// malformed block or certificate logs an error and fails an assertion; a failed check only logs an error. The
// certificate's own signature, dates and chain are not checked. `verbose` prints a line per verified signer.
check_apk_signature :: (apk: Apk_Image, verbose := false) -> bool {
    if !apk.is_signed return false;

    if !apk.entire_apk_is_loaded {
        signing_fail("APK verification requires the complete file");
        return false;
    }

    valid, signers := parse_signing_block(apk.signing_block, verify_structure = true);
    if !valid {
        signing_fail("Unsupported or malformed APK signing block structure");
        return false;
    }

    defer release_signer_list(*signers);
    computed := compute_content_digest(apk, .SHA256);
    content_digest := string.{ SHA256_BYTES, computed.data };

    for signers {
        if !check_signer(it, content_digest) return false;
        if verbose print("APK v2 ECDSA/SHA256 signer % of % verified\n", it_index + 1, signers.count);
    }

    return true;
}

#scope_export
Signing_Io :: #import "File";

// Runs every check [check_apk_signature] makes on one signer, against the APK's `content_digest`.
check_signer :: (signer: Parsed_Signer, content_digest: string) -> bool {
    public_key := crypto_parse_public_key(signer.subject_public_key_info);
    if !public_key return false;

    defer native_key_free(public_key);
    if !require_ec_key(public_key) return false;

    if !signature_verifies(public_key, signer.signed_data, signer.signatures[0].data) {
        log_check_failure("APK signature check failed\n");
        return false;
    }

    if content_digest != signer.digests[0].data {
        log_check_failure("APK content digest mismatch\n");
        return false;
    }

    certificate := signer.certificates[0].data;
    if !x509_validate_signer_certificate(certificate) return false;

    certificate_key := x509_public_key_info(certificate);
    if certificate_key.encoded != signer.subject_public_key_info {
        log_check_failure("APK certificate public key mismatch\n");
        return false;
    }

    return true;
}

// Returns true when `key` is an EC key. Any other key logs an error, fails an assertion and returns false.
require_ec_key :: (key: *Native_Key) -> bool {
    ec_name: [3] u8 = .[69, 67, 0];
    if native_key_is_a(key, ec_name.data) == 1 return true;
    signing_fail("APK signer supports ECDSA keys only");
    return false;
}

// Verifies `signature` over `data` with SHA-256 and `key`.
signature_verifies :: (key: *Native_Key, data: string, signature: string) -> bool {
    state := digest_state_new();
    if !state {
        signing_fail("APK verification digest context allocation failed");
        return false;
    }

    defer digest_state_free(state);
    begun := verify_begin(state, null, digest_sha256(), null, key);

    crypto_expect_ok(begun);
    if begun != 1 return false;

    fed := verify_feed(state, data.data, cast(u64) data.count);

    crypto_expect_ok(fed);
    if fed != 1 return false;

    return verify_finish(state, signature.data, cast(u64) signature.count) == 1;
}

// Logs a failed verification check as an error. It does not fail an assertion.
log_check_failure :: (message: string) {
    context.logger(message, context.logger_data, Log_Info.{ common_flags = .ERROR });
}
