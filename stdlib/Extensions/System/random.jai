// Fills `out` with bytes from the operating system's secure random generator (`getentropy`, or `BCryptGenRandom` on
// Windows), and returns false when the system could not supply them. The bytes are fit for tokens, keys and salts. When it
// returns false, `out` may be partly written and must not be used. An empty `out` succeeds.
//
// ```jai,skip_on(wasm)
// key: [16] u8;
// assert(random_bytes(key));
//
// token: [8] u8;
// assert(random_bytes(token));
// ```
random_bytes :: (out: [] u8) -> bool {
    return Source.random_bytes(out);
}

#scope_file

Source :: #import,file "../../internal/crypto/random.jai";
