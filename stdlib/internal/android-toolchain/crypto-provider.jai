// Canonical opaque native types. Their storage belongs exclusively to EVP.
#scope_module
evp_pkey_st :: struct {}
EVP_MD_CTX :: struct {}
EVP_PKEY_CTX :: struct {}
EVP_MD :: struct {}
ENGINE :: struct {}

// The EVP calls go through OpenSSL 3's libcrypto, which `android_crypto_load` opens at run time, so only a program
// that signs or verifies an APK needs it. Each call needs a key from `libressl_get_public_key` or
// `libressl_get_private_key`, which load the library first.
EVP_PKEY_free :: (key: *evp_pkey_st) {
    crypto.EVP_PKEY_free(key);
}

EVP_PKEY_is_a :: (key: *evp_pkey_st, name: *u8) -> s32 {
    return crypto.EVP_PKEY_is_a(key, name);
}

EVP_MD_CTX_new :: () -> *EVP_MD_CTX {
    return crypto.EVP_MD_CTX_new();
}

EVP_MD_CTX_free :: (ctx: *EVP_MD_CTX) {
    crypto.EVP_MD_CTX_free(ctx);
}

EVP_sha256 :: () -> *EVP_MD {
    return crypto.EVP_sha256();
}

EVP_DigestVerifyInit :: (ctx: *EVP_MD_CTX, key_context: **EVP_PKEY_CTX, digest: *EVP_MD, engine: *ENGINE, key: *evp_pkey_st) -> s32 {
    return crypto.EVP_DigestVerifyInit(ctx, key_context, digest, engine, key);
}

EVP_DigestVerifyUpdate :: (ctx: *EVP_MD_CTX, bytes: *void, count: u64) -> s32 {
    return crypto.EVP_DigestVerifyUpdate(ctx, bytes, count);
}

EVP_DigestVerifyFinal :: (ctx: *EVP_MD_CTX, signature: *u8, count: u64) -> s32 {
    return crypto.EVP_DigestVerifyFinal(ctx, signature, count);
}

// Opens OpenSSL 3's libcrypto and binds the calls the signer uses, once per process.
//
// The library is found by the system loader's search (`DYLD_FALLBACK_LIBRARY_PATH` on macOS, `LD_LIBRARY_PATH` on
// Linux, `PATH` on Windows). When it or one of its calls is missing, this logs an error with an install hint and
// returns `false`. Two threads loading at once both open the library; the loader counts the references.
//
// ```
// if !android_crypto_load() return false;
// ```
android_crypto_load :: () -> bool {
    if crypto.loaded return true;

    handle := crypto_open(ANDROID_CRYPTO_LIBRARY);

    if !handle {
        log_error("Signing an APK needs OpenSSL 3's %, which the system loader did not find. %", ANDROID_CRYPTO_LIBRARY, ANDROID_CRYPTO_HINT);
        return false;
    }

    loaded := crypto_bind(handle, *crypto.EVP_PKEY_free, "EVP_PKEY_free")
        && crypto_bind(handle, *crypto.EVP_PKEY_is_a, "EVP_PKEY_is_a")
        && crypto_bind(handle, *crypto.EVP_MD_CTX_new, "EVP_MD_CTX_new")
        && crypto_bind(handle, *crypto.EVP_MD_CTX_free, "EVP_MD_CTX_free")
        && crypto_bind(handle, *crypto.EVP_sha256, "EVP_sha256")
        && crypto_bind(handle, *crypto.EVP_DigestVerifyInit, "EVP_DigestVerifyInit")
        && crypto_bind(handle, *crypto.EVP_DigestVerifyUpdate, "EVP_DigestVerifyUpdate")
        && crypto_bind(handle, *crypto.EVP_DigestVerifyFinal, "EVP_DigestVerifyFinal")
        && crypto_bind(handle, *crypto.EVP_DigestSignInit, "EVP_DigestSignInit")
        && crypto_bind(handle, *crypto.EVP_DigestSignUpdate, "EVP_DigestSignUpdate")
        && crypto_bind(handle, *crypto.EVP_DigestSignFinal, "EVP_DigestSignFinal")
        && crypto_bind(handle, *crypto.ERR_print_errors_cb, "ERR_print_errors_cb")
        && crypto_bind(handle, *crypto.d2i_PUBKEY, "d2i_PUBKEY")
        && crypto_bind(handle, *crypto.d2i_AutoPrivateKey, "d2i_AutoPrivateKey");

    if !loaded {
        log_error("% is not OpenSSL 3's libcrypto: it lacks a call the APK signer uses. %", ANDROID_CRYPTO_LIBRARY, ANDROID_CRYPTO_HINT);
        return false;
    }

    crypto.loaded = true;

    return true;
}

