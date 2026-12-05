#scope_file
#import "Android/Toolchain";
#import "Basic";
#scope_export

// Parses a DER SubjectPublicKeyInfo into a native key. Returns null on failure.
//
// All of the input must be used. The caller frees the key with [native_key_free]. A parse failure logs the
// native error and fails an assertion; a missing libcrypto logs an install hint.
crypto_parse_public_key :: (subject_public_key_info: string) -> *Native_Key {
    if !libcrypto_load() return null;
    if !require_der_length(subject_public_key_info) return null;

    cursor := subject_public_key_info.data;
    key := native_lib.d2i_PUBKEY(null, *cursor, cast(C_Long) subject_public_key_info.count);

    if !native_check(cast(s32) ifx key != null then 1 else 0, #location()) return null;

    if cursor != subject_public_key_info.data + subject_public_key_info.count {
        native_key_free(key);
        native_check(0, #location());
        return null;
    }

    return key;
}

// Parses a DER private key (PKCS#8 or the algorithm's own layout) into a native key. Returns null on failure.
//
// All of the input must be used. The caller frees the key with [native_key_free]. A parse failure logs the
// native error and fails an assertion; a missing libcrypto logs an install hint.
crypto_parse_private_key :: (private_key_info: string) -> *Native_Key {
    if !libcrypto_load() return null;
    if !require_der_length(private_key_info) return null;

    cursor := private_key_info.data;
    key := native_lib.d2i_AutoPrivateKey(null, *cursor, cast(C_Long) private_key_info.count);

    if !native_check(cast(s32) ifx key != null then 1 else 0, #location()) return null;

    if cursor != private_key_info.data + private_key_info.count {
        native_key_free(key);
        native_check(0, #location());
        return null;
    }

    return key;
}

// Checks a native call's `result`; anything but 1 logs the native error queue and fails an assertion.
crypto_expect_ok :: (result: s32, loc := #caller_location) #expand {
    native_check(result, loc);
}

// The error-queue callback: logs each native error line through the logger of the `#Context` that `u` points to.
crypto_error_sink :: (str: *u8, len: u64, u: *void) -> s32 #c_call {
    // The native call runs this synchronously, so the context behind `u` is still alive.
    caller_context := cast(*#Context) u;
    push_context caller_context.* {
        context.logger(.{ cast(s64) len, str }, context.logger_data, Log_Info.{ common_flags = .ERROR });
    }

    return 1;
}

// Signs `message` with SHA-256 under the DER private key `private_key_info`.
//
// Returns `true` and the signature, which the caller frees, or `false` and an empty string. ECDSA signatures
// are DER-encoded. A native failure also logs an error and fails an assertion.
crypto_sign_sha256 :: (private_key_info: string, message: string) -> bool, string {
    key := crypto_parse_private_key(private_key_info);
    if !key return false, "";

    defer native_key_free(key);
    signer_state := digest_state_new();
    if !native_check(cast(s32) ifx signer_state != null then 1 else 0, #location()) return false, "";

    defer digest_state_free(signer_state);

    if !native_check(native_lib.EVP_DigestSignInit(signer_state, null, digest_sha256(), null, key), #location()) return false, "";

    if message.count < 0 {
        native_check(0, #location());
        return false, "";
    }

    if !native_check(native_lib.EVP_DigestSignUpdate(signer_state, message.data, cast(u64) message.count), #location()) return false, "";

    needed: u64;
    if !native_check(native_lib.EVP_DigestSignFinal(signer_state, null, *needed), #location()) return false, "";

    if needed == 0 || needed > 0x7fffffffffffffff {
        native_check(0, #location());
        return false, "";
    }

    signature := alloc_string(cast(s64) needed);
    capacity := needed;

    if !native_check(native_lib.EVP_DigestSignFinal(signer_state, signature.data, *needed), #location()) {
        free(signature);
        return false, "";
    }

    if needed > capacity {
        free(signature);
        native_check(0, #location());
        return false, "";
    }

    signature.count = cast(s64) needed;

    return true, signature;
}

#scope_module
Native_Key :: struct {}

Digest_State :: struct {}

Native_Key_Context :: struct {}

Digest_Algorithm :: struct {}

Native_Engine :: struct {}

// Thin wrappers over the libcrypto table. Nothing is loaded until [libcrypto_load] runs, which
// [crypto_parse_public_key] and [crypto_parse_private_key] do first, so these calls are safe on any key from them.
native_key_free :: (key: *Native_Key) {
    native_lib.EVP_PKEY_free(key);
}

native_key_is_a :: (key: *Native_Key, name: *u8) -> s32 {
    return native_lib.EVP_PKEY_is_a(key, name);
}

digest_state_new :: () -> *Digest_State {
    return native_lib.EVP_MD_CTX_new();
}

digest_state_free :: (ctx: *Digest_State) {
    native_lib.EVP_MD_CTX_free(ctx);
}

digest_sha256 :: () -> *Digest_Algorithm {
    return native_lib.EVP_sha256();
}

verify_begin :: (ctx: *Digest_State, key_context: **Native_Key_Context, digest: *Digest_Algorithm, engine: *Native_Engine, key: *Native_Key) -> s32 {
    return native_lib.EVP_DigestVerifyInit(ctx, key_context, digest, engine, key);
}

verify_feed :: (ctx: *Digest_State, bytes: *void, count: u64) -> s32 {
    return native_lib.EVP_DigestVerifyUpdate(ctx, bytes, count);
}

verify_finish :: (ctx: *Digest_State, signature: *u8, count: u64) -> s32 {
    return native_lib.EVP_DigestVerifyFinal(ctx, signature, count);
}

// Opens OpenSSL 3's libcrypto and binds the calls the signer needs. It does this once per process.
//
// The system loader finds the library through `DYLD_FALLBACK_LIBRARY_PATH` on macOS, `LD_LIBRARY_PATH` on Linux
// and `PATH` on Windows. If the library or one of its calls is missing, it logs an error with an install hint and
// returns `false`. Two threads loading at once each open the library; the loader counts the references.
//
// ```
// if !libcrypto_load() return false;
// ```
libcrypto_load :: () -> bool {
    if native_lib.loaded return true;

    handle := libcrypto_open(LIBCRYPTO_FILE);

    if !handle {
        log_error("Signing an APK needs OpenSSL 3's %, which the system loader did not find. %", LIBCRYPTO_FILE, LIBCRYPTO_INSTALL_HINT);
        return false;
    }

    loaded := libcrypto_bind(handle, *native_lib.EVP_PKEY_free, "EVP_PKEY_free")
        && libcrypto_bind(handle, *native_lib.EVP_PKEY_is_a, "EVP_PKEY_is_a")
        && libcrypto_bind(handle, *native_lib.EVP_MD_CTX_new, "EVP_MD_CTX_new")
        && libcrypto_bind(handle, *native_lib.EVP_MD_CTX_free, "EVP_MD_CTX_free")
        && libcrypto_bind(handle, *native_lib.EVP_sha256, "EVP_sha256")
        && libcrypto_bind(handle, *native_lib.EVP_DigestVerifyInit, "EVP_DigestVerifyInit")
        && libcrypto_bind(handle, *native_lib.EVP_DigestVerifyUpdate, "EVP_DigestVerifyUpdate")
        && libcrypto_bind(handle, *native_lib.EVP_DigestVerifyFinal, "EVP_DigestVerifyFinal")
        && libcrypto_bind(handle, *native_lib.EVP_DigestSignInit, "EVP_DigestSignInit")
        && libcrypto_bind(handle, *native_lib.EVP_DigestSignUpdate, "EVP_DigestSignUpdate")
        && libcrypto_bind(handle, *native_lib.EVP_DigestSignFinal, "EVP_DigestSignFinal")
        && libcrypto_bind(handle, *native_lib.ERR_print_errors_cb, "ERR_print_errors_cb")
        && libcrypto_bind(handle, *native_lib.d2i_PUBKEY, "d2i_PUBKEY")
        && libcrypto_bind(handle, *native_lib.d2i_AutoPrivateKey, "d2i_AutoPrivateKey");

    if !loaded {
        log_error("% is not OpenSSL 3's libcrypto: it lacks a call the APK signer uses. %", LIBCRYPTO_FILE, LIBCRYPTO_INSTALL_HINT);
        return false;
    }

    native_lib.loaded = true;

    return true;
}

Error_Sink_Proc :: #type (str: *u8, len: u64, u: *void) -> s32 #c_call;

// The libcrypto entry points, named after their symbols. `loaded` is set once every one is bound.
Libcrypto_Table :: struct {
    loaded: bool;
    EVP_PKEY_free: (key: *Native_Key) #c_call;
    EVP_PKEY_is_a: (key: *Native_Key, name: *u8) -> s32 #c_call;
    EVP_MD_CTX_new: () -> *Digest_State #c_call;
    EVP_MD_CTX_free: (ctx: *Digest_State) #c_call;
    EVP_sha256: () -> *Digest_Algorithm #c_call;
    EVP_DigestVerifyInit: (ctx: *Digest_State, key_context: **Native_Key_Context, digest: *Digest_Algorithm, engine: *Native_Engine, key: *Native_Key) -> s32 #c_call;
    EVP_DigestVerifyUpdate: (ctx: *Digest_State, bytes: *void, count: u64) -> s32 #c_call;
    EVP_DigestVerifyFinal: (ctx: *Digest_State, signature: *u8, count: u64) -> s32 #c_call;
    EVP_DigestSignInit: (ctx: *Digest_State, key_context: **Native_Key_Context, digest: *Digest_Algorithm, engine: *Native_Engine, key: *Native_Key) -> s32 #c_call;
    EVP_DigestSignUpdate: (ctx: *Digest_State, bytes: *void, count: u64) -> s32 #c_call;
    EVP_DigestSignFinal: (ctx: *Digest_State, signature: *u8, count: *u64) -> s32 #c_call;
    ERR_print_errors_cb: (callback: Error_Sink_Proc, user: *void) #c_call;
    d2i_PUBKEY: (key: **Native_Key, cursor: **u8, count: C_Long) -> *Native_Key #c_call;
    d2i_AutoPrivateKey: (key: **Native_Key, cursor: **u8, count: C_Long) -> *Native_Key #c_call;
}

native_lib: Libcrypto_Table;

// Looks up `name` in the library and stores it in `slot`. Returns false when the symbol is missing.
libcrypto_bind :: (handle: *void, slot: *$T, name: string) -> bool {
    address := libcrypto_symbol(handle, temp_c_string(name));

    slot.* = cast(T) address;
    return address != null;
}

// Checks that `data` is non-empty and short enough for the native `long` length. Failure counts as a native error.
require_der_length :: (data: string) -> bool {
    maximum: s64 = 0x7fffffffffffffff;

    #if OS == .WINDOWS maximum = 0x7fffffff;

    if data.count <= 0 || data.count > maximum || data.data == null {
        native_check(0, #location());
        return false;
    }

    return true;
}

// Returns true when `result` is 1. Otherwise logs the native error queue, fails an assertion and returns false.
native_check :: (result: s32, loc: Source_Code_Location) -> bool {
    if result == 1 return true;

    context.logger("Native crypto operation failed\n", context.logger_data,
                   Log_Info.{ common_flags = .ERROR, location = loc });
    native_lib.ERR_print_errors_cb(crypto_error_sink, *context);
    assert(false, "Native crypto operation failed");

    return false;
}

#scope_file
#if OS == .WINDOWS C_Long :: s32;
else C_Long :: s64;

#if OS == .WINDOWS {
    #if CPU == .ARM64 LIBCRYPTO_FILE :: "libcrypto-3-arm64.dll";
    else LIBCRYPTO_FILE :: "libcrypto-3-x64.dll";
    LIBCRYPTO_INSTALL_HINT :: "Install OpenSSL 3 and add the folder that holds it to PATH.";

    win_kernel32 :: #system_library "kernel32"; @native(external)
    win_load_library :: (name: *u8) -> *void #foreign win_kernel32 "LoadLibraryA";
    win_get_proc :: (module: *void, name: *u8) -> *void #foreign win_kernel32 "GetProcAddress";

    libcrypto_open :: (name: string) -> *void {
        return win_load_library(temp_c_string(name));
    }

    libcrypto_symbol :: (handle: *void, name: *u8) -> *void {
        return win_get_proc(handle, name);
    }
} else {
    #if OS == .MACOS {
        LIBCRYPTO_FILE :: "libcrypto.3.dylib";
        LIBCRYPTO_INSTALL_HINT :: "Install OpenSSL 3 (`brew install openssl@3`) and add its `lib` folder to DYLD_FALLBACK_LIBRARY_PATH.";
        dl_library :: #system_library "libc"; @native(external)
    } else {
        LIBCRYPTO_FILE :: "libcrypto.so.3";
        LIBCRYPTO_INSTALL_HINT :: "Install OpenSSL 3 (for example `apt install libssl3`) or add the folder that holds it to LD_LIBRARY_PATH.";
        dl_library :: #system_library "libdl"; @native(external)
    }

    DL_NOW :: 2;
    c_dlopen :: (path: *u8, mode: s32) -> *void #foreign dl_library "dlopen";
    c_dlsym :: (handle: *void, name: *u8) -> *void #foreign dl_library "dlsym";

    libcrypto_open :: (name: string) -> *void {
        return c_dlopen(temp_c_string(name), DL_NOW);
    }

    libcrypto_symbol :: (handle: *void, name: *u8) -> *void {
        return c_dlsym(handle, name);
    }
}
