// SHA-1, SHA-224, SHA-256, SHA-384, SHA-512 and SHA-512/256 against the short and long message files of NIST's CAVP
// byte-oriented vectors (the `digest-conformance` folder of the output directory, made by tools/conformance/digest/fetch.py),
// each message fed whole and in two pieces. The Monte Carlo tests are `sha-monte-carlo-32.jai` and `sha-monte-carlo-64.jai`.
// Ours: the digests of Extensions/Digest against NIST's published vectors
#import "Basic";
#import "Extensions/Digest";
#load "support/sha-vectors.jai";

main :: () {
    check_messages(.SHA1, "SHA-1", "SHA1ShortMsg.rsp");
    check_messages(.SHA1, "SHA-1", "SHA1LongMsg.rsp");
    check_messages(.SHA224, "SHA-224", "SHA224ShortMsg.rsp");
    check_messages(.SHA224, "SHA-224", "SHA224LongMsg.rsp");
    check_messages(.SHA256, "SHA-256", "SHA256ShortMsg.rsp");
    check_messages(.SHA256, "SHA-256", "SHA256LongMsg.rsp");
    check_messages(.SHA384, "SHA-384", "SHA384ShortMsg.rsp");
    check_messages(.SHA384, "SHA-384", "SHA384LongMsg.rsp");
    check_messages(.SHA512, "SHA-512", "SHA512ShortMsg.rsp");
    check_messages(.SHA512, "SHA-512", "SHA512LongMsg.rsp");
    check_messages(.SHA512_256, "SHA-512/256", "SHA512_256ShortMsg.rsp");
    check_messages(.SHA512_256, "SHA-512/256", "SHA512_256LongMsg.rsp");

    conclude(1158, 0);
}

//= stdout
//| ok
