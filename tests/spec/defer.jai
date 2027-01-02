// Spec conformance: docs/spec/statements/defer.md
#import "Basic";

trail: [..] int;

note :: (v: int) {
    array_add(*trail, v);
}

flag_reset := false;

reset :: () {
    flag_reset = true;
}

global_marker := 0;

// Early return: the deferred statement runs before the return and a global can be changed by it.
checked_step :: (ok: bool) -> bool {
    defer global_marker = 420;
    if !ok return false;
    return ok;
}

fail_step :: () -> bool {
    return false;
}

// A macro that returns from its caller on failure, as or_return does.
return_if_false :: (ok: bool) #expand {
    if !ok return,invoker false;
}

with_or_return :: () -> bool {
    defer global_marker = 777;
    return_if_false(fail_step());
    global_marker = 1;
    return true;
}

// Leaving a block runs only the statements that were reached.
reached_only :: (early: bool) {
    defer note(1);
    if early return;
    defer note(2);
    note(3);
}

#add_context ctx_marker := 0;

// A macro's plain defer belongs to the macro call's scope.
guard :: () #expand {
    defer note(90);
    note(91);
}

// `defer,scope(...)` places the statement in the scope named by the Scope value.
defer_in_caller :: (v: int, caller := #scope_caller) #expand {
    defer,scope(caller) note(v);
}

// A deferred statement in the caller's scope runs when that scope ends, and a deferred block
// works the same way.
depth := 0;
leave_log: [..] int;

enter :: (caller := #scope_caller) #expand {
    depth += 1;
    defer,scope(caller) depth -= 1;
}

announce :: (label: int, caller := #scope_caller) #expand {
    defer,scope(caller) {
        array_add(*leave_log, label * 10 + depth);
    }
}

// push_context,defer_pop(scope) restores the context at the end of the named scope.
pad_numbers :: (caller := #scope_caller) #expand {
    next := context;
    next.print_style.default_format_int.minimum_digits = 3;
    push_context,defer_pop(caller) next;
}

// A defer in a static if branch belongs to the surrounding function.
static_branch :: () {
    #if true {
        defer note(60);
    }

    note(61);
}

// A deferred statement sees the names visible where it is written, not those at an exit.
shadowed := 1;

defer_before_shadow :: (early: bool) {
    defer note(shadowed);
    if early return;
    shadowed := 2;
    if shadowed == 2 return;
    note(0);
}

Counter :: struct {
    n: int;
}

main :: () {
    // Syntax: any statement can be deferred, including an expression statement, a compound
    // assignment, a declaration and a block containing a for loop.
    {
        x := 1;

        {
            defer x *= 5;
            defer x += 1;
            defer 1 + 8; // jailint: allow(no_effect) any statement can be deferred
            x += 1;
            assert(x == 2);
        }

        assert(x == 15);

        total := 0;

        {
            defer {
                for 1..3 total += it;
            }

            assert(total == 0);
        }

        assert(total == 6);

        {
            defer y := 4; // jailint: allow(unused_variable) a declaration can be deferred
            assert(total == 6);
        }
    }

    // Conditional defer: the statement runs only when the condition holds.
    {
        {
            do_reset := false;
            defer if do_reset reset();
        }

        assert(!flag_reset);

        {
            do_reset := true;
            defer if do_reset reset();
        }

        assert(flag_reset);
    }

    // Scope and exit: a block nested in a function body runs its defers at the block's end.
    array_reset(*trail);

    {
        defer note(2);

        {
            defer note(1);
        }

        note(0);
    }

    assert(trail.count == 3 && trail[0] == 1 && trail[1] == 0 && trail[2] == 2);

    // Early return and only-reached statements.
    array_reset(*trail);
    reached_only(true);
    assert(trail.count == 1 && trail[0] == 1);
    array_reset(*trail);
    reached_only(false);
    assert(trail.count == 3 && trail[0] == 3 && trail[1] == 2 && trail[2] == 1);

    // Early return: the deferred statement runs ahead of the return.
    assert(!checked_step(false) && global_marker == 420);
    global_marker = 0;
    assert(checked_step(true) && global_marker == 420);

    // Names are those visible at the defer, whichever exit runs it.
    array_reset(*trail);
    defer_before_shadow(true);
    defer_before_shadow(false);
    assert(trail.count == 2 && trail[0] == 1 && trail[1] == 1);

    // A return made by a macro runs the deferred statement before the function returns.
    global_marker = 0;
    assert(!with_or_return() && global_marker == 777);

    // Loop bodies: tied to the body's scope, once per pass, even with break or continue.
    {
        i := 0;
        visits := 0;

        while true {
            defer i += 1;
            visits += 1;
            if i == 1 continue;
            if i == 4 break;
        }

        assert(i == 5 && visits == 5);

        sum := 0;

        for 1..3 {
            defer sum += 10;
            sum += 1;
        }

        assert(sum == 33);
    }

    // Execution order: reverse of deferral; inner scopes before the enclosing scope.
    array_reset(*trail);

    {
        defer note(4);
        defer note(3);

        {
            defer note(1);
            defer note(0);
        }

        note(-1);
        defer note(2);
    }

    assert(trail.count == 6 && trail[0] == 0 && trail[1] == 1 && trail[2] == -1 && trail[3] == 2 && trail[4] == 3 && trail[5] == 4);

    // Evaluation: the variables are read when the statement executes, not when it is scheduled.
    array_reset(*trail);

    {
        v := 1;
        defer note(v);
        v = 7;
    }

    assert(trail.count == 1 && trail[0] == 7);

    // Macros: a plain defer in a macro runs at the end of the macro's own scope.
    array_reset(*trail);
    guard();
    assert(trail.count == 2 && trail[0] == 91 && trail[1] == 90);

    array_reset(*trail);

    {
        defer_in_caller(5);
        note(6);
    }

    assert(trail.count == 2 && trail[0] == 6 && trail[1] == 5);

    // defer,scope(caller): the statement runs when the caller's block ends.
    array_reset(*leave_log);

    {
        announce(1);
        enter();

        {
            enter();
            assert(depth == 2);
        }

        assert(depth == 1);
    }

    assert(depth == 0 && leave_log.count == 1 && leave_log[0] == 10);

    // defer,scope(#scope_ident(name)) names the scope in which `name` is declared.
    array_reset(*trail);
    x := 3;
    if x > 1 {
        defer,scope(#scope_ident(x)) note(2);
        note(1);
    }

    note(3);
    assert(trail.count == 2 && trail[0] == 1 && trail[1] == 3);

    {
        pad_numbers();
        assert(tprint("%", 7) == "007");
    }

    assert(tprint("%", 7) == "7");

    // Context: push_context,defer_pop keeps the pushed context until the scope ends.
    {
        original := context.ctx_marker;

        {
            new_context := context;
            new_context.ctx_marker = original + 1;
            push_context,defer_pop new_context;
            assert(context.ctx_marker == original + 1);
        }

        assert(context.ctx_marker == original);
    }

    // Static if: the deferred statement is placed in the surrounding function.
    array_reset(*trail);
    static_branch();
    assert(trail.count == 2 && trail[0] == 61 && trail[1] == 60);
}

// not yet: the page says a `defer` is rejected anywhere but a macro's top-level statement list,
// but a `defer` in a loop body inside a macro is accepted and relied on by for_expansion macros.
#if false {
    nested_defer :: () #expand {
        if true {
            defer note(1);
        }
    }
}
