// An enum written without a name in a struct or a procedure puts its members in that scope, and
// `using` opens an enum it names the same way.
#import "Basic";

Token :: struct {
    enum u8 {
        WORD;
        NUMBER :: 7;
    }

    kind := NUMBER;
}

Grid :: struct(N: int) {
    enum {
        WIDTH :: N;
    }

    cells: [WIDTH] u8;
}

Lamp :: struct {
    using State :: enum {
        OFF;
        ON;
    }

    state := State.ON;
}

Door :: struct {
    State :: enum {
        OPEN;
        SHUT;
    }

    using State;
    state := SHUT;
}

main :: () {
    enum {
        FIRST;
        SECOND;
    }

    using Level :: enum {
        LOW;
        HIGH;
    }

    token: Token;
    grid: Grid(3);

    assert(cast(int) token.kind == 7 && size_of(type_of(token.kind)) == 1);
    assert(token.kind == Token.NUMBER && Token.WORD != Token.NUMBER);
    assert(grid.cells.count == 3);
    assert(Lamp.ON == Lamp.State.ON);
    door: Door;

    assert(door.state == Door.State.SHUT);
    assert(cast(int) SECOND == 1 && HIGH == Level.HIGH);

    {
        enum {
            SECOND :: 5;
        }

        assert(cast(int) SECOND == 5);
    }

    print("ok\n");
}

// Cites: [@jblow-stream-2019-01-29-compiler-bug-fixin, 1:31:36], [@jblow-2018-01-06-demo-enum-flags-unions-anonymous-structs, 0:14:57]
