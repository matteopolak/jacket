// Account tokens: a version 4 UUID from `Extensions/Uuid`, whose bytes come from the operating
// system's secure random generator (`getentropy`, or `BCryptGenRandom` on Windows). The token is its
// 32 hex digits, 122 of them random bits (the version and variant take six). Every token asks the
// system afresh, so there is no seed or lock to guard, and one token says nothing about the next.
//
// The standard library's secure generator is private to it, and a UUID is the public piece that
// draws from it.

// A new token in temporary storage, or `false` when the system could not give random bytes. Never
// fall back to a weaker source: a guessable token is a stolen account.
make_token :: () -> string, bool {
    id, error := Uuid.uuid_v4();

    if error.kind != .NONE return "", false;

    digits := "0123456789abcdef";
    token := alloc_string(32,, temp);

    for id.bytes {
        token[it_index * 2] = digits[it >> 4];
        token[it_index * 2 + 1] = digits[it & 15];
    }

    return token, true;
}

#scope_file

#import "Basic";
Uuid :: #import "Extensions/Uuid";
