// Checks the rules of docs/spec/structs/constructors.md.
#import "Basic";

Tracked :: struct {
    id := 7;
    value := 5;
}

events: [..] string;

main :: () {
    // Declaring a struct on the stack gives each member its initial value (the implicit constructor).
    first: Tracked;
    second: Tracked;
    second.id = 8;
    assert(first.id == 7 && second.id == 8 && first.value == 5 && second.value == 5);

    // There are no copy constructors: assigning a struct copies its members and nothing else.
    copy := first;
    copy.value = 9;
    assert(copy.id == 7 && first.value == 5 && copy.value == 9);

    // Code that must run when a scope ends is written with `defer`; it runs on every way out of the scope.
    {
        defer array_add(*events, "outer");

        {
            defer array_add(*events, "inner");
        }

        array_add(*events, "between");
    }

    assert(events.count == 3 && events[0] == "inner" && events[1] == "between" && events[2] == "outer");

    // not yet: destructors that run at scope end for a struct that declares one. jaic has no such mechanism.
}
