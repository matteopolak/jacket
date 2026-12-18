# Changing Digest

Notes for changing the code behind [Digest](../../../extensions/digest.md).

## Tests against published data

`tests/sha-conformance.jai` checks SHA-1, SHA-224, SHA-256, SHA-384, SHA-512 and SHA-512/256 against NIST's byte-oriented CAVP vectors: every short and long message, whole and in two pieces. `tests/sha-monte-carlo-32.jai` and `tests/sha-monte-carlo-64.jai` run the Monte Carlo test of the 32-bit and the 64-bit algorithms; they are two programs so that an interpreted run spends its time on two cores. The three share `tests/support/sha-vectors.jai`. `tests/checksum-conformance.jai` checks the check value of CRC-32/ISO-HDLC and CRC-32/ISCSI from the reveng CRC catalogue, both CRCs and Adler-32 over many inputs, and XXH32, XXH64 and XXH3 (seed 0) at every length and seed of xxHash's `sanity_test_vectors.h`. `tools/conformance/digest/fetch.py` pins the sources and checks each catalogue entry against a bit-by-bit CRC of its parameters; `jacket test` runs it when the data is missing.
