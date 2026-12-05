#scope_file
#import "Android/Toolchain";
#import "Basic";
#scope_export

// Where an [Custom_Signing_Key] gets its key: a JKS keystore, or DER certificate and key files.
Signing_Key_Form :: enum {
    JKS;
    ASN1_CERTIFICATE_AND_PRIVATE_KEY;
}

// The key algorithms [create_signing_key_files] can generate.
Generated_Key_Algorithm :: enum {
    RSA;
    EC;
    DSA;
}

// The key an APK is signed with.
//
// `kind` selects the union member in use: `jks` for a keystore (its fields are also reachable directly as
// `keystore_path`, `alias` and `password`), or `direct` for DER files. `static` holds certificate and private
// key bytes and no kind selects it. The password is plain text.
Custom_Signing_Key :: struct {
    kind: Signing_Key_Form;
    union {
        using jks: struct {
            keystore_path: string;
            alias: string;
            password: string;
        }
        direct: struct {
            certificate_path: string;
            private_key_path: string;
        }
        static: struct {
            certificate: string;
            private_key: string;
        }
    }
}
