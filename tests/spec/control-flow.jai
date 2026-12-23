// Checks the rules of docs/spec/statements/control-flow.md.
#import "Basic";

Hue :: enum {
    RED;
    GREEN;
    BLUE;
    CRIMSON :: 0;
}

Bits :: enum_flags {
    A;
    B;
    C;
}

trace: [..] int;
only_chosen := 0;

pick :: (v: int) -> int {
    only_chosen += v;
    return v;
}

next_value :: (n: int) -> int {
    return n - 1;
}

note :: (v: int) -> int {
    array_add(*trace, v);
    return v;
}

Countdown :: struct {
    from: int;
}

for_expansion :: (c: Countdown, body: Code, flags: For_Flags) #expand {
    n := c.from;
    while n > 0 {
        defer n -= 1;
        `it := n;
        `it_index := c.from - n;
        #insert (break = break, continue = continue) body;
    }
}

Halt :: struct {
    limit: int;
}

stopped_by_macro := false;

for_expansion :: (h: Halt, body: Code, flags: For_Flags) #expand {
    i := 0;
    while i < h.limit {
        `it := i;
        `it_index := i;
        i += 1;
        #insert (break = {
            stopped_by_macro = true;
            break;
        }) body;
    }
}

defer_log: [..] string;

defer_return :: () {
    defer array_add(*defer_log, "outer");

    {
        defer array_add(*defer_log, "inner");
        return;
    }
}

