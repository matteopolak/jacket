// Fills a buffer from the operating system's secure random generator.
//
// `stdlib/internal/crypto/random.jai` is the private source of operating-system random bytes for the Postgres client, WebSocket and UUID modules. Internal sources can only be imported from inside `stdlib/`, so public modules re-export what they need; `random_bytes` in System is the public form. Hashes, HMAC, HKDF and PBKDF2 are in Digest.
//
// ## What it offers
//
// `random_bytes(out: [] u8) -> bool` calls `getentropy` on macOS and Linux (at most 256 bytes per call), or `BCryptGenRandom` with the system-preferred RNG on Windows. It returns false on failure. Never fall back to a weaker source.
//
// ## What it relies on
//
// `Basic`, and libc (`getentropy`) or `bcrypt` on Windows.
//
// ## Tests
//
// `stdlib/Hash/tests/crypto-random.jai` runs natively and with `-interp`.
random_bytes :: (out: [] u8) -> bool {
    #if OS == .WINDOWS {
        // Largest request kept well inside a 32-bit count.
        offset := 0;
        while offset < out.count {
            step := out.count - offset;
            if step > 0x10000000 step = 0x10000000;
            if Windows_Crypto.BCryptGenRandom(null, out.data + offset, cast(u32) step, .BCRYPT_USE_SYSTEM_PREFERRED_RNG) != 0 return false;
            offset += step;
        }

        return true;
    } else #if OS == .IOS {
        // The iPhoneOS SDK declares no `getentropy`; `arc4random_buf` draws from the same system generator and cannot fail.
        if out.count > 0 Posix_Stdlib.arc4random_buf(out.data, cast(C_Size) out.count);

        return true;
    } else {
        offset := 0;
        while offset < out.count {
            step := out.count - offset;
            if step > 256 step = 256;
            if getentropy(out.data + offset, cast(C_Size) step) != 0 return false;
            offset += step;
        }

        return true;
    }
}

#scope_file

#if OS == .WINDOWS {
    Windows_Crypto :: #import "internal/bindings/windows-api/crypto";
} else #if OS == .IOS {
    Posix_Stdlib :: #import "internal/bindings/posix/stdlib";

    #import "internal/libc";
} else #if OS == .LINUX || OS == .MACOS {
    #import "internal/libc";

    getentropy :: c_getentropy;
} else {
    // Android's generated part leaves `getentropy` out (its header declares it from API level 28), and WASI's
    // C library has no generated module yet.
    libc :: #library,system "c"; @native(external)
    getentropy :: (buffer: *void, length: C_Size) -> s32 #foreign libc;

    #import "internal/libc";
}
