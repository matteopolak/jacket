// base64_decode of invalid input fails with an empty result, never the part that decoded before the
// problem. A lone symbol at the end can't encode a byte, so it makes the input invalid.

#import "Basic";
#import "Base64";

main :: () {
    bad, bad_ok := base64_decode("TWFu!TWFu"); // "Man", then a byte outside the alphabet
    lone, lone_ok := base64_decode("TWFuT"); // "Man", then one symbol: 6 bits, less than a byte
    good, good_ok := base64_decode("TWFu");

    print("\"TWFu!TWFu\": ok=% result=\"%\" (want false \"\")\n", bad_ok, bad);
    print("\"TWFuT\": ok=% result=\"%\" (want false \"\")\n", lone_ok, lone);
    print("\"TWFu\": ok=% result=\"%\" (want true \"Man\")\n", good_ok, good);
    assert(!bad_ok && bad == "");
    assert(!lone_ok && lone == "");
    assert(good_ok && good == "Man");
    print("ok\n");
}
