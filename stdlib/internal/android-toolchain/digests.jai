// The SHA-1 and SHA-256 digests the APK and keystore code take.

sha1 :: (s: string) -> [20] u8 {
    return Digests.sha1(s);
}

sha256 :: (s: string) -> [32] u8 {
    return Digests.sha256(s);
}

#scope_file
Digests :: #import "internal/crypto/sha";
