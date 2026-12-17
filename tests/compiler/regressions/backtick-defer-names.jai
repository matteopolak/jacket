#import "Basic";

seen: [..] int;

open_thing :: () #expand {
    `thing := New(int);
    `thing.* = 5;

    `defer {
        array_add(*seen, `thing.*);
        free(`thing);
    }
}

main :: () {
    {
        open_thing();
        thing.* = 9;
    }

    assert(seen.count == 1 && seen[0] == 9);
    print("ok\n");
}
// Cites: [@jblow-stream-2023-07-27-weekend-project-lexer, 2:01:22], [@jblow-stream-2019-10-01-compiler-demo-macros-iteration, 2:19:39]
