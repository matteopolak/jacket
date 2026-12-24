// Run by tools/bindings/recipe_tests.py for each tested version of the `libsodium` recipe.

#import "Basic";
#import "String";
#import "Extensions/Bindings/Sodium";

main :: () {
    print("version %\n", to_string(sodium_version_string()));
    assert(sodium_init() >= 0);

    message := "the message";
    key: [crypto_secretbox_KEYBYTES] u8;
    nonce: [crypto_secretbox_NONCEBYTES] u8;
    sealed: [64] u8;
    opened: [64] u8;

    crypto_secretbox_keygen(*key);
    randombytes_buf(nonce.data, xx nonce.count);

    assert(crypto_secretbox_easy(sealed.data, message.data, xx message.count, nonce.data, key.data) == 0);

    length := message.count + cast(int) crypto_secretbox_MACBYTES;

    assert(crypto_secretbox_open_easy(opened.data, sealed.data, xx length, nonce.data, key.data) == 0);
    assert(equal(to_string(opened.data, message.count), message));

    // A changed byte is refused.
    sealed[0] ^= 1;
    assert(crypto_secretbox_open_easy(opened.data, sealed.data, xx length, nonce.data, key.data) != 0);

    print("ok\n");
}
