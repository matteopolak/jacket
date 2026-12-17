// A `#code` argument does not fit a string parameter, so a call picks the overload that takes
// `Code` in that position even when an earlier overload has defaults for the rest.
#import "Basic";

Style :: struct {
    width: s64;
}

ran: s64;

element :: (style := Style.{}, key := "", body := #code {}) -> s64 #expand {
    #insert body;
    return 1;
}

element :: (style: Style, body: Code) -> s64 #expand {
    return element(style, "", body);
}

main :: () {
    element(Style.{}, #code {
        ran += 1;
    });
    assert(ran == 1);
}
// Cites: [@valigo-2026-05-19-world-not-ready-jai, 0:10:36], [@jblow-stream-2019-01-29-compiler-debugging-simplification-involving, 0:24:22]