#scope_export
// Parses a DER SubjectPublicKeyInfo into a native key, or returns null.
//
// The data must be consumed completely. The caller frees the key with `EVP_PKEY_free`. Failure logs the native
// error and fails an assertion. When libcrypto is missing it logs an install hint and returns null.
libressl_get_public_key :: (subject_public_key_info: string) -> *evp_pkey_st {
    if !android_crypto_load() return null;
    if !crypto_der_length(subject_public_key_info) return null;

    cursor := subject_public_key_info.data;
    key := crypto.d2i_PUBKEY(null, *cursor, cast(Crypto_Long) subject_public_key_info.count);

    if !crypto_check(cast(s32) ifx key != null then 1 else 0, #location()) return null;

    if cursor != subject_public_key_info.data + subject_public_key_info.count {
        EVP_PKEY_free(key);
        crypto_check(0, #location());
        return null;
    }

    return key;
}

// Parses a DER private key (PKCS#8 or the algorithm's own format) into a native key, or returns null.
//
// The data must be consumed completely. The caller frees the key with `EVP_PKEY_free`. Failure logs the native
// error and fails an assertion. When libcrypto is missing it logs an install hint and returns null.
libressl_get_private_key :: (private_key_info: string) -> *evp_pkey_st {
    if !android_crypto_load() return null;
    if !crypto_der_length(private_key_info) return null;

    cursor := private_key_info.data;
    key := crypto.d2i_AutoPrivateKey(null, *cursor, cast(Crypto_Long) private_key_info.count);

    if !crypto_check(cast(s32) ifx key != null then 1 else 0, #location()) return null;

    if cursor != private_key_info.data + private_key_info.count {
        EVP_PKEY_free(key);
        crypto_check(0, #location());
        return null;
    }

    return key;
}

// Logs the native error queue and fails an assertion when `result` is not 1.
CheckSSL :: (result: s32, loc := #caller_location) #expand {
    crypto_check(result, loc);
}

// Is the callback that forwards native error text to `context.logger`; `u` is a pointer to the `#Context` to
// use.
libressl_error_callback :: (str: *u8, len: u64, u: *void) -> s32 #c_call {
    // ERR_print_errors_cb invokes synchronously; userdata outlives the drain.
    supplied_context := cast(*#Context) u;
    push_context supplied_context.* {
        context.logger(.{ cast(s64) len, str }, context.logger_data, Log_Info.{ common_flags = .ERROR });
    }

    return 1;
}

// Signs `message` with SHA-256 using the DER private key `private_key_info`.
//
// Returns `true` and the signature, which the caller frees, or `false` and an empty string. For an ECDSA key
// the signature is DER-encoded. A native failure logs an error and fails an assertion.
sign_data :: (private_key_info: string, message: string) -> bool, string {
    key := libressl_get_private_key(private_key_info);
    if !key return false, "";

    defer EVP_PKEY_free(key);
    digest_context := EVP_MD_CTX_new();
    if !crypto_check(cast(s32) ifx digest_context != null then 1 else 0, #location()) return false, "";

    defer EVP_MD_CTX_free(digest_context);

    if !crypto_check(crypto.EVP_DigestSignInit(digest_context, null, EVP_sha256(), null, key), #location()) return false, "";

    if message.count < 0 {
        crypto_check(0, #location());
        return false, "";
    }

    if !crypto_check(crypto.EVP_DigestSignUpdate(digest_context, message.data, cast(u64) message.count), #location()) return false, "";

    count: u64;
    if !crypto_check(crypto.EVP_DigestSignFinal(digest_context, null, *count), #location()) return false, "";

    if count == 0 || count > 0x7fffffffffffffff {
        crypto_check(0, #location());
        return false, "";
    }

    signature := alloc_string(cast(s64) count);
    capacity := count;

    if !crypto_check(crypto.EVP_DigestSignFinal(digest_context, signature.data, *count), #location()) {
        free(signature);
        return false, "";
    }

    if count > capacity {
        free(signature);
        crypto_check(0, #location());
        return false, "";
    }

    signature.count = cast(s64) count;

    return true, signature;
}

#scope_file
#if OS == .WINDOWS Crypto_Long :: s32;
else Crypto_Long :: s64;

Crypto_Error_Callback :: #type (str: *u8, len: u64, u: *void) -> s32 #c_call;

// The bound libcrypto calls; `loaded` is set once all are bound.
Crypto_Library :: struct {
    loaded: bool;
    EVP_PKEY_free: (key: *evp_pkey_st) #c_call;
    EVP_PKEY_is_a: (key: *evp_pkey_st, name: *u8) -> s32 #c_call;
    EVP_MD_CTX_new: () -> *EVP_MD_CTX #c_call;
    EVP_MD_CTX_free: (ctx: *EVP_MD_CTX) #c_call;
    EVP_sha256: () -> *EVP_MD #c_call;
    EVP_DigestVerifyInit: (ctx: *EVP_MD_CTX, key_context: **EVP_PKEY_CTX, digest: *EVP_MD, engine: *ENGINE, key: *evp_pkey_st) -> s32 #c_call;
    EVP_DigestVerifyUpdate: (ctx: *EVP_MD_CTX, bytes: *void, count: u64) -> s32 #c_call;
    EVP_DigestVerifyFinal: (ctx: *EVP_MD_CTX, signature: *u8, count: u64) -> s32 #c_call;
    EVP_DigestSignInit: (ctx: *EVP_MD_CTX, key_context: **EVP_PKEY_CTX, digest: *EVP_MD, engine: *ENGINE, key: *evp_pkey_st) -> s32 #c_call;
    EVP_DigestSignUpdate: (ctx: *EVP_MD_CTX, bytes: *void, count: u64) -> s32 #c_call;
    EVP_DigestSignFinal: (ctx: *EVP_MD_CTX, signature: *u8, count: *u64) -> s32 #c_call;
    ERR_print_errors_cb: (callback: Crypto_Error_Callback, user: *void) #c_call;
    d2i_PUBKEY: (key: **evp_pkey_st, cursor: **u8, count: Crypto_Long) -> *evp_pkey_st #c_call;
    d2i_AutoPrivateKey: (key: **evp_pkey_st, cursor: **u8, count: Crypto_Long) -> *evp_pkey_st #c_call;
}

crypto: Crypto_Library;

crypto_bind :: (handle: *void, slot: *$T, name: string) -> bool {
    address := crypto_symbol(handle, temp_c_string(name));

    slot.* = cast(T) address;
    return address != null;
}

#if OS == .WINDOWS {
    #if CPU == .ARM64 ANDROID_CRYPTO_LIBRARY :: "libcrypto-3-arm64.dll";
    else ANDROID_CRYPTO_LIBRARY :: "libcrypto-3-x64.dll";
    ANDROID_CRYPTO_HINT :: "Install OpenSSL 3 and add the folder that holds it to PATH.";

    crypto_kernel32 :: #system_library "kernel32"; @native(external)
    crypto_load_library :: (name: *u8) -> *void #foreign crypto_kernel32 "LoadLibraryA";
    crypto_procedure :: (module: *void, name: *u8) -> *void #foreign crypto_kernel32 "GetProcAddress";

    crypto_open :: (name: string) -> *void {
        return crypto_load_library(temp_c_string(name));
    }

    crypto_symbol :: (handle: *void, name: *u8) -> *void {
        return crypto_procedure(handle, name);
    }
} else {
    #if OS == .MACOS {
        ANDROID_CRYPTO_LIBRARY :: "libcrypto.3.dylib";
        ANDROID_CRYPTO_HINT :: "Install OpenSSL 3 (`brew install openssl@3`) and add its `lib` folder to DYLD_FALLBACK_LIBRARY_PATH.";
        crypto_loader :: #system_library "libc"; @native(external)
    } else {
        ANDROID_CRYPTO_LIBRARY :: "libcrypto.so.3";
        ANDROID_CRYPTO_HINT :: "Install OpenSSL 3 (for example `apt install libssl3`) or add the folder that holds it to LD_LIBRARY_PATH.";
        crypto_loader :: #system_library "libdl"; @native(external)
    }

    CRYPTO_RTLD_NOW :: 2;
    crypto_dlopen :: (path: *u8, mode: s32) -> *void #foreign crypto_loader "dlopen";
    crypto_dlsym :: (handle: *void, name: *u8) -> *void #foreign crypto_loader "dlsym";

    crypto_open :: (name: string) -> *void {
        return crypto_dlopen(temp_c_string(name), CRYPTO_RTLD_NOW);
    }

    crypto_symbol :: (handle: *void, name: *u8) -> *void {
        return crypto_dlsym(handle, name);
    }
}

crypto_der_length :: (data: string) -> bool {
    maximum: s64 = 0x7fffffffffffffff;

    #if OS == .WINDOWS maximum = 0x7fffffff;

    if data.count <= 0 || data.count > maximum || data.data == null {
        crypto_check(0, #location());
        return false;
    }

    return true;
}

crypto_check :: (result: s32, loc: Source_Code_Location) -> bool {
    if result == 1 return true;

    context.logger("Native crypto operation failed\n", context.logger_data,
                   Log_Info.{ common_flags = .ERROR, location = loc });
    crypto.ERR_print_errors_cb(libressl_error_callback, *context);
    assert(false, "Native crypto operation failed");

    return false;
}
