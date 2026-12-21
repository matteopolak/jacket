// `#code` inside an array literal followed by a trailing comma.
#import "Basic";

count := 0;

f :: (c: [] Code) {
    count = c.count;
}

main :: () {
    f(.[
        #code 2 + 4,
    ]);
    assert(count == 1);
}
// Cites: [@valigo-2026-05-19-world-not-ready-jai, 0:10:36], [@jblow-stream-2022-03-10-twitch-partner-swag-unboxing, 0:39:33]
