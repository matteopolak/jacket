// rules: macro.5 macro.6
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
