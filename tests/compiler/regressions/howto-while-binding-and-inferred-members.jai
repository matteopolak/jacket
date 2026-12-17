#import "Basic";

// `.MEMBER == x`, enum-typed struct parameters, and `while name := value`.
Stuff :: enum {
    FIRST;
    SECOND;
    THIRD;
}

source: string;

shorten :: () -> string {
    if source.count == 0 return "";
    source.count -= 1;
    return source;
}

main :: () {
    x := Stuff.SECOND;

    assert(!(.FIRST == x));
    assert(.SECOND == x);
    assert(.THIRD != x);

    Ticket :: struct(_order: Stuff = .FIRST) {
        order := _order;
    }

    a: Ticket;
    b: Ticket(.SECOND);

    assert(a.order == .FIRST);
    assert(b.order == .SECOND);

    source = "hello";
    total := 0;
    skipped := 0;

    while s := shorten() {
        if s.count == 3 {
            skipped += 1;
            continue s;
        }

        total += s.count;
    }

    assert(total == 4 + 2 + 1);
    assert(skipped == 1);
}
// Cites: [@jblow-stream-2022-08-03-counter-strike-watch-party, 1:17:04], [@jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring, 1:20:26], [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by, 1:10:46], [@jblow-stream-2020-12-04-programming-oceananigans-8, 1:15:34]
