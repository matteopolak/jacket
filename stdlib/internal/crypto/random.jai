// Fills a buffer from the operating system's secure random generator.
//
// This file is the private source of operating-system random bytes for the Postgres client, WebSocket and UUID modules. Internal sources can only be imported from inside `stdlib/`; `random_bytes` in `Extensions/System` is the public form. Hashes, HMAC, HKDF and PBKDF2 are in `Extensions/Digest`.
//
// ## What it offers
//
// `random_bytes(out: [] u8) -> bool` fills `out` by calling `getentropy` on macOS, Linux and other POSIX hosts (256 bytes at a time, as `getentropy` allows), `BCryptGenRandom` with the system-preferred RNG on Windows (in chunks of at most 256 MiB), or `arc4random_buf` on iOS, which has no `getentropy` declaration and cannot fail. It returns false when a call fails. It never falls back to a weaker source.
//
// ## What it relies on
//
// `internal/libc` (`getentropy`), the generated Windows crypto declarations (`BCryptGenRandom`) on Windows, and the generated POSIX stdlib declarations (`arc4random_buf`) on iOS.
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
    Posix_Platform :: #import "internal/bindings/posix/platform";

    getentropy :: Posix_Platform.getentropy;

    #import "internal/libc";
} else #if OS == .ANDROID {
    // Bionic declares `getentropy` from API level 28.
    Android_Random :: #import "internal/bindings/android-random";

    getentropy :: Android_Random.getentropy;

    #import "internal/libc";
} else {
    Wasi_Libc :: #import "internal/files/wasi-libc";

    getentropy :: Wasi_Libc.getentropy;

    #import "internal/libc";
}
