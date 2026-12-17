// A call that returns several values, written as an argument, supplies its first value.
// Cites: [@lucasmeijer/once-campfire-jai, tests/richtext_corpus_test.jai:476], [@lucasmeijer/once-campfire-jai, tests/campfire_webhook_test.jai:473]
#import "Basic";

two :: () -> int, string {
    return 7, "x";
}

one :: (a: int) -> int {
    return a * 2;
}

main :: () {
    assert(one(two()) == 14);
    print("ok\n");
}
