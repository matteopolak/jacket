// Account tokens: 16 bytes from the operating system's secure random generator through
// `random_bytes` in `Extensions/System`, as 32 hex digits, all of them random. Every token asks the
// system afresh, so there is no seed or lock to guard, and one token says nothing about the next.

// A new token in temporary storage, or `false` when the system could not give random bytes. Never
// fall back to a weaker source: a guessable token is a stolen account.
make_token :: () -> string, bool {
    bytes: [16] u8;

    if !random_bytes(bytes) return "", false;

    digits := "0123456789abcdef";
    token := alloc_string(32,, temp);

    for bytes {
        token[it_index * 2] = digits[it >> 4];
        token[it_index * 2 + 1] = digits[it & 15];
    }

    return token, true;
}

#scope_file

#import "Basic";
#import "Extensions/System";