main :: () {
    // Stacked conditions are each checked.
    stacked_hits := 0;
    yes := true;
    no := false;

    if yes if no stacked_hits += 1;
    if no if yes stacked_hits += 10;
    if yes if yes stacked_hits += 100;

    assert(stacked_hits == 100);

    // flow.1: `for <` visits the range from its end down to its start.
    seen: [..] int;
    for < 1..3 array_add(*seen, it);

    assert(seen.count == 3 && seen[0] == 3 && seen[1] == 2 && seen[2] == 1, "reverse range is 3 2 1");

    // flow.2: `continue outer` continues the named outer loop.
    total := 0;

    for outer: 1..4 {
        for < inner: 1..3 {
            if inner == 2 continue outer;
            total += outer;
        }
    }

    assert(total == 10, "named continue gives 10");

    // flow.3: a range whose end is below its start runs zero times.
    runs := 0;
    for 5..3 runs += 1; // jailint: allow(reversed_range) the empty range is what is tested

    assert(runs == 0, "descending range is empty");

    // flow.4: `for v, i:` binds the value then the index.
    arr := int.[10, 20, 30];
    sum_vi := 0;

    for v, i: arr sum_vi += v * (i + 1);

    assert(sum_vi == 10 + 40 + 90, "value then index");

    // flow.5: pointer iteration writes through to the array.
    nums: [3] int = .[1, 2, 3];
    for *p: nums p.* += 1;

    assert(nums[0] == 2 && nums[1] == 3 && nums[2] == 4, "pointer iteration writes through");

    // flow.6, flow.24: `while x := cond` names the loop and binds the condition's value.
    j := 0;
    while x := j < 3 {
        assert(x, "binding holds the condition");
        j += 1;
    }

    assert(j == 3, "named while ran 3 times");
    k := 0;
    while going := k < 10 {
        k += 1;
        if k == 4 break going;
    }

    assert(k == 4, "break by while name");

    // flow.25: `while :name cond` only labels the loop.
    m := 0;
    while: spin m < 10 {
        m += 1;
        if m == 2 continue spin;
        if m == 5 break spin;
    }

    assert(m == 5, "labelled while");

    // flow.7: range endpoints are inclusive.
    count := 0;
    for 2..6 count += 1;

    assert(count == 5, "2..6 has five values");
    one := 0;
    for 7..7 one += 1;

    assert(one == 1, "a..a runs once");

    // flow.8: endpoints are evaluated once, left to right.
    array_reset(*trace);
    calls := 0;
    for note(1)..note(3) calls += 1;

    assert(calls == 3, "range ran three times");
    assert(trace.count == 2 && trace[0] == 1 && trace[1] == 3, "endpoints evaluated once, left first");

    // flow.9: default `it` / `it_index`; naming replaces them.
    idx_sum := 0;
    val_sum := 0;

    for arr {
        idx_sum += it_index;
        val_sum += it;
    }

    assert(idx_sum == 3 && val_sum == 60, "it and it_index");
    named_sum := 0;
    for elem, at: arr named_sum += elem + at;

    assert(named_sum == 63, "named value and index");

    // flow.10: plain break/continue target the innermost loop.
    pairs := 0;

    for a: 1..3 {
        for b: 1..3 {
            if b == 2 continue;
            if b == 3 break;
            pairs += 1;
        }
    }

    assert(pairs == 3, "innermost loop only");
    outer_breaks := 0;

    for a: 1..3 {
        outer_breaks += 1;

        for b: 1..3 {
            if b == 2 break a;
        }
    }

    assert(outer_breaks == 1, "break by name leaves the outer loop");

    // flow.11: `remove` is unordered: the last element moves into the hole and is revisited.
    list: [..] int;
    for 1..6 array_add(*list, it);
    for list if it % 2 == 0 remove it;

    assert(list.count == 3 && list[0] == 1 && list[1] == 5 && list[2] == 3, "unordered remove gives [1, 5, 3]");
    bare: [..] int;
    for 1..4 array_add(*bare, it);
    for bare if it == 1 remove;

    assert(bare.count == 3 && bare[0] == 4, "bare remove");

    // flow.12: `for #v2 a..b` is the same inclusive range.
    v2 := 0;
    for #v2 1..4 v2 += it;

    assert(v2 == 10, "#v2 range is inclusive");

    // flow.13: a case runs only its own body unless #through.
    out: [..] string;
    c := Hue.GREEN;

    if c == {
        case .RED; array_add(*out, "red");
        case .GREEN;
            array_add(*out, "green");
            #through;
        case .BLUE; array_add(*out, "blue");
    }

    assert(out.count == 2 && out[0] == "green" && out[1] == "blue", "#through falls into the next body");
    array_reset(*out);
    c = .RED;
    if c == {
        case .RED; array_add(*out, "red");
        case .GREEN; array_add(*out, "green");
        case; // Other members deliberately do nothing.
    }

    assert(out.count == 1 && out[0] == "red", "no fall through");

    // flow.14: bare `case;` is the default.
    n := 7;
    picked := "";

    if n == { // jailint: allow(single_case_switch)
        case 1; picked = "one";
        case; picked = "default";
    }

    assert(picked == "default", "default label");

    // flow.16: aliases with the same value count as covered by #complete.
    h := Hue.BLUE;
    name := "";

    if #complete h == {
        case .CRIMSON; name = "red";
        case .GREEN; name = "green";
        case .BLUE; name = "blue";
    }

    assert(name == "blue", "alias covers RED");

    // flow.17: #complete on enum_flags is not checked.
    fb := Bits.B;
    flag_hit := false;

    if #complete fb == {
        case .B; flag_hit = true;
    }

    assert(flag_hit, "#complete on enum_flags");

    // flow.18: a constant switch value still needs every member.
    CONST_HUE :: Hue.RED;
    const_hit := false;

    if #complete CONST_HUE == {
        case .RED; const_hit = true;
        case .GREEN;
        case .BLUE;
    }

    assert(const_hit, "constant #complete switch");

    // flow.19: defers run at scope exit in reverse order.
    array_reset(*defer_log);

    {
        defer array_add(*defer_log, "d1");
        defer array_add(*defer_log, "d2");
    }

    assert(defer_log.count == 2 && defer_log[0] == "d2" && defer_log[1] == "d1", "reverse order");

    // flow.20: defers also run on return, break and continue.
    array_reset(*defer_log);
    defer_return();
    assert(defer_log.count == 2 && defer_log[0] == "inner" && defer_log[1] == "outer", "defer on return");
    array_reset(*defer_log);

    for 1..3 {
        defer array_add(*defer_log, "it");
        if it == 1 continue;
        if it == 2 break;
    }

    assert(defer_log.count == 2, "defer on continue and break");

    // flow.21: push_context,defer_pop keeps the context for the rest of the block.
    before := context.allocator.data;

    {
        ctx := context;
        ctx.allocator.data = cast(*void) 1234;
        push_context,defer_pop ctx;
        assert(context.allocator.data == cast(*void) 1234, "pushed for the rest of the block");
    }

    assert(context.allocator.data == before, "popped at block end");

    // flow.22: `for x: value` on a type with for_expansion runs the macro.
    down: [..] int;
    for Countdown.{ 3 } array_add(*down, it);

    assert(down.count == 3 && down[0] == 3 && down[2] == 1, "for_expansion iteration");
    skipped := 0;

    for Countdown.{ 4 } {
        if it == 3 continue;
        skipped += it;
    }

    assert(skipped == 4 + 2 + 1, "continue through a for_expansion");

    // flow.23: #insert (break = ...) replaces the body's break.
    got := 0;

    for Halt.{ 10 } {
        if it == 3 break;
        got += 1;
    }

    assert(got == 3 && stopped_by_macro, "replaced break");

    // flow.33: a range binds `it_index` from 0; inside a nested range it is the range's.
    range_index_sum := 0;
    named_index_sum := 0;

    for 5..7 range_index_sum += it_index;
    for v, i: 5..7 named_index_sum += i;

    nested_ok := true;

    for arr {
        for 10..11 if it_index != it - 10 nested_ok = false;
    }

    assert(range_index_sum == 3 && named_index_sum == 3 && nested_ok, "range index");

    // if statements: no parentheses, an empty block, a single statement without braces, and `then`.
    flag := true;
    reached := 0;

    if flag {}
    if flag reached += 1;
    if flag then reached += 1;
    if !flag then reached += 100;
    else reached += 10;

    assert(reached == 12);

    // An array is true as a condition when its count is nonzero.
    empty_view: [] int;
    one_item := int.[1];
    truth := 0;

    if empty_view truth += 100;
    if one_item truth += 1;

    assert(truth == 1);

    // `if` is a statement, not an expression: negative/control-flow-if-expression. `ifx` is the expression form.

    // ifx: the ternary form, with `then`, with `else` only, and without `else`.
    assert((ifx flag then 1 else 2) == 1 && (ifx !flag then 1 else 2) == 2);
    divisor := 0;

    assert((10 / ifx divisor then divisor else 5) == 2);
    assert((ifx flag then 24) == 24 && (ifx !flag then 24) == 0);
    only_chosen = 0;
    taken := ifx flag then pick(1) else pick(100);

    assert(taken == 1 && only_chosen == 1);
    wide := ifx flag then cast(s8) 3 else cast(s16) 4;

    assert(type_of(wide) == s16 && wide == 3);

    blocked := ifx flag then {
        y := 5;
        y + 1;
    } else {
        0;
    };

    assert(blocked == 6);

    // An `ifx` written as a statement, with blocks that end in statements, runs as an `if` and gives no value.
    branch := 0;

    ifx flag {
        branch = 1;
    } else {
        branch = 2;
    }

    assert(branch == 1);

    // switch: the condition is evaluated even when the switch has no cases.
    only_chosen = 0;

    if pick(3) == {}

    assert(only_chosen == 3);

    // switch: `if x == { case ... }` matches integers, strings, enums, bools and floats, and breaks by default.
    text_hit := "";
    word := "two";

    if word == {
        case "one"; text_hit = "1";
        case "two"; text_hit = "2";
        case "three"; text_hit = "3";
    }

    assert(text_hit == "2");
    float_hit := 0;
    ratio := 0.5;

    if ratio == {
        case 0.25; float_hit = 1;
        case 0.5; float_hit = 2;
    }

    assert(float_hit == 2);
    bool_hit := 0;

    if flag == {
        case true; bool_hit = 1;
        case false; bool_hit = 2;
    }

    assert(bool_hit == 1);
    scope_trace: [..] int;
    which := 2;

    if which == {
        case 1;
            array_add(*scope_trace, 1);
        case 2;
            defer array_add(*scope_trace, 20);
            array_add(*scope_trace, 2);
        case 3;
            array_add(*scope_trace, 3);
    }

    assert(scope_trace.count == 2 && scope_trace[0] == 2 && scope_trace[1] == 20);

    // while: the condition can be a declaration, and an integer result works as the loop condition.
    steps := 0;
    countdown := 3;

    while remaining := countdown {
        countdown = next_value(countdown);
        steps += remaining;
    }

    assert(steps == 3 + 2 + 1 && countdown == 0);

    // break with a label names the loop; `continue` with a label selects the enclosing loop.
    trace_labels := 0;

    for outer_label: 1..3 {
        for inner_label: 1..3 {
            if inner_label == 2 continue outer_label;
            trace_labels += 1;
        }
    }

    assert(trace_labels == 3);

    // assert: a bool condition, with an optional message.
    assert(true);
    assert(1 + 1 == 2, "arithmetic");

    // Compile-time assertions in a body can verify a property of a type.
    #assert size_of(Countdown) == 8;
    #assert(size_of(Halt) == 8, "Halt holds one int");

}
