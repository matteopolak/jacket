// A macro used in a struct body adds a member with a backticked declaration.
// Page: docs/spec/macros/macro-scope.md, "Repetition".
// Cites: [@jblow-stream-2025-02-23-christmas-compiler-cleanup-club, 1:51:01]
#import "Basic";

add_member :: () #expand {
    `extra: int;
}

Record :: struct {
    add_member();
    first: int;
}

// The macro's parameters give the member its type, and `#if` in the macro chooses it. What a macro
// that it expands declares stays there.
sized :: ($T: Type, $n: int) #expand {
    add_member();

    #if n > 1 {
        `many: [n] T;
    } else {
        `one: T;
    }
}

Many :: struct {
    sized(float, 3);
}

Poly :: struct(N: int) {
    sized(u8, N);
}

// Locals, constants, `#assert`, `#run` and `#if` only take part in compilation.
planned :: ($n: int) #expand {
    local := 5;
    unset: int;
    DOUBLE :: n * 2;

    #assert DOUBLE > n;
    #run assert(DOUBLE == 4);

    #if DOUBLE == 4 {
        `planned_member: [DOUBLE] u8;
    }
}

Planned :: struct {
    planned(2);
}

main :: () {
    record: Record;
    record.extra = 3;
    assert(record.extra == 3 && type_info(Record).members.count == 2);

    many: Many;

    assert(many.many.count == 3 && type_info(Many).members.count == 1);

    single: Poly(1);
    single.one = 2;
    assert(single.one == 2 && type_info(Poly(1)).members.count == 1);

    planned_value: Planned;

    assert(planned_value.planned_member.count == 4 && type_info(Planned).members.count == 1);
}
