// Spec conformance: docs/spec/macros/macro-calls.md
#import "Basic";

// Declaration and calls: a macro is called with function-call syntax.
exchange :: (a: *int, b: *int) #expand {
    t := a.*;
    a.* = b.*;
    b.* = t;
}

// A variable the macro declares for its caller is reached with a backtick.
declare_total :: (start: int) #expand {
    `total := start;
}

// Arguments are polymorphic: the same macro takes values of different types.
describe :: (value: $T) -> string #expand {
    #if T == int {
        return "int";
    } else #if T == string {
        return "string";
    } else {
        return "other";
    }
}

// Code arguments: the argument tokens are inserted where the macro says; parentheses make an
// expression count as one argument.
repeat :: (times: int, body: Code) #expand {
    for 1..times {
        #insert body;
    }
}

// Varargs: every argument has the same type unless `Any` is used.
sum_all :: (numbers: ..int) -> int #expand {
    result := 0;
    for numbers result += it;
    return result;
}

// Passing a macro to a procedure with a compile-time parameter: the procedure evaluates it there.
apply_to :: ($body: (int) -> int, value: int) -> int {
    return body(value);
}

// Return: a plain return leaves the macro and continues at the call site.
first_positive :: (a: int, b: int) -> int #expand {
    if a > 0 return a;
    if b > 0 return b;
    return 0;
}

// A return marked as the invoker's leaves the enclosing procedure.
leave_if_negative :: (value: int) #expand {
    if value < 0 return,invoker -1;
}

check_all :: (a: int, b: int) -> int {
    leave_if_negative(a);
    leave_if_negative(b);
    return a + b;
}

add_to_caller :: (amount: int) #expand {
    `sum += amount;
}

main :: () {
    // Arguments are parsed expressions; a backtick reaches the caller's variable.
    sum := 1;

    add_to_caller(2 * 3 + 4);

    assert(sum == 11);

    x, y := 1, 2;

    exchange(*x, *y);
    assert(x == 2 && y == 1);

    declare_total(10);
    assert(total == 10);

    assert(describe(5) == "int" && describe("five") == "string" && describe(2.5) == "other");

    count := 0;

    repeat(3, #code count += 2);
    assert(count == 6);

    repeat(2, #code {
        count += 100;
    });
    assert(count == 206);

    assert(sum_all(1, 2, 3, 4) == 10);
    assert(apply_to((v: int) -> int {
        return v * 3;
    }, 5) == 15);

    // A plain return continues at the call site.
    assert(first_positive(-1, 7) + first_positive(4, 9) == 11);

    // The invoker's return leaves check_all.
    assert(check_all(2, 3) == 5);
    assert(check_all(2, -3) == -1);
    assert(check_all(-2, 3) == -1);

    // Placement: a macro call can sit in a condition, a loop condition, a case subject and an expression.
    if first_positive(0, 5) == 5 count = 0;

    assert(count == 0);

    while first_positive(count, 0) == 0 count += 1;

    assert(count == 1);

    if first_positive(0, 2) == {
        case 2;
            count = 20;
        case;
            count = -1;
    }

    assert(count == 20);
    assert(first_positive(0, 3) + first_positive(0, 4) * 2 == 11);

    // A file-scope macro can be called before the line that declares it.
    assert(declared_after_use(4) == 8);
}

declared_after_use :: (value: int) -> int #expand {
    return value * 2;
}

// not yet: overload resolution through the implicit cast to `Code`. With both overloads below,
// `which("text")` should take the `Code` one (a value that already fits `int` stays with `int`),
// but the call fails with a type mismatch against the `int` overload.
#if false {
    which :: (value: int) -> string #expand {
        return "value";
    }

    which :: (code: Code) -> string #expand {
        return "code";
    }

    check_which :: () {
        assert(which(3) == "value");
        assert(which("text") == "code");
    }
}
