// The SHA-1 and SHA-256 digests the APK and keystore code take.

sha1 :: (s: string) -> [20] u8 {
    return Digest.digest(.SHA1, s).bytes;
}

sha256 :: (s: string) -> [32] u8 {
    return Digest.digest(.SHA256, s).bytes;
}

#scope_file
Digest :: #import "Extensions/Digest";
