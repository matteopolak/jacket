// The Monte Carlo test of SHA-512/256: 100 outputs of 1000 chained digests of the three before, from NIST's CAVP Monte Carlo
// vectors (the `digest-conformance` folder of the output directory, made by tools/conformance/digest/fetch.py).
// Ours: the digests of Extensions/Digest against NIST's published vectors
#import "Basic";
#import "Extensions/Digest";
#load "support/sha-vectors.jai";

main :: () {
    check_monte(.SHA512_256, "SHA512_256");

    conclude(0, 100);
}

//= stdout
//| ok
