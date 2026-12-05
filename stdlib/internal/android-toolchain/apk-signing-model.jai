#scope_file
#import "Android/Toolchain";
#import "Basic";
#scope_export

// Pair id of the version 2 signature in an APK signing block.
BLOCK_ID_V2: u32 : 0x7109871a;

// Pair id of the version 3 signature in an APK signing block.
BLOCK_ID_V3: u32 : 0xf05368c0;

// Pair id of the padding that aligns the APK signing block.
BLOCK_ID_PADDING: u32 : 0x42726577;

// Signature algorithm ids used in an APK signing block. Only `ECDSA_SHA256` is produced and accepted here.
Sig_Algorithm :: enum u32 {
    RSASSA_PSS_SHA256 :: 0x0101;
    RSASSA_PSS_SHA512 :: 0x0102;
    RSASSA_PKCS1_v1_5_SHA256 :: 0x0103;
    RSASSA_PKCS1_v1_5_SHA512 :: 0x0104;
    ECDSA_SHA256 :: 0x0201;
    ECDSA_SHA512 :: 0x0202;
    DSA_SHA256 :: 0x0301;
}

// Hashes that [compute_content_digest] takes as an argument. Only `SHA256` is implemented.
Content_Hash :: enum {
    SHA256;
    SHA512;
}

// A content digest of a signing block, tagged with its algorithm.
Block_Digest :: struct {
    signature_algorithm_id: Sig_Algorithm;
    data: string;
}

// A signature over a signer's signed data, tagged with its algorithm.
Block_Signature :: struct {
    algorithm_id: Sig_Algorithm;
    data: string;
}

// A DER X.509 certificate from a signing block.
Block_Certificate :: struct {
    data: string;
}

// One signer read from a version 2 signing block.
//
// `signed_data` holds the bytes the signature covers and `subject_public_key_info` the signer's DER public key.
// The first certificate belongs to the signer and the rest form its chain. Every string points into the parsed
// input.
Parsed_Signer :: struct {
    digests: [..] Block_Digest;
    signatures: [..] Block_Signature;
    certificates: [..] Block_Certificate;
    signed_data: string;
    subject_public_key_info: string;
}
